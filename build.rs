use base64::Engine;

fn main() {
    // Nhúng icon vào file .exe (Explorer, taskbar, Alt+Tab) khi build Windows.
    // Icon lưu dạng base64 text (assets/icon.ico.b64, đủ cỡ 16..256) vì
    // GitHub App chỉ đẩy được file UTF-8; giải mã ra OUT_DIR rồi nhúng.
    println!("cargo:rerun-if-changed=assets/icon.ico.b64");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let b64 = std::fs::read_to_string("assets/icon.ico.b64")
            .expect("doc assets/icon.ico.b64");
        let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
        let ico = base64::engine::general_purpose::STANDARD
            .decode(clean)
            .expect("giai ma icon.ico.b64");
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
        let ico_path = std::path::Path::new(&out_dir).join("icon.ico");
        std::fs::write(&ico_path, ico).expect("ghi icon.ico vao OUT_DIR");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(&ico_path.to_string_lossy());
        if let Err(e) = res.compile() {
            // Build thật trên Windows (GitHub Actions) mà lỗi thì dừng hẳn
            // để không ra bản thiếu icon; check chéo từ Linux chỉ cảnh báo.
            if std::env::var("HOST").map(|h| h.contains("windows")).unwrap_or(false) {
                panic!("Khong nhung duoc icon vao exe: {e}");
            }
            println!("cargo:warning=Khong nhung duoc icon vao exe: {e}");
        }
    }
}
