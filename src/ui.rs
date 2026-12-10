use crate::i18n::{Lang, t};
use crate::junction;
use crate::registry::{self, Scope, is_admin, is_developer_mode, restart_as_admin};
use crate::storage::{self, AppConfig};
use eframe::egui;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMode {
    All,
    Issues,
    Broken,
    Duplicates,
    Long,
}

#[derive(Clone)]
struct PathEntry {
    path: String,
    exists: bool,
    is_duplicate: bool,
    is_cross_duplicate: bool,
}

pub struct PathSolverApp {
    scope: Scope,
    lang: Lang,
    config: AppConfig,
    entries: Vec<PathEntry>,
    other_scope_paths: HashSet<String>,
    new_path_input: String,
    search_query: String,
    filter_mode: FilterMode,
    status_msg: String,
    is_admin: bool,
    dev_mode: bool,
    window_size_applied: bool,
}

impl Default for PathSolverApp {
    fn default() -> Self {
        let config = storage::load_config();
        let initial_scope = if config.last_scope_is_machine {
            Scope::Machine
        } else {
            Scope::User
        };
        let lang = match config.lang.as_str() {
            "en" => Lang::En,
            _ => Lang::Ru,
        };
        let mut app = Self {
            scope: initial_scope,
            lang,
            config,
            entries: Vec::new(),
            other_scope_paths: HashSet::new(),
            new_path_input: String::new(),
            search_query: String::new(),
            filter_mode: FilterMode::All,
            status_msg: t(lang, "status.ready").to_string(),
            is_admin: is_admin(),
            dev_mode: is_developer_mode(),
            window_size_applied: false,
        };
        app.reload();
        app
    }
}

impl PathSolverApp {
    fn normalize(p: &str) -> String {
        p.trim().trim_end_matches('\\').to_lowercase()
    }

    fn reload(&mut self) {
        let other_scope = match self.scope {
            Scope::User => Scope::Machine,
            Scope::Machine => Scope::User,
        };

        self.other_scope_paths = registry::read_path(other_scope)
            .unwrap_or_default()
            .into_iter()
            .map(|p| Self::normalize(&p))
            .collect();

        match registry::read_path(self.scope) {
            Ok(raw_paths) => {
                self.entries = raw_paths
                    .into_iter()
                    .map(|p| PathEntry {
                        path: p,
                        exists: false,
                        is_duplicate: false,
                        is_cross_duplicate: false,
                    })
                    .collect();
                self.recalculate_flags();
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.loaded")
                )
                .replace("{}", &self.entries.len().to_string());
            }
            Err(e) => {
                self.entries.clear();
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.read_error")
                )
                .replace("{}", &e.to_string());
            }
        }
    }

    fn persist_config(&mut self) {
        self.config.last_scope_is_machine = self.scope == Scope::Machine;
        storage::save_config(&self.config);
    }

    fn total_len(&self) -> usize {
        if self.entries.is_empty() {
            0
        } else {
            self.entries.iter().map(|e| e.path.len()).sum::<usize>() + (self.entries.len() - 1)
        }
    }

    fn recalculate_flags(&mut self) {
        let mut seen = HashSet::new();
        for entry in &mut self.entries {
            let norm = Self::normalize(&entry.path);
            entry.is_duplicate = !seen.insert(norm.clone());
            entry.is_cross_duplicate = self.other_scope_paths.contains(&norm);
            entry.exists = Path::new(&entry.path).exists();
        }
    }

    fn deduplicate(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| !e.is_duplicate);
        self.status_msg = format!(
            "{}",
            t(self.lang, "status.deduped")
        )
        .replace("{}", &(before - self.entries.len()).to_string());
    }

    fn remove_cross_duplicates(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| !e.is_cross_duplicate);
        self.status_msg = format!(
            "{}",
            t(self.lang, "status.removed_cross")
        )
        .replace("{}", &(before - self.entries.len()).to_string());
    }

    fn remove_missing(&mut self) {
        let before = self.entries.len();
        self.recalculate_flags();
        self.entries.retain(|e| e.exists);
        self.status_msg = format!(
            "{}",
            t(self.lang, "status.removed_missing")
        )
        .replace("{}", &(before - self.entries.len()).to_string());
    }

    fn can_compress_entry(&self, entry: &PathEntry) -> bool {
        let base_prefix = self.config.junction_dir.to_lowercase();
        let lower = entry.path.to_lowercase();
        entry.exists
            && entry.path.len() >= self.config.min_compress_len
            && !lower.starts_with(&base_prefix)
            && !lower.starts_with(r"c:\windows")
            && !entry.path.contains('%')
    }

    fn matches_filter(&self, entry: &PathEntry, query_lower: &str) -> bool {
        if !query_lower.is_empty() && !entry.path.to_lowercase().contains(query_lower) {
            return false;
        }

        match self.filter_mode {
            FilterMode::All => true,
            FilterMode::Issues => !entry.exists || entry.is_duplicate || entry.is_cross_duplicate,
            FilterMode::Broken => !entry.exists,
            FilterMode::Duplicates => entry.is_duplicate || entry.is_cross_duplicate,
            FilterMode::Long => self.can_compress_entry(entry),
        }
    }

    fn compress_one(&mut self, idx: usize) {
        let target = &self.entries[idx].path;
        match junction::create_short_junction(target, &self.config.junction_dir) {
            Ok(short_path) => {
                self.entries[idx].path = short_path.clone();
                self.recalculate_flags();
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.compressed")
                )
                .replace("{}", &short_path);
            }
            Err(e) => {
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.junction_error")
                )
                .replace("{}", &e.to_string());
            }
        }
    }

    fn compress_all_long(&mut self) {
        let mut count = 0;
        for i in 0..self.entries.len() {
            if self.can_compress_entry(&self.entries[i]) {
                let p = &self.entries[i].path;
                if let Ok(short_path) = junction::create_short_junction(p, &self.config.junction_dir) {
                    self.entries[i].path = short_path;
                    count += 1;
                }
            }
        }
        self.recalculate_flags();
        self.status_msg = format!(
            "{}",
            t(self.lang, "status.mass_compressed")
        )
        .replace("{}", &count.to_string());
    }

    fn expand_one(&mut self, idx: usize) {
        let link = &self.entries[idx].path;
        match junction::expand_junction(link) {
            Ok(original_path) => {
                self.entries[idx].path = original_path.clone();
                self.recalculate_flags();
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.expanded")
                )
                .replace("{}", &original_path);
            }
            Err(e) => {
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.expand_error")
                )
                .replace("{}", &e.to_string());
            }
        }
    }

    fn move_to_other_scope(&mut self, idx: usize) {
        let path = self.entries[idx].path.trim().to_string();
        let other_scope = match self.scope {
            Scope::User => Scope::Machine,
            Scope::Machine => Scope::User,
        };
        let norm = Self::normalize(&path);

        let result = (|| -> std::io::Result<bool> {
            let mut other_paths = registry::read_path(other_scope)?;
            let already = other_paths.iter().any(|p| Self::normalize(p) == norm);

            storage::create_backup(self.scope)?;
            if !already {
                other_paths.push(path.clone());
                registry::write_path(other_scope, &other_paths)?;
            }
            // Удаляем путь из текущей ветки в реестре (остальные несохранённые правки не трогаем)
            let mut current = registry::read_path(self.scope)?;
            let before = current.len();
            current.retain(|p| Self::normalize(p) != norm);
            if current.len() != before {
                registry::write_path(self.scope, &current)?;
            }
            Ok(already)
        })();

        match result {
            Ok(already) => {
                self.entries.retain(|e| Self::normalize(&e.path) != norm);
                self.other_scope_paths.insert(norm);
                self.recalculate_flags();
                let target = match other_scope {
                    Scope::User => t(self.lang, "scope.user"),
                    Scope::Machine => t(self.lang, "scope.machine"),
                };
                let key = if already { "status.already_in_other" } else { "status.moved" };
                self.status_msg = t(self.lang, key)
                    .replacen("{}", &path, 1)
                    .replacen("{}", target, 1);
            }
            Err(e) => {
                self.status_msg = t(self.lang, "status.move_error").replace("{}", &e.to_string());
            }
        }
    }

    fn save(&mut self) {
        self.persist_config();

        // 1. Создаем автоматический JSON-снимок текущего реестра перед записью
        let backup_info = match storage::create_backup(self.scope) {
            Ok(path) => path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("backup.json")
                .to_string(),
            Err(e) => {
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.backup_error")
                )
                .replace("{}", &e.to_string());
                return;
            }
        };

        // 2. Пишем обновленный список в реестр
        let paths: Vec<String> = self.entries.iter().map(|e| e.path.clone()).collect();
        match registry::write_path(self.scope, &paths) {
            Ok(()) => {
                self.status_msg = format!(
                    "{} | {}",
                    t(self.lang, "status.saved_backup"),
                    backup_info
                )
                .replace("{}", &self.total_len().to_string());
            }
            Err(e) => {
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.save_error")
                )
                .replace("{}", &e.to_string());
            }
        }
    }

    fn restore_latest_backup(&mut self) {
        match storage::load_latest_backup() {
            Ok(backup) => {
                let restored = match self.scope {
                    Scope::User => backup.user_path,
                    Scope::Machine => backup.machine_path,
                };
                self.entries = restored
                    .into_iter()
                    .map(|p| PathEntry {
                        path: p,
                        exists: false,
                        is_duplicate: false,
                        is_cross_duplicate: false,
                    })
                    .collect();
                self.recalculate_flags();
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.backup_loaded")
                )
                .replace("{}", &self.entries.len().to_string());
            }
            Err(e) => {
                self.status_msg = format!(
                    "{}",
                    t(self.lang, "status.backup_load_error")
                )
                .replace("{}", &e.to_string());
            }
        }
    }
}

impl eframe::App for PathSolverApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            // Применяем сохранённый размер окна при первом запуске
            // (размер уже задан в NativeOptions в main.rs, здесь только помечаем как применённый)
            if !self.window_size_applied {
                self.window_size_applied = true;
            }

            // Сохраняем размер окна при ресайзе
            let screen_size = ui
                .ctx()
                .input(|i| i.raw.screen_rect.expect("screen_rect").size());
            if (screen_size.x - self.config.window_width).abs() > 1.0
                || (screen_size.y - self.config.window_height).abs() > 1.0
            {
                self.config.window_width = screen_size.x;
                self.config.window_height = screen_size.y;
                self.persist_config();
            }

            // Верхняя панель: название, выбор ветки, язык, обновление
            ui.horizontal(|ui| {
                ui.separator();
                if ui
                    .selectable_value(&mut self.scope, Scope::User, t(self.lang, "scope.user"))
                    .changed()
                {
                    self.persist_config();
                    self.reload();
                }
                if ui
                    .selectable_value(&mut self.scope, Scope::Machine, t(self.lang, "scope.machine"))
                    .changed()
                {
                    self.persist_config();
                    self.reload();
                }
                ui.separator();
                ui.label(t(self.lang, "lang.label"));
                let ru_name = Lang::Ru.name();
                let en_name = Lang::En.name();
                if ui.selectable_value(&mut self.lang, Lang::Ru, ru_name).changed() {
                    self.config.lang = "ru".to_string();
                    self.persist_config();
                    self.reload();
                }
                if ui.selectable_value(&mut self.lang, Lang::En, en_name).changed() {
                    self.config.lang = "en".to_string();
                    self.persist_config();
                    self.reload();
                }
                if ui.button(t(self.lang, "btn.refresh")).clicked() {
                    self.reload();
                }
                ui.separator();
                if self.is_admin {
                    ui.colored_label(egui::Color32::LIGHT_GREEN, t(self.lang, "status.admin"));
                } else {
                    ui.colored_label(egui::Color32::LIGHT_RED, t(self.lang, "status.not_admin"));
                }
                if self.dev_mode {
                    ui.colored_label(egui::Color32::LIGHT_BLUE, t(self.lang, "status.dev_mode"));
                }
            });

            ui.separator();

            let can_edit = self.scope == Scope::User || self.is_admin;

            if !can_edit {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 165, 0),
                        t(self.lang, "status.readonly_system"),
                    );
                    if ui
                        .button(t(self.lang, "btn.restart_admin"))
                        .on_hover_text(t(self.lang, "tooltip.restart_admin"))
                        .clicked()
                    {
                        self.persist_config();
                        match restart_as_admin() {
                            Ok(()) => std::process::exit(0),
                            Err(e) => {
                                self.status_msg = format!(
                                    "{}",
                                    t(self.lang, "status.restart_admin_error")
                                )
                                .replace("{}", &e.to_string());
                            }
                        }
                    }
                });
            }

            // Предупреждение, если диск папки ссылок не поддерживает NTFS Junctions
            let junctions_supported = junction::supports_junctions(&self.config.junction_dir);
            if !junctions_supported {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    t(self.lang, "status.no_ntfs_warning"),
                );
            }

            // Панель инструментов (доступна только при can_edit)
            ui.add_enabled_ui(can_edit, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(t(self.lang, "label.junction_dir"));
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.config.junction_dir).desired_width(100.0))
                        .lost_focus()
                    {
                        self.persist_config();
                    }

                    if ui.button(t(self.lang, "btn.deduplicate")).clicked() {
                        self.deduplicate();
                    }
                    if ui.button(t(self.lang, "btn.remove_cross")).clicked() {
                        self.remove_cross_duplicates();
                    }
                    if ui.button(t(self.lang, "btn.remove_missing")).clicked() {
                        self.remove_missing();
                    }
                    if ui.button(t(self.lang, "btn.compress_all")).clicked() {
                        self.compress_all_long();
                    }
                    if ui.button(t(self.lang, "btn.save")).clicked() {
                        self.save();
                    }
                    if ui
                        .button(t(self.lang, "btn.restore"))
                        .on_hover_text(t(self.lang, "tooltip.restore"))
                        .clicked()
                    {
                        self.restore_latest_backup();
                    }
                });
                ui.separator();
                if ui
                    .button(t(self.lang, "btn.backups_folder"))
                    .on_hover_text(t(self.lang, "tooltip.backups_folder"))
                    .clicked()
                {
                    if let Some(dir) = storage::backups_dir() {
                        let _ = Command::new("explorer").arg(dir).spawn();
                    }
                }
            });

            // Индикатор длины и статус
            let len = self.total_len();
            let len_color = if len > 2047 {
                egui::Color32::LIGHT_RED
            } else {
                egui::Color32::LIGHT_GREEN
            };
            let cross_count = self.entries.iter().filter(|e| e.is_cross_duplicate).count();
            ui.horizontal(|ui| {
                ui.colored_label(
                    len_color,
                    format!(
                        "{}",
                        t(self.lang, "label.path_len")
                    )
                    .replace("{}", &len.to_string()),
                );
                if cross_count > 0 {
                    ui.separator();
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 165, 0),
                        format!(
                            "{}",
                            t(self.lang, "label.cross_count")
                        )
                        .replace("{}", &cross_count.to_string()),
                    );
                }
                ui.separator();
                ui.label(&self.status_msg);
            });

            ui.separator();

            // Резиновое поле добавления нового пути (доступно только при can_edit)
            ui.add_enabled_ui(can_edit, |ui| {
                ui.horizontal(|ui| {
                    let btn_width = 95.0;
                    let input_width = (ui.available_width() - btn_width - 8.0).max(150.0);

                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_path_input)
                            .hint_text(t(self.lang, "hint.new_path"))
                            .desired_width(input_width),
                    );
                    if ui
                        .add_sized([btn_width, 20.0], egui::Button::new(t(self.lang, "btn.add")))
                        .clicked()
                        && !self.new_path_input.trim().is_empty()
                    {
                        self.entries.push(PathEntry {
                            path: self.new_path_input.trim().to_string(),
                            exists: false,
                            is_duplicate: false,
                            is_cross_duplicate: false,
                        });
                        self.new_path_input.clear();
                        self.recalculate_flags();
                    }
                });
            });

            // Панель поиска и фильтрации
            ui.horizontal_wrapped(|ui| {
                ui.label(t(self.lang, "label.filter"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .hint_text(t(self.lang, "hint.search"))
                        .desired_width(200.0),
                );
                if !self.search_query.is_empty()
                    && ui.button("✕").on_hover_text(t(self.lang, "btn.clear_search")).clicked()
                {
                    self.search_query.clear();
                }
                ui.separator();
                ui.selectable_value(&mut self.filter_mode, FilterMode::All, t(self.lang, "filter.all"));
                ui.selectable_value(
                    &mut self.filter_mode,
                    FilterMode::Issues,
                    t(self.lang, "filter.issues"),
                );
                ui.selectable_value(
                    &mut self.filter_mode,
                    FilterMode::Broken,
                    t(self.lang, "filter.broken"),
                );
                ui.selectable_value(
                    &mut self.filter_mode,
                    FilterMode::Duplicates,
                    t(self.lang, "filter.duplicates"),
                );
                ui.selectable_value(
                    &mut self.filter_mode,
                    FilterMode::Long,
                    t(self.lang, "filter.long"),
                );
            });
            ui.separator();
            // Резиновый список путей с учетом фильтра (доступно только при can_edit)
            ui.add_enabled_ui(can_edit, |ui| {
                let mut to_remove = None;
                let mut to_compress = None;
                let mut to_expand = None;
                let mut to_move = None;
                let mut needs_recalc = false;
                let query_lower = self.search_query.trim().to_lowercase();
                let other_name = match self.scope {
                    Scope::User => t(self.lang, "scope.machine"),
                    Scope::Machine => t(self.lang, "scope.user"),
                };
                // Предварительно собираем индексы подходящих строк, чтобы сохранить оригинальный индекс в self.entries
                let visible_indices: Vec<usize> = self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| self.matches_filter(e, &query_lower))
                    .map(|(i, _)| i)
                    .collect();
                ui.label(
                    egui::RichText::new(format!(
                        "{}",
                        t(self.lang, "label.shown")
                    )
                    .replace("{}", &visible_indices.len().to_string())
                    .replace("{}", &self.entries.len().to_string()))
                    .small()
                    .weak(),
                );
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for i in visible_indices {
                            let can_compress = self.can_compress_entry(&self.entries[i]);
                            let entry = &mut self.entries[i];
                            let is_junc = junction::is_junction(&entry.path);
                            ui.horizontal(|ui| {
                                let (color, tip) = if !entry.exists {
                                    (
                                        egui::Color32::RED,
                                        t(self.lang, "tip.missing").to_string(),
                                    )
                                } else if entry.is_duplicate {
                                    (
                                        egui::Color32::YELLOW,
                                        t(self.lang, "tip.duplicate").to_string(),
                                    )
                                } else if entry.is_cross_duplicate {
                                    (
                                        egui::Color32::from_rgb(255, 165, 0),
                                        format!(
                                            "{}",
                                            t(self.lang, "tip.cross_duplicate")
                                        )
                                        .replace("{}", other_name),
                                    )
                                } else {
                                    (egui::Color32::GREEN, t(self.lang, "tip.ok").to_string())
                                };
                                ui.colored_label(color, "●").on_hover_text(tip);
                                let right_controls_width = 240.0;
                                let text_width =
                                    (ui.available_width() - right_controls_width).max(150.0);
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut entry.path)
                                            .desired_width(text_width),
                                    )
                                    .changed()
                                {
                                    needs_recalc = true;
                                }
                                let move_key = match self.scope {
                                    Scope::User => "btn.move_to_machine",
                                    Scope::Machine => "btn.move_to_user",
                                };
                                if can_compress && junctions_supported {
                                    if ui
                                        .add_sized([82.0, 20.0], egui::Button::new(t(self.lang, "btn.junction")))
                                        .clicked()
                                    {
                                        to_compress = Some(i);
                                    }
                                } else if is_junc {
                                    if ui
                                        .add_sized([82.0, 20.0], egui::Button::new(t(self.lang, "btn.expand")))
                                        .on_hover_text(t(self.lang, "tooltip.expand"))
                                        .clicked()
                                    {
                                        to_expand = Some(i);
                                    }
                                } else {
                                    ui.add_space(86.0);
                                }
                                if ui.add_sized([24.0, 20.0], egui::Button::new(t(self.lang, "btn.remove"))).clicked() {
                                    to_remove = Some(i);
                                }
                                let can_move = self.scope == Scope::Machine || self.is_admin;
                                if ui
                                    .add_enabled_ui(can_move, |ui| {
                                        ui.add_sized([95.0, 20.0], egui::Button::new(t(self.lang, move_key)))
                                    })
                                    .inner
                                    .on_hover_text(t(self.lang, "tooltip.move_to_other"))
                                    .clicked()
                                {
                                    to_move = Some(i);
                                }
                            });
                        }
                    });
                if let Some(idx) = to_compress {
                    self.compress_one(idx);
                }
                if let Some(idx) = to_remove {
                    self.entries.remove(idx);
                    needs_recalc = true;
                }
                if let Some(idx) = to_expand {
                    self.expand_one(idx);
                }
                if let Some(idx) = to_move {
                    self.move_to_other_scope(idx);
                }
                if needs_recalc {
                    self.recalculate_flags();
                }
            });
        });
    }
}
