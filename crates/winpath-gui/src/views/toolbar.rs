//! Warnings, the "add folder" field, search, filters and bulk actions.

use crate::app::{Action, Filter, Model, UiState};
use crate::i18n::fmt;
use crate::icons;
use crate::theme::{self, Palette, callout};
use eframe::egui::{self, RichText, containers::menu::MenuButton};
use winpath_core::Scope;
use winpath_core::pathlist::LEGACY_LIMIT;

const FIELD_MARGIN: egui::Vec2 = egui::vec2(8.0, 6.0);

pub fn show(ui: &mut egui::Ui, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    banners(ui, model, out);
    let tr = model.tr;
    let pal = Palette::of(ui.visuals());
    let writable = model.writable(model.scope);

    // Add a folder: button on the right, field fills the rest.
    ui.add_enabled_ui(writable, |ui| {
        // `horizontal` keeps the row one line tall; the inner layout fills it right-to-left.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_add = !state.new_path.trim().is_empty();
                let clicked = ui
                    .add_enabled(can_add, theme::labeled_button(icons::ADD, pal.add, tr.add))
                    .clicked();
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut state.new_path)
                        .hint_text(tr.add_hint)
                        .margin(FIELD_MARGIN)
                        .desired_width(ui.available_width()),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (clicked || enter) && can_add {
                    out.push(Action::Add(std::mem::take(&mut state.new_path)));
                }
            });
        });
    });

    // Search, filters, bulk actions.
    let counts = model.analysis(model.scope).counts();
    ui.horizontal(|ui| {
        let search = ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .hint_text(format!("{}  {}", icons::SEARCH, tr.search_hint))
                .margin(FIELD_MARGIN)
                .desired_width(220.0),
        );
        if std::mem::take(&mut state.focus_search) {
            search.request_focus();
        }
        if !state.search.is_empty()
            && theme::icon_button(ui, true, icons::CLEAR, pal.muted)
                .on_hover_text(tr.clear_search)
                .clicked()
        {
            state.search.clear();
        }
        ui.separator();

        let chips = [
            (
                Filter::All,
                tr.filter_all,
                counts.total,
                ui.visuals().text_color(),
            ),
            (Filter::Issues, tr.filter_issues, counts.issues, pal.error),
            (
                Filter::Missing,
                tr.filter_missing,
                counts.missing,
                pal.missing,
            ),
            (
                Filter::Duplicates,
                tr.filter_duplicates,
                counts.duplicates,
                pal.duplicate,
            ),
            (Filter::Shared, tr.filter_shared, counts.shared, pal.shared),
            (Filter::Long, tr.filter_long, counts.compressible, pal.link),
        ];
        for (filter, label, n, color) in chips {
            if filter != Filter::All && filter != state.filter && n == 0 {
                continue;
            }
            let text = RichText::new(format!("{label}  {n}"));
            let text = if filter == Filter::All {
                text
            } else {
                text.color(color)
            };
            if ui.selectable_label(state.filter == filter, text).clicked() {
                state.filter = filter;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(writable, |ui| {
                MenuButton::from_button(theme::labeled_button(
                    icons::CLEANUP,
                    pal.magic,
                    tr.cleanup,
                ))
                .ui(ui, |ui| {
                    let other = model.scope_name(model.scope.other());
                    let items = [
                        (
                            fmt(tr.cleanup_duplicates, &[&counts.duplicates]),
                            counts.duplicates,
                            Action::RemoveDuplicates,
                        ),
                        (
                            fmt(tr.cleanup_shared, &[&other, &counts.shared]),
                            counts.shared,
                            Action::RemoveShared,
                        ),
                        (
                            fmt(tr.cleanup_missing, &[&counts.missing]),
                            counts.missing,
                            Action::RemoveMissing,
                        ),
                    ];
                    for (label, n, action) in items {
                        if ui.add_enabled(n > 0, egui::Button::new(label)).clicked() {
                            out.push(action);
                            ui.close();
                        }
                    }
                    ui.separator();
                    let compress = theme::labeled_button(
                        icons::COMPRESS,
                        pal.link,
                        &fmt(tr.compress_all, &[&counts.compressible]),
                    );
                    if ui
                        .add_enabled(
                            counts.compressible > 0 && model.junctions_supported,
                            compress,
                        )
                        .on_hover_text(fmt(tr.compress_all_tooltip, &[&model.config.junction_dir]))
                        .clicked()
                    {
                        out.push(Action::CompressAll);
                        ui.close();
                    }
                });
            });
            if theme::icon_button(ui, model.ws.can_redo(), icons::REDO, pal.accent)
                .on_hover_text(tr.redo)
                .clicked()
            {
                out.push(Action::Redo);
            }
            if theme::icon_button(ui, model.ws.can_undo(), icons::UNDO, pal.accent)
                .on_hover_text(tr.undo)
                .clicked()
            {
                out.push(Action::Undo);
            }
        });
    });
}

fn banners(ui: &mut egui::Ui, model: &Model, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(ui.visuals());
    let analysis = model.analysis(model.scope);
    let mut shown = false;
    let warn = |text: String| RichText::new(text).color(pal.warn_text);

    if model.scope == Scope::System && !model.elevated {
        callout(ui, pal.warn_fill, |ui| {
            ui.label(warn(format!("{}  {}", icons::LOCK, tr.readonly_system)));
            if ui
                .add(theme::labeled_button(
                    icons::ADMIN,
                    pal.accent,
                    tr.restart_admin,
                ))
                .clicked()
            {
                out.push(Action::RestartElevated { confirmed: false });
            }
        });
        shown = true;
    }
    if !model.junctions_supported {
        callout(ui, pal.warn_fill, |ui| {
            ui.label(warn(format!(
                "{}  {}",
                icons::WARN,
                fmt(tr.no_ntfs_banner, &[&model.config.junction_dir])
            )));
            if ui
                .add(theme::labeled_button(
                    icons::SETTINGS,
                    pal.muted,
                    tr.settings,
                ))
                .clicked()
            {
                out.push(Action::ShowSettings(true));
            }
        });
        shown = true;
    }
    if analysis.over_legacy_limit() {
        callout(ui, pal.warn_fill, |ui| {
            ui.label(warn(format!(
                "{}  {}",
                icons::WARN,
                fmt(tr.too_long_banner, &[&analysis.length, &LEGACY_LIMIT])
            )));
            let n = analysis.counts().compressible;
            if n > 0
                && model.writable(model.scope)
                && model.junctions_supported
                && ui
                    .add(theme::labeled_button(
                        icons::COMPRESS,
                        pal.link,
                        &fmt(tr.compress_all, &[&n]),
                    ))
                    .clicked()
            {
                out.push(Action::CompressAll);
            }
        });
        shown = true;
    }
    if shown {
        ui.add_space(6.0);
    }
}
