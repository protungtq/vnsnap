use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;

pub struct Hotkeys {
    pub _manager: GlobalHotKeyManager,
    pub region_id: u32,
    pub window_id: u32,
    pub fullscreen_id: u32,
}

pub fn register_hotkeys() -> Result<Hotkeys, String> {
    let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
    let mods = Modifiers::CONTROL | Modifiers::SHIFT;
    let region = HotKey::new(Some(mods), Code::KeyA);
    let window = HotKey::new(Some(mods), Code::KeyW);
    let fullscreen = HotKey::new(Some(mods), Code::KeyF);
    manager.register(region).map_err(|e| format!("Ctrl+Shift+A: {e}"))?;
    manager.register(window).map_err(|e| format!("Ctrl+Shift+W: {e}"))?;
    manager.register(fullscreen).map_err(|e| format!("Ctrl+Shift+F: {e}"))?;
    Ok(Hotkeys {
        _manager: manager,
        region_id: region.id(),
        window_id: window.id(),
        fullscreen_id: fullscreen.id(),
    })
}
