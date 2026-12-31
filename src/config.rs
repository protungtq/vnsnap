use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_save_dir() -> String {
    directories::UserDirs::new()
        .and_then(|d| d.picture_dir().map(|p| p.join("VSnap")))
        .unwrap_or_else(|| PathBuf::from("VSnap"))
        .to_string_lossy()
        .into_owned()
}

fn default_jpg_quality() -> u8 {
    90
}

fn default_upload_host() -> String {
    "imgbb".to_owned()
}

fn default_hotkey_region() -> String {
    "Ctrl+Shift+A".to_owned()
}

fn default_hotkey_window() -> String {
    "Ctrl+Shift+W".to_owned()
}

fn default_hotkey_fullscreen() -> String {
    "Ctrl+Shift+F".to_owned()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_save_dir")]
    pub save_dir: String,
    #[serde(default)]
    pub format_jpg: bool,
    #[serde(default = "default_jpg_quality")]
    pub jpg_quality: u8,
    /// Host upload mặc định: "imgbb" | "freeimage" | "postimages".
    #[serde(default = "default_upload_host")]
    pub upload_host: String,
    /// API key người dùng tự nhập trong Cài đặt, chỉ lưu trên máy này.
    #[serde(default)]
    pub imgbb_key: String,
    #[serde(default)]
    pub freeimage_key: String,
    #[serde(default)]
    pub postimages_key: String,
    /// Phím tắt chụp, dạng "Ctrl+Shift+A" (đổi trong Cài đặt).
    #[serde(default = "default_hotkey_region")]
    pub hotkey_region: String,
    #[serde(default = "default_hotkey_window")]
    pub hotkey_window: String,
    #[serde(default = "default_hotkey_fullscreen")]
    pub hotkey_fullscreen: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            save_dir: default_save_dir(),
            format_jpg: false,
            jpg_quality: default_jpg_quality(),
            upload_host: default_upload_host(),
            imgbb_key: String::new(),
            freeimage_key: String::new(),
            postimages_key: String::new(),
            hotkey_region: default_hotkey_region(),
            hotkey_window: default_hotkey_window(),
            hotkey_fullscreen: default_hotkey_fullscreen(),
        }
    }
}

fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "VSnap")
        .map(|d| d.config_dir().join("config.json"))
}

impl Config {
    pub fn hotkey_specs(&self) -> [String; 3] {
        [
            self.hotkey_region.clone(),
            self.hotkey_window.clone(),
            self.hotkey_fullscreen.clone(),
        ]
    }

    pub fn key_for(&self, host: crate::uploader::Host) -> &str {
        match host {
            crate::uploader::Host::Imgbb => &self.imgbb_key,
            crate::uploader::Host::Freeimage => &self.freeimage_key,
            crate::uploader::Host::Postimages => &self.postimages_key,
        }
    }

    pub fn load() -> Self {
        if let Some(path) = config_path() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str(&text) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path().ok_or("Không tìm được thư mục cấu hình")?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }
}
