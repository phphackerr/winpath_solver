//! Status bar: PATH length, messages, save/discard.

use crate::app::{Action, Level, Model};
use crate::i18n::fmt;
use crate::icons;
use crate::theme::{self, Palette};
use eframe::egui::{self, RichText};
use winpath_core::Scope;
use winpath_core::pathlist::LEGACY_LIMIT;

pub fn show(ui: &mut egui::Ui, model: &Model, out: &mut Vec<Action>) {
    let tr = model.tr;
    let pal = Palette::of(ui.visuals());
    let analysis = model.analysis(model.scope);

    ui.horizontal(|ui| {
        // Length meter.
        let len = analysis.length;
        let fraction = (len as f32 / LEGACY_LIMIT as f32).min(1.0);
        let color = match fraction {
            f if f >= 0.90 => pal.error,
            f if f >= 0.75 => pal.orange,
            f if f >= 0.60 => pal.duplicate,
            _ => pal.ok,
        };
        // The count goes next to the bar, not on it: text over a half-filled
        // bar sits on two backgrounds and is unreadable on one of them.
        let tip = fmt(tr.length_tooltip, &[&len, &LEGACY_LIMIT]);
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(120.0)
                .desired_height(10.0)
                .fill(color),
        )
        .on_hover_text(&tip);
        let label = RichText::new(format!("{len} / {LEGACY_LIMIT}")).monospace();
        let label = if fraction >= 0.60 {
            label.color(color)
        } else {
            label
        };
        ui.label(label).on_hover_text(tip);

        if let Some(notice) = &model.notice {
            let color = match notice.level {
                Level::Info => ui.visuals().text_color(),
                Level::Success => pal.success,
                Level::Warning => pal.warn_text,
                Level::Error => pal.error,
            };
            ui.add(egui::Label::new(RichText::new(&notice.text).color(color)).truncate())
                .on_hover_text(&notice.text);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let dirty: Vec<Scope> = Scope::ALL
                .into_iter()
                .filter(|&s| model.ws.is_dirty(s))
                .collect();
            let can_save = !dirty.is_empty() && dirty.iter().all(|&s| model.writable(s));
            let label = if dirty.len() > 1 {
                format!("{} ({})", tr.save, dirty.len())
            } else {
                tr.save.to_string()
            };
            let save = theme::labeled_button(icons::SAVE, pal.accent, &label).fill(if can_save {
                pal.accent.gamma_multiply(0.35)
            } else {
                egui::Color32::TRANSPARENT
            });
            if ui
                .add_enabled(can_save, save)
                .on_hover_text(tr.save_tooltip)
                .on_disabled_hover_text(if dirty.is_empty() {
                    tr.nothing_to_save
                } else {
                    tr.need_admin
                })
                .clicked()
            {
                out.push(Action::Save);
            }
            if ui
                .add_enabled(!dirty.is_empty(), egui::Button::new(tr.discard))
                .on_hover_text(tr.discard_tooltip)
                .clicked()
            {
                out.push(Action::Discard);
            }
            if !dirty.is_empty() {
                let names: Vec<&str> = dirty.iter().map(|&s| model.scope_name(s)).collect();
                ui.label(RichText::new(fmt(tr.unsaved, &[&names.join(", ")])).color(pal.warn_text));
            }
        });
    });
}
