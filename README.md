# VSnap

Ứng dụng chụp ảnh màn hình Windows 10/11 siêu nhẹ viết bằng Rust, chạy ngầm ở System Tray.
Copyright TungTQ — https://so1.asia — Giấy phép MIT.

## v0.1 — lõi chụp / sửa / copy / lưu

- `Ctrl+Shift+A` chụp vùng kéo chọn: đóng băng màn hình, kính lúp, tọa độ X/Y, kích thước W×H.
- `Ctrl+Shift+W` chụp cửa sổ đang active.
- `Ctrl+Shift+F` chụp toàn màn hình chính.
- Editor tại chỗ: mũi tên, khung chữ nhật, elip, bút tự do, dạ quang, đánh số 1-2-3,
  chữ, làm mờ pixelate che thông tin nhạy cảm; 6 màu, chỉnh độ dày nét,
  `Ctrl+Z` undo, `Ctrl+Y` redo, `Esc` hủy.
- `Ctrl+C` copy ảnh đã gộp annotation vào clipboard.
- `Ctrl+S` lưu `VSnap_YYYYMMDD_HHMMSS.png` (hoặc `.jpg`) vào thư mục cấu hình
  (mặc định `Pictures/VSnap`).
- Menu tray: chụp vùng/cửa sổ/toàn màn hình, Cài đặt (thư mục lưu, PNG/JPG, chất lượng JPG), Thoát.
- Cấu hình lưu ở `%APPDATA%/VSnap/config.json`.

Chưa có trong v0.1 (dự kiến v0.2): upload ImgBB/Freeimage/Postimages, lịch sử upload,
tùy chỉnh phím tắt. Linux/macOS: v0.3.

## Build

```powershell
cargo build --release
# File chạy: target\release\vsnap.exe
```

Hoặc tải artifact `VSnap-windows` từ GitHub Actions (workflow Build VSnap Windows).
