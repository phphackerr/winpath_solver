//! Application state and the actions that change it.
//!
//! Drawing code (see [`crate::views`]) only reads [`Model`] and emits
//! [`Action`]s; [`App::apply`] is the single place where state changes.

use crate::i18n::{Lang, Tr, fmt};
use crate::views;
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winpath_core::analysis::entry_key;
use winpath_core::sys::{elevation, junction as sys_junction};
use winpath_core::{
    AddError, Analysis, AppPaths, Backup, BackupInfo, BackupStore, CompressPolicy, Config,
    Position, Probe, RegistryStore, Scope, SystemProbe, Transfer, Workspace, analyze, junction,
};

/// Everything the user can do.
#[derive(Debug, Clone)]
pub enum Action {
    SwitchScope(Scope),
    SetLang(Lang),
    Reload,
    Save,
    Discard,
    Undo,
    Redo,
    Add(String),
    AddDropped(Vec<PathBuf>),
    Edit(usize, String),
    EndEdit,
    Remove(usize),
    Reorder { from: usize, to: usize },
    Transfer(usize),
    Compress(usize),
    CompressAll,
    Expand(usize),
    RemoveDuplicates,
    RemoveShared,
    RemoveMissing,
    OpenInExplorer(usize),
    CopyPath(usize),
    RestartElevated { confirmed: bool },
    ShowSettings(bool),
    ShowBackups(bool),
    RefreshBackups,
    RestoreBackup { path: PathBuf, scope: Scope },
    OpenBackupsFolder,
    UpdateConfig(Config),
    CloseRequested,
    ConfirmClose { save: bool },
    CancelDialog,
}

/// Severity of a status-bar message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub level: Level,
    pub at: Instant,
}

/// A modal question awaiting the user's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    UnsavedOnClose,
    UnsavedOnRestart,
}

/// Read-mostly state the views render from.
#[derive(Debug)]
pub struct Model {
    pub tr: &'static Tr,
    pub lang: Lang,
    pub config: Config,
    pub ws: Workspace,
    pub scope: Scope,
    pub analysis: [Analysis; 2],
    pub elevated: bool,
    pub junctions_supported: bool,
    pub notice: Option<Notice>,
    pub backups: Vec<(BackupInfo, Option<Backup>)>,
    pub dialog: Option<Dialog>,
    pub show_settings: bool,
    pub show_backups: bool,
}

impl Model {
    pub fn analysis(&self, scope: Scope) -> &Analysis {
        &self.analysis[scope as usize]
    }

    /// Whether the scope may be edited by this process.
    pub fn writable(&self, scope: Scope) -> bool {
        !scope.requires_elevation() || self.elevated
    }

    pub fn policy(&self) -> CompressPolicy {
        CompressPolicy::new(
            self.config.junction_dir.clone(),
            self.config.min_compress_len,
        )
    }

    pub fn scope_name(&self, scope: Scope) -> &'static str {
        match scope {
            Scope::User => self.tr.scope_user,
            Scope::System => self.tr.scope_system,
        }
    }
}

/// Transient widget state (text fields, filters).
#[derive(Debug, Default)]
pub struct UiState {
    pub new_path: String,
    pub search: String,
    pub filter: Filter,
    pub focus_search: bool,
    pub settings_draft: Option<Config>,
}

/// List filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Issues,
    Missing,
    Duplicates,
    Shared,
    Long,
}

pub struct App {
    pub model: Model,
    pub state: UiState,
    store: RegistryStore,
    probe: SystemProbe,
    paths: Option<AppPaths>,
    /// Junctions to delete once a save no longer references them.
    pending_link_removals: Vec<String>,
    allow_close: bool,
    /// When the window size last changed; saved once it settles.
    resized_at: Option<Instant>,
}

impl App {
    pub fn new(config: Config, paths: Option<AppPaths>) -> Self {
        let lang = Lang::resolve(config.lang.as_deref());
        let tr = lang.tr();
        let store = RegistryStore;
        let (ws, notice) = match Workspace::load(&store) {
            Ok(ws) => (ws, None),
            Err(e) => (
                Workspace::new(Vec::new(), Vec::new()),
                Some(Notice::new(fmt(tr.read_error, &[&e]), Level::Error)),
            ),
        };
        let junctions_supported = sys_junction::supports_junctions(config.junction_dir.as_ref());
        let mut app = Self {
            model: Model {
                tr,
                lang,
                scope: config.last_scope,
                config,
                ws,
                analysis: Default::default(),
                elevated: elevation::is_elevated(),
                junctions_supported,
                notice,
                backups: Vec::new(),
                dialog: None,
                show_settings: false,
                show_backups: false,
            },
            state: UiState::default(),
            store,
            probe: SystemProbe,
            paths,
            pending_link_removals: Vec::new(),
            allow_close: false,
            resized_at: None,
        };
        app.reanalyze();
        app
    }

    fn reanalyze(&mut self) {
        let policy = self.model.policy();
        for scope in Scope::ALL {
            self.model.analysis[scope as usize] = analyze(
                self.model.ws.entries(scope),
                self.model.ws.entries(scope.other()),
                &self.probe,
                &policy,
            );
        }
    }

    fn notify(&mut self, level: Level, text: impl Into<String>) {
        self.model.notice = Some(Notice::new(text.into(), level));
    }

    fn backup_store(&self) -> Option<BackupStore> {
        self.paths
            .as_ref()
            .map(|p| BackupStore::new(p.backups_dir()).keep(self.model.config.backups_keep))
    }

    fn persist_config(&mut self) {
        self.model.config.last_scope = self.model.scope;
        if let Some(paths) = &self.paths
            && let Err(e) = self.model.config.save(&paths.config_file())
        {
            let text = fmt(self.model.tr.config_save_error, &[&e]);
            self.notify(Level::Warning, text);
        }
    }

    fn scope(&self) -> Scope {
        self.model.scope
    }

    fn entry(&self, idx: usize) -> Option<String> {
        self.model.ws.entries(self.scope()).get(idx).cloned()
    }

    /// Applies one action and refreshes the analysis if lists changed.
    pub fn apply(&mut self, ctx: &egui::Context, action: Action) {
        let tr = self.model.tr;
        let scope = self.scope();
        let mut changed = true;
        match action {
            Action::SwitchScope(s) => {
                self.model.scope = s;
                self.persist_config();
                changed = false;
            }
            Action::SetLang(lang) => {
                self.model.lang = lang;
                // Only an explicit choice is saved; otherwise the app keeps
                // following the Windows display language.
                self.model.config.lang = Some(lang.code().to_string());
                self.model.tr = lang.tr();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(lang.tr().app_title.into()));
                self.persist_config();
                changed = false;
            }
            Action::Reload => self.reload(),
            Action::Save => self.save(),
            Action::Discard => {
                for s in Scope::ALL {
                    self.model.ws.discard(s);
                }
                self.pending_link_removals.clear();
                self.notify(Level::Info, tr.discarded);
            }
            Action::Undo => {
                if !self.model.ws.undo() {
                    changed = false;
                }
            }
            Action::Redo => {
                if !self.model.ws.redo() {
                    changed = false;
                }
            }
            Action::Add(path) => self.add(&path),
            Action::AddDropped(paths) => {
                for p in paths {
                    let dir = if p.is_file() {
                        p.parent().map(PathBuf::from).unwrap_or(p)
                    } else {
                        p
                    };
                    self.add(&dir.to_string_lossy());
                }
            }
            Action::Edit(i, value) => self.model.ws.edit(scope, i, value),
            Action::EndEdit => {
                self.model.ws.end_edit();
                changed = false;
            }
            Action::Remove(i) => {
                if let Some(p) = self.model.ws.remove(scope, i) {
                    self.notify(Level::Info, fmt(tr.removed, &[&p]));
                }
            }
            Action::Reorder { from, to } => {
                self.model.ws.reorder(scope, from, to);
            }
            Action::Transfer(i) => self.transfer(i),
            Action::Compress(i) => self.compress(&[i]),
            Action::CompressAll => {
                let all: Vec<usize> = self
                    .model
                    .analysis(scope)
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.compressible)
                    .map(|(i, _)| i)
                    .collect();
                self.compress(&all);
            }
            Action::Expand(i) => self.expand(i),
            Action::RemoveDuplicates => {
                let n = self.model.ws.remove_duplicates(scope, &self.probe);
                self.notify(Level::Info, fmt(tr.removed_duplicates, &[&n]));
            }
            Action::RemoveShared => {
                let n = self.model.ws.remove_shared(scope, &self.probe);
                self.notify(Level::Info, fmt(tr.removed_shared, &[&n]));
            }
            Action::RemoveMissing => {
                let n = self.model.ws.remove_missing(scope, &self.probe);
                self.notify(Level::Info, fmt(tr.removed_missing, &[&n]));
            }
            Action::OpenInExplorer(i) => {
                if let Some(info) = self.model.analysis(scope).entries.get(i) {
                    let _ = std::process::Command::new("explorer")
                        .arg(&info.expanded)
                        .spawn();
                }
                changed = false;
            }
            Action::CopyPath(i) => {
                if let Some(p) = self.entry(i) {
                    ctx.copy_text(p);
                    self.notify(Level::Info, tr.copied);
                }
                changed = false;
            }
            Action::RestartElevated { confirmed } => {
                if self.model.ws.any_dirty() && !confirmed {
                    self.model.dialog = Some(Dialog::UnsavedOnRestart);
                } else {
                    self.model.dialog = None;
                    self.persist_config();
                    match elevation::relaunch_elevated("") {
                        Ok(()) => {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => self.notify(Level::Error, fmt(tr.restart_error, &[&e])),
                    }
                }
                changed = false;
            }
            Action::ShowSettings(show) => {
                self.model.show_settings = show;
                self.state.settings_draft = show.then(|| self.model.config.clone());
                changed = false;
            }
            Action::ShowBackups(show) => {
                self.model.show_backups = show;
                if show {
                    self.refresh_backups();
                }
                changed = false;
            }
            Action::RefreshBackups => {
                self.refresh_backups();
                changed = false;
            }
            Action::RestoreBackup {
                path,
                scope: target,
            } => self.restore_backup(&path, target),
            Action::OpenBackupsFolder => {
                if let Some(store) = self.backup_store() {
                    let _ = std::fs::create_dir_all(store.dir());
                    let _ = std::process::Command::new("explorer")
                        .arg(store.dir())
                        .spawn();
                }
                changed = false;
            }
            Action::UpdateConfig(cfg) => {
                let dir_changed = cfg.junction_dir != self.model.config.junction_dir;
                self.model.config = cfg;
                if dir_changed {
                    self.model.junctions_supported =
                        sys_junction::supports_junctions(self.model.config.junction_dir.as_ref());
                }
                self.persist_config();
            }
            Action::CloseRequested => {
                if !self.allow_close && self.model.ws.any_dirty() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.model.dialog = Some(Dialog::UnsavedOnClose);
                } else {
                    self.persist_config();
                }
                changed = false;
            }
            Action::ConfirmClose { save } => {
                self.model.dialog = None;
                if save {
                    self.save();
                    if self.model.ws.any_dirty() {
                        // Saving failed; stay open so the error is visible.
                        self.reanalyze();
                        return;
                    }
                }
                self.allow_close = true;
                self.persist_config();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                changed = false;
            }
            Action::CancelDialog => {
                self.model.dialog = None;
                changed = false;
            }
        }
        if changed {
            self.reanalyze();
        }
    }

    fn reload(&mut self) {
        let tr = self.model.tr;
        let mut errors = Vec::new();
        for s in Scope::ALL {
            if let Err(e) = self.model.ws.reload(s, &self.store) {
                errors.push(e.to_string());
            }
        }
        self.pending_link_removals.clear();
        self.model.elevated = elevation::is_elevated();
        self.model.junctions_supported =
            sys_junction::supports_junctions(self.model.config.junction_dir.as_ref());
        if errors.is_empty() {
            self.notify(Level::Info, tr.reloaded);
        } else {
            self.notify(Level::Error, fmt(tr.read_error, &[&errors.join("; ")]));
        }
    }

    fn add(&mut self, path: &str) {
        let tr = self.model.tr;
        let scope = self.scope();
        match self.model.ws.add(scope, path, Position::Back, &self.probe) {
            Ok(_) => {
                let expanded = self.probe.expand(path.trim());
                if self.probe.is_dir(&expanded) {
                    self.notify(Level::Success, fmt(tr.added, &[&path.trim()]));
                } else {
                    self.notify(Level::Warning, fmt(tr.added_missing, &[&path.trim()]));
                }
            }
            Err(AddError::Empty) => {}
            Err(AddError::Duplicate(i)) => {
                self.notify(Level::Warning, fmt(tr.already_present, &[&(i + 1)]))
            }
        }
    }

    fn transfer(&mut self, i: usize) {
        let tr = self.model.tr;
        let scope = self.scope();
        let target = self.model.scope_name(scope.other());
        let Some(path) = self.entry(i) else { return };
        match self.model.ws.transfer(scope, i, &self.probe) {
            Some(Transfer::Moved) => self.notify(Level::Info, fmt(tr.moved, &[&path, &target])),
            Some(Transfer::AlreadyPresent) => {
                self.notify(Level::Info, fmt(tr.moved_existing, &[&path, &target]))
            }
            None => {}
        }
    }

    fn compress(&mut self, indices: &[usize]) {
        let tr = self.model.tr;
        let scope = self.scope();
        if !self.model.junctions_supported {
            self.notify(Level::Error, tr.no_ntfs);
            return;
        }
        let dir = self.model.config.junction_dir.clone();
        let (mut done, mut errors) = (0, Vec::new());
        for &i in indices {
            let Some(info) = self.model.analysis(scope).entries.get(i).cloned() else {
                continue;
            };
            match junction::compress(&info.expanded, &dir) {
                Ok(short) => {
                    // The link may be scheduled for removal from an earlier expand.
                    let key = winpath_core::pathlist::normalize(&short);
                    self.pending_link_removals
                        .retain(|l| winpath_core::pathlist::normalize(l) != key);
                    self.model.ws.replace(scope, i, short);
                    done += 1;
                }
                Err(e) => errors.push(format!("{}: {e}", info.expanded)),
            }
        }
        if errors.is_empty() {
            self.notify(Level::Success, fmt(tr.compressed, &[&done]));
        } else {
            self.notify(Level::Error, fmt(tr.compress_error, &[&errors.join("; ")]));
        }
    }

    fn expand(&mut self, i: usize) {
        let tr = self.model.tr;
        let scope = self.scope();
        let Some(info) = self.model.analysis(scope).entries.get(i).cloned() else {
            return;
        };
        if !info.expandable {
            return;
        }
        match sys_junction::target(info.expanded.as_ref()) {
            Ok(target) => {
                let target = target.to_string_lossy().into_owned();
                self.model.ws.replace(scope, i, target.clone());
                if winpath_core::pathlist::is_within(
                    &info.expanded,
                    &self.model.config.junction_dir,
                ) {
                    self.pending_link_removals.push(info.expanded);
                }
                self.notify(Level::Success, fmt(tr.expanded, &[&target]));
            }
            Err(e) => self.notify(Level::Error, fmt(tr.expand_error, &[&e])),
        }
    }

    fn save(&mut self) {
        let tr = self.model.tr;
        let backups = self.backup_store();
        let mut saved = Vec::new();
        for s in [Scope::System, Scope::User] {
            if !self.model.ws.is_dirty(s) {
                continue;
            }
            if !self.model.writable(s) {
                self.notify(Level::Error, tr.need_admin);
                return;
            }
            match self.model.ws.save(s, &self.store, backups.as_ref()) {
                Ok(_) => saved.push(self.model.scope_name(s)),
                Err(e) => {
                    let text = fmt(tr.save_error, &[&self.model.scope_name(s), &e]);
                    self.notify(Level::Error, text);
                    return;
                }
            }
        }
        self.remove_unused_links();
        if saved.is_empty() {
            self.notify(Level::Info, tr.nothing_to_save);
        } else {
            self.notify(Level::Success, fmt(tr.saved, &[&saved.join(", ")]));
        }
    }

    /// Deletes junctions from earlier expands that no saved PATH uses anymore.
    fn remove_unused_links(&mut self) {
        let dir = self.model.config.junction_dir.clone();
        let links = std::mem::take(&mut self.pending_link_removals);
        for link in links {
            let key = entry_key(&link, &self.probe);
            let used = Scope::ALL.iter().any(|&s| {
                self.model
                    .ws
                    .saved_entries(s)
                    .iter()
                    .chain(self.model.ws.entries(s))
                    .any(|e| entry_key(e, &self.probe) == key)
            });
            if used {
                continue;
            }
            if let Err(e) = junction::expand(&link, &dir, true) {
                let text = fmt(self.model.tr.link_remove_error, &[&link, &e]);
                self.notify(Level::Warning, text);
            }
        }
    }

    fn refresh_backups(&mut self) {
        let Some(store) = self.backup_store() else {
            self.model.backups.clear();
            return;
        };
        match store.list() {
            Ok(list) => {
                self.model.backups = list
                    .into_iter()
                    .map(|info| {
                        let b = store.load(&info.path).ok();
                        (info, b)
                    })
                    .collect();
            }
            Err(e) => {
                let text = fmt(self.model.tr.backups_error, &[&e]);
                self.notify(Level::Error, text);
            }
        }
    }

    fn restore_backup(&mut self, path: &std::path::Path, scope: Scope) {
        let tr = self.model.tr;
        let Some(store) = self.backup_store() else {
            return;
        };
        match store.load(path) {
            Ok(b) => {
                self.model.ws.set_entries(scope, b.entries(scope).to_vec());
                self.model.scope = scope;
                let text = fmt(
                    tr.backup_loaded,
                    &[&self.model.scope_name(scope), &b.entries(scope).len()],
                );
                self.notify(Level::Info, text);
            }
            Err(e) => self.notify(Level::Error, fmt(tr.backups_error, &[&e])),
        }
    }
}

impl Notice {
    pub fn new(text: String, level: Level) -> Self {
        Self {
            text,
            level,
            at: Instant::now(),
        }
    }

    /// Informational messages fade out; warnings and errors stay.
    pub fn expired(&self) -> bool {
        matches!(self.level, Level::Info | Level::Success)
            && self.at.elapsed() > Duration::from_secs(8)
    }
}

impl App {
    /// Remembers the window size, writing the config once resizing has
    /// stopped — so the size survives even if the process is killed.
    fn track_window_size(&mut self, ctx: &egui::Context) {
        const SETTLE: Duration = Duration::from_millis(500);
        let (rect, minimized) = ctx.input(|i| {
            (
                i.viewport().inner_rect,
                i.viewport().minimized.unwrap_or(false),
            )
        });
        if let Some(rect) = rect.filter(|r| !minimized && r.width() >= 200.0 && r.height() >= 150.0)
        {
            let size = [rect.width().round(), rect.height().round()];
            if self.model.config.window_size != Some(size) {
                self.model.config.window_size = Some(size);
                self.resized_at = Some(Instant::now());
            }
        }
        if let Some(at) = self.resized_at {
            if at.elapsed() >= SETTLE {
                self.resized_at = None;
                self.persist_config();
            } else {
                ctx.request_repaint_after(SETTLE);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        collect_input(&ctx, &self.model, &mut self.state, &mut actions);

        self.track_window_size(&ctx);
        if self.model.notice.as_ref().is_some_and(Notice::expired) {
            self.model.notice = None;
        }

        views::draw(ui, &self.model, &mut self.state, &mut actions);

        for action in actions {
            self.apply(&ctx, action);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist_config();
    }
}

/// Translates global keyboard shortcuts, dropped files and close requests.
fn collect_input(ctx: &egui::Context, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let text_focused = ctx.memory(|m| m.focused().is_some());
    let shortcut = |m, k| KeyboardShortcut::new(m, k);

    ctx.input_mut(|i| {
        if i.consume_shortcut(&shortcut(Modifiers::COMMAND, Key::S)) {
            out.push(Action::Save);
        }
        if i.consume_shortcut(&shortcut(Modifiers::NONE, Key::F5)) {
            out.push(Action::Reload);
        }
        if i.consume_shortcut(&shortcut(Modifiers::COMMAND, Key::F)) {
            state.focus_search = true;
        }
        if !text_focused {
            if i.consume_shortcut(&shortcut(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
                || i.consume_shortcut(&shortcut(Modifiers::COMMAND, Key::Y))
            {
                out.push(Action::Redo);
            }
            if i.consume_shortcut(&shortcut(Modifiers::COMMAND, Key::Z)) {
                out.push(Action::Undo);
            }
        }
        if !i.raw.dropped_files.is_empty() && model.writable(model.scope) {
            let paths: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect();
            out.push(Action::AddDropped(paths));
        }
        if i.viewport().close_requested() {
            out.push(Action::CloseRequested);
        }
    });
}
