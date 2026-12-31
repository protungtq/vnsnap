#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod clipboard;
mod config;
mod editor;
mod fonts;
mod hotkey;
mod icon;
mod tray;
mod uploader;

use std::io::Write;

pub fn log_line(msg: &str) {
    if let Some(dirs) = directories::ProjectDirs::from("", "", "VNSnap") {
        let dir = dirs.config_dir();
        let _ = std::fs::create_dir_all(dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("vnsnap.log")) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
        }
    }
}

/// Chỉ cho một bản VNSnap chạy: bản cũ còn ở tray giữ phím tắt và icon tray,
/// mở thêm bản mới sẽ có hai icon, phím tắt của bản mới bị trùng và bấm
/// menu/phím tắt trông như không phản ứng. Nếu đã có bản đang chạy thì
/// hiện cửa sổ Cài đặt của bản đó lên rồi thoát bản mới.
#[cfg(windows)]
fn already_running() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    // Giữ tên mutex cũ của VSnap để bản VNSnap mới vẫn nhận ra bản cũ
    // đang chạy ở tray (tránh hai icon / trùng phím tắt khi nâng cấp).
    let name: Vec<u16> = "VSnapSingleInstanceMutex\0".encode_utf16().collect();
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        // Hiện cửa sổ của bản đang chạy (tiêu đề đầy đủ của cửa sổ VNSnap).
        for title in ["VNSnap — Cài đặt", "VNSnap", "VSnap — Cài đặt", "VSnap"] {
            let wide: Vec<u16> = format!("{title}\0").encode_utf16().collect();
            let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
                break;
            }
        }
        true
    }
}

#[cfg(not(windows))]
fn already_running() -> bool {
    false
}

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        log_line(&format!("PANIC: {info}"));
    }));
    log_line("VNSnap starting");
    if already_running() {
        log_line("VNSnap da chay o tray, hien cua so ban cu va thoat ban moi");
        return Ok(());
    }
    let options = eframe::NativeOptions {
        // wgpu (DirectX/Vulkan) thay OpenGL: một số máy Windows render
        // bằng glow/OpenGL ra màn hình đen hoàn toàn.
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("VNSnap — Cài đặt")
            .with_icon(icon::egui_icon())
            .with_inner_size([680.0, 720.0])
            .with_min_inner_size([560.0, 520.0])
            // Hiện cửa sổ khi mở để người dùng biết app đang chạy;
            // đóng cửa sổ sẽ ẩn xuống tray (xử lý trong app.rs).
            .with_visible(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "VNSnap",
        options,
        Box::new(|cc| {
            // Lưu HWND thật của cửa sổ để ẩn/hiện từ thread tray/hotkey.
            // Tuyệt đối không tìm cửa sổ theo tiêu đề: tiêu đề là
            // "VNSnap — Cài đặt" chứ không phải "VNSnap" nên FindWindowW
            // theo tên ngắn không bao giờ thấy, cửa sổ ẩn xuống tray
            // rồi không hiện lại được nữa.
            #[cfg(windows)]
            {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = cc.window_handle() {
                    if let RawWindowHandle::Win32(win) = handle.as_raw() {
                        app::set_window_hwnd(win.hwnd.get());
                    }
                }
            }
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
            Ok(Box::new(app::VNSnapApp::new(cc.egui_ctx.clone())))
        }),
    );
    if let Err(e) = &result {
        log_line(&format!("run_native error: {e}"));
    }
    result
}
