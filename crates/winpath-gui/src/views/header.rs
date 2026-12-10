//! Title, scope tabs and global buttons.

use crate::app::{Action, Model};
use crate::i18n::{Lang, fmt};
use crate::icons;
use crate::theme::{self, Palette, chip};
use eframe::egui::{self, RichText};
use winpath_core::Scope;

pub fn show(ui: &mut egui::Ui, model: &Model, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(ui.visuals());
    ui.horizontal(|ui| {
        ui.label(RichText::new("WinPath").strong().size(18.0));
        ui.label(RichText::new("Solver").size(18.0).color(pal.muted));
        ui.add_space(16.0);

        for scope in Scope::ALL {
            let count = model.ws.entries(scope).len();
            let icon = match scope {
                Scope::User => icons::USER,
                Scope::System => icons::SYSTEM,
            };
            let dirty = if model.ws.is_dirty(scope) {
                icons::DIRTY
            } else {
                ""
            };
            let text = RichText::new(format!(
                "{icon}  {}  {count}  {dirty}",
                model.scope_name(scope)
            ))
            .size(15.0);
            let issues = model.analysis(scope).counts().issues;
            let resp = ui
                .selectable_label(model.scope == scope, text)
                .on_hover_text(fmt(tr.scope_tooltip, &[&scope.hive(), &count, &issues]));
            if resp.clicked() && model.scope != scope {
                out.push(Action::SwitchScope(scope));
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::icon_button(ui, true, icons::SETTINGS, pal.muted)
                .on_hover_text(tr.settings)
                .clicked()
            {
                out.push(Action::ShowSettings(!model.show_settings));
            }
            if theme::icon_button(ui, true, icons::BACKUPS, pal.magic)
                .on_hover_text(tr.backups)
                .clicked()
            {
                out.push(Action::ShowBackups(!model.show_backups));
            }
            if theme::icon_button(ui, true, icons::RELOAD, pal.accent)
                .on_hover_text(tr.reload_tooltip)
                .clicked()
            {
                out.push(Action::Reload);
            }
            egui::ComboBox::from_id_salt("lang")
                .width(64.0)
                .selected_text(model.lang.code().to_uppercase())
                .show_ui(ui, |ui| {
                    for lang in Lang::ALL {
                        if ui
                            .selectable_label(model.lang == lang, lang.name())
                            .clicked()
                            && model.lang != lang
                        {
                            out.push(Action::SetLang(lang));
                        }
                    }
                });
            if model.elevated {
                chip(ui, tr.badge_admin, pal.success).on_hover_text(tr.badge_admin_tooltip);
            } else {
                chip(ui, tr.badge_user, pal.muted).on_hover_text(tr.badge_user_tooltip);
            }
        });
    });
}
