use image::RgbaImage;

pub fn capture_primary_monitor() -> Result<RgbaImage, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .ok_or("Không tìm thấy màn hình")?;
    let mut img = monitor.capture_image().map_err(|e| e.to_string())?;
    force_opaque(&mut img);
    Ok(img)
}

pub fn capture_focused_window() -> Result<RgbaImage, String> {
    let windows = xcap::Window::all().map_err(|e| e.to_string())?;
    let focused = windows.iter().find(|w| {
        w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(true)
    });
    let window = match focused {
        Some(w) => Some(w),
        None => windows
            .iter()
            .filter(|w| !w.is_minimized().unwrap_or(true))
            .max_by_key(|w| {
                let width = w.width().unwrap_or(0) as u64;
                let height = w.height().unwrap_or(0) as u64;
                width * height
            }),
    }
    .ok_or("Không tìm thấy cửa sổ để chụp")?;
    let mut img = window.capture_image().map_err(|e| e.to_string())?;
    force_opaque(&mut img);
    Ok(img)
}

pub fn crop(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> RgbaImage {
    let x = x.min(img.width().saturating_sub(1));
    let y = y.min(img.height().saturating_sub(1));
    let w = w.min(img.width() - x).max(1);
    let h = h.min(img.height() - y).max(1);
    image::imageops::crop_imm(img, x, y, w, h).to_image()
}

/// Ảnh chụp trên Windows thường có kênh alpha = 0, đưa lên texture egui sẽ
/// thành màn hình đen/trong suốt. Ép alpha đặc hoàn toàn.
pub fn force_opaque(img: &mut RgbaImage) {
    for px in img.pixels_mut() {
        px[3] = 255;
    }
}
