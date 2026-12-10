//! Drawing code. Views read the [`Model`], keep widget state in
//! [`UiState`] and report user intent as [`Action`]s.

mod dialogs;
mod footer;
mod header;
mod list;
mod toolbar;

use crate::app::{Action, Model, UiState};
use eframe::egui;

pub fn draw(ui: &mut egui::Ui, model: &Model, state: &mut UiState, out: &mut Vec<Action>) {
    egui::Panel::top("header")
        .frame(
            egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(14, 10)),
        )
        .show(ui, |ui| header::show(ui, model, out));

    egui::Panel::bottom("footer")
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(14, 8)))
        .show(ui, |ui| footer::show(ui, model, out));

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin::symmetric(14, 10)))
        .show(ui, |ui| {
            toolbar::show(ui, model, state, out);
            ui.add_space(4.0);
            list::show(ui, model, state, out);
        });

    dialogs::show(ui.ctx(), model, state, out);
}
