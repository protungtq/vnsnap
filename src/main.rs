#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod clipboard;
mod config;
mod editor;
mod hotkey;
mod tray;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VSnap")
            .with_inner_size([520.0, 420.0])
            .with_visible(false),
        ..Default::default()
    };
    eframe::run_native(
        "VSnap",
        options,
        Box::new(|_cc| Ok(Box::new(app::VSnapApp::new()))),
    )
}
