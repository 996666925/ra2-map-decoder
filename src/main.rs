#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod convert;
mod theme;

use app::DecoderApp;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("红警2 地图解码器")
            .with_inner_size([740.0, 720.0])
            .with_min_inner_size([520.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "红警2 地图解码器",
        options,
        Box::new(|cc| Ok(Box::new(DecoderApp::new(cc)))),
    )
}
