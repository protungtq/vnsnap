//! Icon chính thức của VNSnap (chim Lạc + máy ảnh, bố gửi 31/12/2026).
//! File gốc 1254x1254 đã thu về 512x512, góc bo trong suốt, lưu dạng
//! base64 text (assets/icon.png.b64) vì GitHub App chỉ đẩy được file UTF-8.
//! Dùng chung cho icon cửa sổ (egui) và icon khay hệ thống (tray);
//! icon file .exe nhúng qua assets/icon.ico.b64 trong build.rs.

use base64::Engine;

const ICON_PNG_B64: &str = include_str!("../assets/icon.png.b64");

/// Giải mã icon và thu về kích thước yêu cầu, trả RGBA thô.
pub fn rgba(size: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let clean: String = ICON_PNG_B64.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean)
        .map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let img = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3);
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((rgba.into_raw(), w, h))
}

/// Icon cho cửa sổ egui/eframe (thanh tiêu đề + taskbar).
pub fn egui_icon() -> egui::IconData {
    match rgba(256) {
        Ok((pixels, width, height)) => egui::IconData {
            rgba: pixels,
            width,
            height,
        },
        // Không bao giờ xảy ra với icon nhúng sẵn; trả icon rỗng thay vì panic.
        Err(_) => egui::IconData {
            rgba: vec![0; 4],
            width: 1,
            height: 1,
        },
    }
}
