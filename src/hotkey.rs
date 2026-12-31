use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;

pub struct Hotkeys {
    pub _manager: GlobalHotKeyManager,
    pub region_id: u32,
    pub window_id: u32,
    pub fullscreen_id: u32,
    /// Nhãn phím tắt thực tế đã đăng ký được (để hiện trong Cài đặt).
    pub region_label: String,
    pub window_label: String,
    pub fullscreen_label: String,
    /// Cảnh báo thân thiện khi phím chính bị app khác (thường là VSnap cũ
    /// còn chạy ở tray) giữ mất và phải dùng phím dự phòng.
    pub warnings: Vec<String>,
}

struct Attempt {
    mods: Modifiers,
    label: &'static str,
}

/// Thứ tự thử: phím chính -> dự phòng. Trùng phím thường do bản VSnap cũ
/// chưa thoát ở tray, hoặc app chụp màn hình khác đang giữ.
fn attempts(key: &str) -> Vec<Attempt> {
    vec![
        Attempt {
            mods: Modifiers::CONTROL | Modifiers::SHIFT,
            label: match key {
                "A" => "Ctrl+Shift+A",
                "W" => "Ctrl+Shift+W",
                _ => "Ctrl+Shift+F",
            },
        },
        Attempt {
            mods: Modifiers::CONTROL | Modifiers::ALT,
            label: match key {
                "A" => "Ctrl+Alt+A",
                "W" => "Ctrl+Alt+W",
                _ => "Ctrl+Alt+F",
            },
        },
        Attempt {
            mods: Modifiers::ALT | Modifiers::SHIFT,
            label: match key {
                "A" => "Alt+Shift+A",
                "W" => "Alt+Shift+W",
                _ => "Alt+Shift+F",
            },
        },
    ]
}

fn register_one(
    manager: &GlobalHotKeyManager,
    code: Code,
    key: &str,
    action_name: &str,
    warnings: &mut Vec<String>,
) -> (u32, String) {
    let tries = attempts(key);
    let primary = tries[0].label;
    for (i, attempt) in tries.iter().enumerate() {
        let hotkey = HotKey::new(Some(attempt.mods), code);
        match manager.register(hotkey) {
            Ok(()) => {
                if i > 0 {
                    warnings.push(format!(
                        "{primary} đang bị ứng dụng khác giữ (thường là VSnap cũ còn ở khay hệ thống) nên {action_name} tạm dùng {}",
                        attempt.label
                    ));
                    crate::log_line(&format!(
                        "hotkey {primary} trung, dung du phong {}",
                        attempt.label
                    ));
                }
                return (hotkey.id(), attempt.label.to_owned());
            }
            Err(e) => {
                crate::log_line(&format!("hotkey {} loi: {e}", attempt.label));
            }
        }
    }
    warnings.push(format!(
        "Không đăng ký được phím tắt {action_name} ({primary} và các phím dự phòng đều bị giữ). Hãy thoát VSnap cũ ở khay hệ thống hoặc tắt phím tắt trùng ở ứng dụng khác rồi mở lại VSnap; trong lúc chờ vẫn bấm được nút chụp trong cửa sổ này và menu khay hệ thống"
    ));
    (0, primary.to_owned())
}

/// Đăng ký từng phím độc lập: một phím trùng không làm mất hai phím còn lại.
pub fn register_hotkeys() -> Result<Hotkeys, String> {
    let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
    let mut warnings = Vec::new();
    let (region_id, region_label) =
        register_one(&manager, Code::KeyA, "A", "chụp vùng", &mut warnings);
    let (window_id, window_label) =
        register_one(&manager, Code::KeyW, "W", "chụp cửa sổ", &mut warnings);
    let (fullscreen_id, fullscreen_label) =
        register_one(&manager, Code::KeyF, "F", "chụp toàn màn hình", &mut warnings);
    Ok(Hotkeys {
        _manager: manager,
        region_id,
        window_id,
        fullscreen_id,
        region_label,
        window_label,
        fullscreen_label,
        warnings,
    })
}
