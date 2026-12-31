//! Upload ảnh lên ImgBB / Freeimage.host / Postimages bằng API key
//! người dùng tự nhập trong Cài đặt. Key chỉ lưu trong config.json
//! trên máy người dùng, không gửi đi đâu ngoài host tương ứng.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Host {
    Imgbb,
    Freeimage,
    Postimages,
}

impl Host {
    pub fn label(self) -> &'static str {
        match self {
            Host::Imgbb => "ImgBB",
            Host::Freeimage => "Freeimage",
            Host::Postimages => "Postimages",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Host::Imgbb => "imgbb",
            Host::Freeimage => "freeimage",
            Host::Postimages => "postimages",
        }
    }

    pub fn from_str(s: &str) -> Host {
        match s {
            "freeimage" => Host::Freeimage,
            "postimages" => Host::Postimages,
            _ => Host::Imgbb,
        }
    }

    pub const ALL: [Host; 3] = [Host::Imgbb, Host::Freeimage, Host::Postimages];
}

#[derive(Clone, Debug)]
pub struct UploadResult {
    pub url: String,
    pub delete_url: Option<String>,
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn form_body(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", pct_encode(k), pct_encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// POST form urlencoded, trả (status, body). Lỗi mạng đã gỡ API key khỏi
/// thông điệp để không lộ key vào log/thông báo.
fn post_form(url: &str, fields: &[(&str, &str)], key: &str) -> Result<(u16, String), String> {
    // ureq bật feature native-tls KHÔNG tự gắn TLS backend: phải tự tạo
    // TlsConnector (Windows dùng Schannel) và truyền vào AgentBuilder,
    // thiếu bước này mọi request HTTPS lỗi "Unknown Scheme: cannot make
    // HTTPS request because no TLS backend is configured".
    let connector = native_tls::TlsConnector::new()
        .map_err(|e| format!("Không khởi tạo được TLS để upload: {e}"))?;
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(60))
        .tls_connector(std::sync::Arc::new(connector))
        .build();
    match agent
        .post(url)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("User-Agent", concat!("VNSnap/", env!("CARGO_PKG_VERSION")))
        .send_string(&form_body(fields))
    {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.into_string().map_err(|e| e.to_string())?;
            Ok((status, body))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Ok((code, body))
        }
        Err(ureq::Error::Transport(t)) => {
            let msg = t.to_string().replace(key, "***");
            Err(format!("Không kết nối được máy chủ upload: {msg}"))
        }
    }
}

fn json_error(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    for path in [
        &["error", "message"][..],
        &["error"][..],
        &["message"][..],
        &["status_txt"][..],
    ] {
        let mut cur = &v;
        let mut ok = true;
        for p in path {
            match cur.get(p) {
                Some(next) => cur = next,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            if let Some(s) = cur.as_str() {
                if !s.is_empty() {
                    return Some(s.to_owned());
                }
            }
        }
    }
    None
}

fn short(body: &str) -> String {
    let t: String = body.chars().take(200).collect();
    t.replace('\n', " ")
}

/// Upload PNG bytes. `name` là tên file không đuôi (VD VNSnap_20261231_133700).
pub fn upload(host: Host, key: &str, png: &[u8], name: &str) -> Result<UploadResult, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err(format!(
            "Chưa nhập API key {} — vào Cài đặt → Upload để gắn key",
            host.label()
        ));
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
    match host {
        Host::Imgbb => {
            let url = format!("https://api.imgbb.com/1/upload?key={}", pct_encode(key));
            let (status, body) = post_form(&url, &[("image", &b64), ("name", name)], key)?;
            let v: serde_json::Value = serde_json::from_str(&body)
                .map_err(|_| format!("ImgBB trả về không phải JSON (HTTP {status}): {}", short(&body)))?;
            let data = &v["data"];
            let url = data["url"].as_str().ok_or_else(|| {
                format!(
                    "ImgBB lỗi (HTTP {status}): {}",
                    json_error(&body).unwrap_or_else(|| short(&body))
                )
            })?;
            Ok(UploadResult {
                url: url.to_owned(),
                delete_url: data["delete_url"].as_str().map(str::to_owned),
            })
        }
        Host::Freeimage => {
            let (status, body) = post_form(
                "https://freeimage.host/api/1/upload",
                &[("key", key), ("source", &b64), ("format", "json")],
                key,
            )?;
            let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| {
                format!(
                    "Freeimage trả về không phải JSON (HTTP {status}): {}",
                    short(&body)
                )
            })?;
            let img = &v["image"];
            let url = img["url"]
                .as_str()
                .or_else(|| img["image"]["url"].as_str())
                .or_else(|| img["display_url"].as_str())
                .ok_or_else(|| {
                    format!(
                        "Freeimage lỗi (HTTP {status}): {}",
                        json_error(&body).unwrap_or_else(|| short(&body))
                    )
                })?;
            Ok(UploadResult {
                url: url.to_owned(),
                delete_url: img["delete_url"].as_str().map(str::to_owned),
            })
        }
        Host::Postimages => {
            // API chính thức của Postimages (api.postimage.org/1/upload),
            // o/m là token ứng dụng mà API yêu cầu kèm theo.
            let (status, body) = post_form(
                "https://api.postimage.org/1/upload",
                &[
                    ("key", key),
                    ("image", &b64),
                    ("name", name),
                    ("type", "png"),
                    ("version", "1.0.1"),
                    ("o", "2b819584285c102318568238c7d4a4c7"),
                    ("m", "fb733cccce28e7db3ff9f17d7ccff3d1"),
                ],
                key,
            )?;
            let extract = |tag: &str| -> Option<String> {
                let (_, rest) = body.split_once(&format!("<{tag}>"))?;
                let (val, _) = rest.split_once(&format!("</{tag}>"))?;
                let val = val.trim();
                (!val.is_empty()).then(|| val.to_owned())
            };
            let url = extract("hotlink").ok_or_else(|| {
                format!(
                    "Postimages lỗi (HTTP {status}): {}",
                    extract("error").unwrap_or_else(|| short(&body))
                )
            })?;
            Ok(UploadResult {
                url,
                delete_url: extract("delete_url").or_else(|| extract("delete")),
            })
        }
    }
}

// ---- Lịch sử upload (history.json cạnh config.json) ----

#[derive(Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub time: String,
    pub host: String,
    pub url: String,
    #[serde(default)]
    pub delete_url: Option<String>,
}

fn history_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "VNSnap")
        .map(|d| d.config_dir().join("history.json"))
}

pub fn load_history() -> Vec<HistoryEntry> {
    // Đổi tên VSnap -> VNSnap: chuyển lịch sử upload cũ sang thư mục mới.
    crate::config::migrate_legacy_file("history.json");
    if let Some(path) = history_path() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(list) = serde_json::from_str(&text) {
                return list;
            }
        }
    }
    Vec::new()
}

pub fn save_history(list: &[HistoryEntry]) {
    if let Some(path) = history_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(list) {
            let _ = std::fs::write(&path, text);
        }
    }
}

/// Thêm 1 mục lên đầu, giữ tối đa 100 mục, lưu ngay.
pub fn push_history(list: &mut Vec<HistoryEntry>, host: Host, result: &UploadResult) {
    list.insert(
        0,
        HistoryEntry {
            time: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
            host: host.label().to_owned(),
            url: result.url.clone(),
            delete_url: result.delete_url.clone(),
        },
    );
    list.truncate(100);
    save_history(list);
}
