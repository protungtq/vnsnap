#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod clipboard;
mod config;
mod editor;
mod fonts;
mod hotkey;
mod tray;
mod uploader;

use std::io::Write;

pub fn log_line(msg: &str) {
    if let Some(dirs) = directories::ProjectDirs::from("", "", "VSnap") {
        let dir = dirs.config_dir();
        let _ = std::fs::create_dir_all(dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("vsnap.log")) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
        }
    }
}

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        log_line(&format!("PANIC: {info}"));
    }));
    log_line("VSnap starting");
    let options = eframe::NativeOptions {
        // wgpu (DirectX/Vulkan) thay OpenGL: một số máy Windows render
        // bằng glow/OpenGL ra màn hình đen hoàn toàn.
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("VSnap — Cài đặt")
            .with_inner_size([680.0, 720.0])
            .with_min_inner_size([560.0, 520.0])
            // Hiện cửa sổ khi mở để người dùng biết app đang chạy;
            // đóng cửa sổ sẽ ẩn xuống tray (xử lý trong app.rs).
            .with_visible(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "VSnap",
        options,
        Box::new(|cc| {
            // Font hệ thống (Segoe UI trên Windows) để đủ dấu tiếng Việt.
            fonts::install(&cc.egui_ctx);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            // Cửa sổ ẩn/minimize trên Windows có thể không được eframe gọi
            // update(), khiến hotkey/menu tray không được poll. Thread này
            // đánh thức event loop định kỳ để update() luôn chạy.
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(100));
                ctx.request_repaint();
            });
            Ok(Box::new(app::VSnapApp::new(cc.egui_ctx.clone())))
        }),
    );
    if let Err(e) = &result {
        log_line(&format!("run_native error: {e}"));
    }
    result
}
