use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_save_dir() -> String {
    directories::UserDirs::new()
        .and_then(|d| d.picture_dir().map(|p| p.join("VNSnap")))
        .unwrap_or_else(|| PathBuf::from("VNSnap"))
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
    directories::ProjectDirs::from("", "", "VNSnap")
        .map(|d| d.config_dir().join("config.json"))
}

/// Thư mục cấu hình của tên cũ VSnap (trước bản 0.2.4 đổi sang VNSnap).
/// Chỉ dùng để chuyển cấu hình cũ sang, không ghi thêm vào đây nữa.
fn legacy_config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "VSnap")
        .map(|d| d.config_dir().join("config.json"))
}

/// Nếu file ở thư mục VNSnap chưa có mà bản cũ VSnap có, sao chép sang
/// để giữ nguyên API key / phím tắt / lịch sử upload sau khi đổi tên.
pub fn migrate_legacy_file(file_name: &str) {
    let new_path = directories::ProjectDirs::from("", "", "VNSnap")
        .map(|d| d.config_dir().join(file_name));
    let legacy_path = directories::ProjectDirs::from("", "", "VSnap")
        .map(|d| d.config_dir().join(file_name));
    if let (Some(new_path), Some(legacy_path)) = (new_path, legacy_path) {
        if !new_path.exists() && legacy_path.exists() {
            if let Some(parent) = new_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(&legacy_path, &new_path);
        }
    }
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
        // Đổi tên VSnap -> VNSnap: chuyển config cũ sang thư mục mới
        // (giữ API key, phím tắt, thư mục lưu) rồi mới đọc.
        migrate_legacy_file("config.json");
        for path in [config_path(), legacy_config_path()].into_iter().flatten() {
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
