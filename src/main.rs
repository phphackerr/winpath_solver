#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod junction;
mod registry;
mod ui;

use eframe::egui;
use ui::PathSolverApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 540.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Path Solver",
        options,
        Box::new(|_cc| Ok(Box::new(PathSolverApp::default()))),
    )
}
