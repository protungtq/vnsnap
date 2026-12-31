use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub save_dir: String,
    pub format_jpg: bool,
    pub jpg_quality: u8,
}

impl Default for Config {
    fn default() -> Self {
        let dir = directories::UserDirs::new()
            .and_then(|d| d.picture_dir().map(|p| p.join("VSnap")))
            .unwrap_or_else(|| PathBuf::from("VSnap"));
        Self {
            save_dir: dir.to_string_lossy().into_owned(),
            format_jpg: false,
            jpg_quality: 90,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "VSnap")
        .map(|d| d.config_dir().join("config.json"))
}

impl Config {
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
