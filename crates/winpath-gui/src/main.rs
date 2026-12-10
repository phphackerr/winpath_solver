//! WinPath Solver — desktop app for the Windows PATH.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod icons;
mod theme;
mod views;

use eframe::egui;
use winpath_core::{AppPaths, Config};

/// The app icon, extracted from `assets/icon.ico` by `build.rs`.
mod icon {
    include!(concat!(env!("OUT_DIR"), "/icon.rs"));
}

fn main() -> eframe::Result {
    let paths = AppPaths::from_env();
    let config = paths
        .as_ref()
        .map(|p| Config::load(&p.config_file()))
        .unwrap_or_default();
    let tr = i18n::Lang::resolve(config.lang.as_deref()).tr();
    let size = config.window_size.unwrap_or([900.0, 620.0]);

    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_title(tr.app_title)
            .with_inner_size(size)
            .with_min_inner_size([680.0, 420.0])
            .with_drag_and_drop(true)
            .with_icon(egui::IconData {
                rgba: icon::RGBA.to_vec(),
                width: icon::SIZE,
                height: icon::SIZE,
            }),
        ..Default::default()
    };

    eframe::run_native(
        tr.app_title,
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(app::App::new(config, paths)))
        }),
    )
}
