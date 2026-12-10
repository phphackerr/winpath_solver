//! Settings, backups and confirmation dialogs.

use crate::app::{Action, Dialog, Model, UiState};
use crate::i18n::fmt;
use crate::icons;
use crate::theme::Palette;
use eframe::egui::{self, RichText};
use winpath_core::Scope;
use winpath_core::sys::time::format_local;

pub fn show(ctx: &egui::Context, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    if model.show_settings {
        settings(ctx, model, state, out);
    }
    if model.show_backups {
        backups(ctx, model, out);
    }
    if let Some(dialog) = model.dialog {
        confirm(ctx, model, dialog, out);
    }
}

fn settings(ctx: &egui::Context, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(&ctx.global_style().visuals);
    let mut open = true;
    let draft = state
        .settings_draft
        .get_or_insert_with(|| model.config.clone());
    egui::Window::new(format!("{}  {}", icons::SETTINGS, tr.settings))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            egui::Grid::new("settings")
                .num_columns(2)
                .spacing([16.0, 10.0])
                .show(ui, |ui| {
                    ui.label(tr.junction_dir)
                        .on_hover_text(tr.junction_dir_tooltip);
                    ui.vertical(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.junction_dir)
                                .desired_width(240.0),
                        );
                        if !model.junctions_supported
                            && draft.junction_dir == model.config.junction_dir
                        {
                            ui.label(RichText::new(tr.no_ntfs).small().color(pal.error));
                        }
                    });
                    ui.end_row();

                    ui.label(tr.min_len).on_hover_text(tr.min_len_tooltip);
                    ui.add(egui::Slider::new(&mut draft.min_compress_len, 10..=120));
                    ui.end_row();

                    ui.label(tr.backups_keep);
                    ui.add(egui::Slider::new(&mut draft.backups_keep, 5..=500).logarithmic(true));
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let changed = *draft != model.config;
                if ui
                    .add_enabled(changed, egui::Button::new(tr.apply))
                    .clicked()
                {
                    out.push(Action::UpdateConfig(draft.clone()));
                }
                if ui.button(tr.close).clicked() {
                    out.push(Action::ShowSettings(false));
                }
            });
        });
    if !open {
        out.push(Action::ShowSettings(false));
    }
}

fn backups(ctx: &egui::Context, model: &Model, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(&ctx.global_style().visuals);
    let mut open = true;
    egui::Window::new(format!("{}  {}", icons::BACKUPS, tr.backups))
        .open(&mut open)
        .collapsible(false)
        .default_size([560.0, 360.0])
        .show(ctx, |ui| {
            ui.label(RichText::new(tr.backups_hint).color(pal.muted));
            ui.horizontal(|ui| {
                if ui
                    .button(format!("{}  {}", icons::FOLDER, tr.open_folder))
                    .clicked()
                {
                    out.push(Action::OpenBackupsFolder);
                }
                if ui
                    .button(format!("{}  {}", icons::RELOAD, tr.refresh))
                    .clicked()
                {
                    out.push(Action::RefreshBackups);
                }
            });
            ui.separator();
            if model.backups.is_empty() {
                ui.label(RichText::new(tr.no_backups).color(pal.muted));
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("backups")
                        .striped(true)
                        .num_columns(4)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for (info, backup) in &model.backups {
                                ui.label(
                                    RichText::new(format_local(info.timestamp_ms)).monospace(),
                                );
                                match info.trigger_scope {
                                    Some(s) => ui
                                        .label(fmt(tr.backup_before_save, &[&model.scope_name(s)])),
                                    None => ui.label(""),
                                };
                                match backup {
                                    Some(b) => {
                                        ui.label(
                                            RichText::new(fmt(
                                                tr.backup_counts,
                                                &[&b.user_path.len(), &b.system_path.len()],
                                            ))
                                            .color(pal.muted),
                                        );
                                        ui.horizontal(|ui| {
                                            for scope in Scope::ALL {
                                                let label = fmt(
                                                    tr.restore_into,
                                                    &[&model.scope_name(scope)],
                                                );
                                                if ui
                                                    .add_enabled(
                                                        model.writable(scope),
                                                        egui::Button::new(label).small(),
                                                    )
                                                    .on_hover_text(tr.restore_tooltip)
                                                    .on_disabled_hover_text(tr.need_admin)
                                                    .clicked()
                                                {
                                                    out.push(Action::RestoreBackup {
                                                        path: info.path.clone(),
                                                        scope,
                                                    });
                                                }
                                            }
                                        });
                                    }
                                    None => {
                                        ui.label(
                                            RichText::new(tr.backup_unreadable).color(pal.error),
                                        );
                                        ui.label("");
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    if !open {
        out.push(Action::ShowBackups(false));
    }
}

fn confirm(ctx: &egui::Context, model: &Model, dialog: Dialog, out: &mut Vec<Action>) {
    let tr = model.tr;
    let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
        ui.set_max_width(380.0);
        ui.heading(tr.unsaved_title);
        ui.add_space(4.0);
        match dialog {
            Dialog::UnsavedOnClose => {
                ui.label(tr.unsaved_close_text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            RichText::new(format!("{}  {}", icons::SAVE, tr.save_and_exit))
                                .strong(),
                        )
                        .clicked()
                    {
                        out.push(Action::ConfirmClose { save: true });
                    }
                    if ui.button(tr.exit_without_saving).clicked() {
                        out.push(Action::ConfirmClose { save: false });
                    }
                    if ui.button(tr.cancel).clicked() {
                        out.push(Action::CancelDialog);
                    }
                });
            }
            Dialog::UnsavedOnRestart => {
                ui.label(tr.unsaved_restart_text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(tr.restart_anyway).clicked() {
                        out.push(Action::RestartElevated { confirmed: true });
                    }
                    if ui.button(tr.cancel).clicked() {
                        out.push(Action::CancelDialog);
                    }
                });
            }
        }
    });
    if modal.should_close() {
        out.push(Action::CancelDialog);
    }
}
