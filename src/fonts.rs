//! Font hệ thống có đủ dấu tiếng Việt.
//!
//! Font mặc định của egui (Ubuntu-Light) thiếu nhiều glyph tiếng Việt
//! (đ, ặ, ữ, ơ...) nên chữ hiện ô vuông. Trên Windows dùng Segoe UI
//! có sẵn trong C:\Windows\Fonts; Linux/macOS dùng font hệ thống tương ứng.

const CANDIDATES: &[&str] = &[
    // Windows — Segoe UI đủ tiếng Việt, là font giao diện chuẩn của Windows.
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\tahoma.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    // Linux
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    // macOS
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
];

const BOLD_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\seguisb.ttf", // Segoe UI Semibold
    r"C:\Windows\Fonts\segoeuib.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
];

pub fn load_system_font() -> Option<Vec<u8>> {
    CANDIDATES.iter().find_map(|p| std::fs::read(p).ok())
}

fn load_bold_font() -> Option<Vec<u8>> {
    BOLD_CANDIDATES.iter().find_map(|p| std::fs::read(p).ok())
}

/// Nạp font hệ thống làm font chính của egui (đứng trước font mặc định,
/// font mặc định vẫn giữ làm dự phòng cho ký tự lạ).
pub fn install(ctx: &egui::Context) {
    let Some(bytes) = load_system_font() else {
        crate::log_line("fonts: khong tim thay font he thong, dung font mac dinh");
        return;
    };
    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert(
        "system".to_owned(),
        egui::FontData::from_owned(bytes),
    );
    if let Some(bold) = load_bold_font() {
        defs.font_data.insert(
            "system-bold".to_owned(),
            egui::FontData::from_owned(bold),
        );
    }
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = defs.families.entry(family).or_default();
        list.insert(0, "system".to_owned());
        if defs.font_data.contains_key("system-bold") {
            list.insert(1, "system-bold".to_owned());
        }
    }
    ctx.set_fonts(defs);
    crate::log_line("fonts: da nap font he thong (tieng Viet)");
}
