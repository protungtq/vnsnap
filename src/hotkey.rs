use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    /// Các phím đang đăng ký thật (để hủy đăng ký khi đổi phím tắt).
    registered: Vec<HotKey>,
    pub region_id: u32,
    pub window_id: u32,
    pub fullscreen_id: u32,
    /// Nhãn phím tắt thực tế đã đăng ký được (để hiện trong Cài đặt).
    pub region_label: String,
    pub window_label: String,
    pub fullscreen_label: String,
    /// Cảnh báo thân thiện khi phím đã chọn bị app khác giữ mất
    /// và phải dùng phím dự phòng.
    pub warnings: Vec<String>,
}

impl Hotkeys {
    pub fn ids(&self) -> (u32, u32, u32) {
        (self.region_id, self.window_id, self.fullscreen_id)
    }

    pub fn labels(&self) -> (String, String, String) {
        (
            self.region_label.clone(),
            self.window_label.clone(),
            self.fullscreen_label.clone(),
        )
    }

    /// Đổi phím tắt ngay trong lúc app đang chạy: hủy đăng ký bộ cũ
    /// rồi đăng ký bộ mới, không cần thoát/mở lại VNSnap.
    pub fn replace(&mut self, specs: &[String; 3]) {
        for key in self.registered.drain(..) {
            let _ = self.manager.unregister(key);
        }
        let mut warnings = Vec::new();
        let names = ["chụp vùng", "chụp cửa sổ", "chụp toàn màn hình"];
        let mut results = Vec::new();
        for (spec, name) in specs.iter().zip(names) {
            results.push(register_one(
                &self.manager,
                spec,
                name,
                &mut warnings,
                &mut self.registered,
            ));
        }
        self.region_id = results[0].0;
        self.region_label = results[0].1.clone();
        self.window_id = results[1].0;
        self.window_label = results[1].1.clone();
        self.fullscreen_id = results[2].0;
        self.fullscreen_label = results[2].1.clone();
        self.warnings = warnings;
    }
}

/// Phân tích chuỗi phím tắt dạng "Ctrl+Shift+A", "Alt+F9", "PrintScreen".
/// Trả về (phím bổ trợ, phím chính, nhãn chuẩn hóa để hiển thị/lưu config).
pub fn parse_hotkey(spec: &str) -> Result<(Modifiers, Code, String), String> {
    let parts: Vec<&str> = spec
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    let Some((key_part, mod_parts)) = parts.split_last() else {
        return Err("Phím tắt trống".into());
    };
    let mut mods = Modifiers::empty();
    for part in mod_parts {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "alt" => mods |= Modifiers::ALT,
            "shift" => mods |= Modifiers::SHIFT,
            "win" | "super" | "meta" | "cmd" | "command" => mods |= Modifiers::SUPER,
            other => {
                return Err(format!(
                    "Không hiểu phím bổ trợ \"{other}\" (chỉ dùng Ctrl, Alt, Shift, Win)"
                ))
            }
        }
    }
    let (code, key_label) = parse_key(key_part)?;
    let standalone_ok = key_label.starts_with('F') && key_label[1..].chars().all(|c| c.is_ascii_digit())
        || key_label == "PrintScreen";
    if mods.is_empty() && !standalone_ok {
        return Err(format!(
            "Phím tắt \"{spec}\" cần ít nhất một phím bổ trợ Ctrl/Alt/Shift/Win (trừ phím F1-F24 và PrintScreen)"
        ));
    }
    Ok((mods, code, label_for(mods, &key_label)))
}

fn parse_key(part: &str) -> Result<(Code, String), String> {
    let upper = part.to_ascii_uppercase();
    let letter = |c: char| match c {
        'A' => Code::KeyA,
        'B' => Code::KeyB,
        'C' => Code::KeyC,
        'D' => Code::KeyD,
        'E' => Code::KeyE,
        'F' => Code::KeyF,
        'G' => Code::KeyG,
        'H' => Code::KeyH,
        'I' => Code::KeyI,
        'J' => Code::KeyJ,
        'K' => Code::KeyK,
        'L' => Code::KeyL,
        'M' => Code::KeyM,
        'N' => Code::KeyN,
        'O' => Code::KeyO,
        'P' => Code::KeyP,
        'Q' => Code::KeyQ,
        'R' => Code::KeyR,
        'S' => Code::KeyS,
        'T' => Code::KeyT,
        'U' => Code::KeyU,
        'V' => Code::KeyV,
        'W' => Code::KeyW,
        'X' => Code::KeyX,
        'Y' => Code::KeyY,
        _ => Code::KeyZ,
    };
    if upper.len() == 1 {
        let c = upper.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            return Ok((letter(c), upper));
        }
        if c.is_ascii_digit() {
            let code = match c {
                '0' => Code::Digit0,
                '1' => Code::Digit1,
                '2' => Code::Digit2,
                '3' => Code::Digit3,
                '4' => Code::Digit4,
                '5' => Code::Digit5,
                '6' => Code::Digit6,
                '7' => Code::Digit7,
                '8' => Code::Digit8,
                _ => Code::Digit9,
            };
            return Ok((code, upper));
        }
    }
    if let Some(num) = upper.strip_prefix('F') {
        if let Ok(n) = num.parse::<u8>() {
            let code = match n {
                1 => Some(Code::F1),
                2 => Some(Code::F2),
                3 => Some(Code::F3),
                4 => Some(Code::F4),
                5 => Some(Code::F5),
                6 => Some(Code::F6),
                7 => Some(Code::F7),
                8 => Some(Code::F8),
                9 => Some(Code::F9),
                10 => Some(Code::F10),
                11 => Some(Code::F11),
                12 => Some(Code::F12),
                13 => Some(Code::F13),
                14 => Some(Code::F14),
                15 => Some(Code::F15),
                16 => Some(Code::F16),
                17 => Some(Code::F17),
                18 => Some(Code::F18),
                19 => Some(Code::F19),
                20 => Some(Code::F20),
                21 => Some(Code::F21),
                22 => Some(Code::F22),
                23 => Some(Code::F23),
                24 => Some(Code::F24),
                _ => None,
            };
            if let Some(code) = code {
                return Ok((code, format!("F{n}")));
            }
        }
    }
    let (code, label) = match upper.as_str() {
        "PRINTSCREEN" | "PRTSC" | "PRTSCR" | "SNAPSHOT" => (Code::PrintScreen, "PrintScreen"),
        "SPACE" => (Code::Space, "Space"),
        "TAB" => (Code::Tab, "Tab"),
        "ENTER" => (Code::Enter, "Enter"),
        "HOME" => (Code::Home, "Home"),
        "END" => (Code::End, "End"),
        "PAGEUP" | "PGUP" => (Code::PageUp, "PageUp"),
        "PAGEDOWN" | "PGDN" => (Code::PageDown, "PageDown"),
        "INSERT" | "INS" => (Code::Insert, "Insert"),
        "DELETE" | "DEL" => (Code::Delete, "Delete"),
        "LEFT" | "ARROWLEFT" => (Code::ArrowLeft, "Left"),
        "RIGHT" | "ARROWRIGHT" => (Code::ArrowRight, "Right"),
        "UP" | "ARROWUP" => (Code::ArrowUp, "Up"),
        "DOWN" | "ARROWDOWN" => (Code::ArrowDown, "Down"),
        _ => {
            return Err(format!(
                "Không hiểu phím \"{part}\" (dùng chữ A-Z, số 0-9, F1-F24, PrintScreen, Space, Home, End...)"
            ))
        }
    };
    Ok((code, label.to_owned()))
}

fn label_for(mods: Modifiers, key_label: &str) -> String {
    let mut parts = Vec::new();
    if mods.contains(Modifiers::CONTROL) {
        parts.push("Ctrl");
    }
    if mods.contains(Modifiers::ALT) {
        parts.push("Alt");
    }
    if mods.contains(Modifiers::SHIFT) {
        parts.push("Shift");
    }
    if mods.contains(Modifiers::SUPER) {
        parts.push("Win");
    }
    parts.push(key_label);
    parts.join("+")
}

fn register_one(
    manager: &GlobalHotKeyManager,
    spec: &str,
    action_name: &str,
    warnings: &mut Vec<String>,
    registered: &mut Vec<HotKey>,
) -> (u32, String) {
    let (mods, code, primary) = match parse_hotkey(spec) {
        Ok(parsed) => parsed,
        Err(e) => {
            warnings.push(format!("Phím tắt {action_name} không hợp lệ: {e}"));
            return (0, spec.to_owned());
        }
    };
    // Thử phím người dùng chọn trước; bị app khác giữ thì thử các tổ hợp
    // bổ trợ dự phòng với cùng phím chính để vẫn chụp được bằng phím tắt.
    let mut attempts = vec![mods];
    for fallback in [
        Modifiers::CONTROL | Modifiers::SHIFT,
        Modifiers::CONTROL | Modifiers::ALT,
        Modifiers::ALT | Modifiers::SHIFT,
    ] {
        if !attempts.contains(&fallback) {
            attempts.push(fallback);
        }
    }
    let key_label = primary.rsplit('+').next().unwrap_or(&primary).to_owned();
    for (i, attempt_mods) in attempts.iter().enumerate() {
        let hotkey = HotKey::new(Some(*attempt_mods), code);
        let label = label_for(*attempt_mods, &key_label);
        match manager.register(hotkey) {
            Ok(()) => {
                registered.push(hotkey);
                if i > 0 {
                    warnings.push(format!(
                        "{primary} đang bị ứng dụng khác giữ nên {action_name} tạm dùng {label}. Đổi phím tắt khác trong mục Phím tắt ở Cài đặt nếu muốn"
                    ));
                    crate::log_line(&format!(
                        "hotkey {primary} trung, dung du phong {label}"
                    ));
                }
                return (hotkey.id(), label);
            }
            Err(e) => {
                crate::log_line(&format!("hotkey {label} loi: {e}"));
            }
        }
    }
    warnings.push(format!(
        "Không đăng ký được phím tắt {action_name} ({primary} và các phím dự phòng đều bị ứng dụng khác giữ). Hãy đổi phím tắt khác trong mục Phím tắt ở Cài đặt; trong lúc chờ vẫn chụp được bằng menu khay hệ thống"
    ));
    (0, primary)
}

/// Đăng ký từng phím độc lập theo cấu hình: một phím trùng
/// không làm mất hai phím còn lại.
pub fn register_hotkeys(specs: &[String; 3]) -> Result<Hotkeys, String> {
    let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
    let mut hotkeys = Hotkeys {
        manager,
        registered: Vec::new(),
        region_id: 0,
        window_id: 0,
        fullscreen_id: 0,
        region_label: String::new(),
        window_label: String::new(),
        fullscreen_label: String::new(),
        warnings: Vec::new(),
    };
    hotkeys.replace(specs);
    Ok(hotkeys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_and_custom() {
        assert_eq!(parse_hotkey("Ctrl+Shift+A").unwrap().2, "Ctrl+Shift+A");
        assert_eq!(parse_hotkey(" alt + f9 ").unwrap().2, "Alt+F9");
        assert_eq!(parse_hotkey("PrintScreen").unwrap().2, "PrintScreen");
        assert_eq!(parse_hotkey("win+shift+s").unwrap().2, "Shift+Win+S");
        assert!(parse_hotkey("A").is_err());
        assert!(parse_hotkey("Ctrl+Foo").is_err());
        assert!(parse_hotkey("Hyper+A").is_err());
    }
}
