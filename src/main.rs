#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod convert;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let initial_files = app::initial_files_from_args();

    let viewport = egui::ViewportBuilder::default()
        .with_title("Rusty Convert")
        .with_inner_size([860.0, 560.0])
        .with_min_inner_size([620.0, 400.0])
        .with_drag_and_drop(true);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Rusty Convert",
        options,
        Box::new(move |cc| Ok(Box::new(app::RustyConvertApp::new(cc, initial_files)))),
    )
}
