#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod junction;
mod registry;
mod storage;
mod ui;

use eframe::egui;
use i18n::Lang;
use storage::load_config;
use ui::PathSolverApp;

fn main() -> eframe::Result {
    let config = load_config();
    let size = [config.window_width, config.window_height];

    let lang = match config.lang.as_str() {
        "en" => Lang::En,
        _ => Lang::Ru,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };

    eframe::run_native(
        t!(lang, "app.title"),
        options,
        Box::new(|_cc| Ok(Box::new(PathSolverApp::default()))),
    )
}

#[macro_export]
macro_rules! t {
    ($lang:expr, $key:expr) => {
        $crate::i18n::t($lang, $key)
    };
}
