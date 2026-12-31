# VNSnap

Ứng dụng chụp ảnh màn hình Windows 10/11 siêu nhẹ viết bằng Rust, chạy ngầm ở System Tray.
Copyright TungTQ — https://so1.asia — Giấy phép MIT.

## Tính năng

- `Ctrl+Shift+A` chụp vùng kéo chọn: đóng băng màn hình, kính lúp, tọa độ X/Y, kích thước W×H.
- `Ctrl+Shift+W` chụp cửa sổ đang active.
- `Ctrl+Shift+F` chụp toàn màn hình chính.
- Editor tại chỗ: mũi tên, khung chữ nhật, elip, bút tự do, dạ quang, đánh số 1-2-3,
  chữ, làm mờ pixelate che thông tin nhạy cảm; 6 màu, chỉnh độ dày nét,
  `Ctrl+Z` undo, `Ctrl+Y` redo, `Esc` hủy.
- `Ctrl+C` copy ảnh đã gộp annotation vào clipboard.
- `Ctrl+S` lưu `VNSnap_YYYYMMDD_HHMMSS.png` (hoặc `.jpg`) vào thư mục cấu hình
  (mặc định `Pictures/VNSnap`).
- `Ctrl+U` hoặc nút Upload: tải ảnh đã gộp annotation lên ImgBB / Freeimage /
  Postimages (chọn host mặc định trong Cài đặt), xong link tự copy vào clipboard.
- Menu tray: chụp vùng/cửa sổ/toàn màn hình, Cài đặt, Thoát.
  Nhấp đúp icon tray mở Cài đặt. Chỉ một bản VNSnap chạy tại một thời điểm:
  mở thêm bản mới sẽ hiện cửa sổ của bản đang chạy ở tray.
- Phím tắt đổi được trong Cài đặt (mục Phím tắt: bấm "Bấm phím…" rồi nhấn
  tổ hợp phím, hoặc gõ dạng `Ctrl+Shift+A`), lưu là dùng ngay không cần
  mở lại app. Menu tray tự cập nhật nhãn phím tắt mới.
- Cài đặt: thư mục lưu, PNG/JPG + chất lượng JPG, host upload mặc định,
  API key ImgBB/Freeimage/Postimages (ô nhập ẩn ký tự, có nút hiện key),
  lịch sử upload (copy link / mở / xóa từng mục hoặc xóa hết).
- Cấu hình lưu ở `%APPDATA%/VNSnap/config.json`, lịch sử ở
  `%APPDATA%/VNSnap/history.json`. API key chỉ lưu trên máy của bạn,
  chỉ gửi tới host tương ứng khi upload. Nâng cấp từ bản VSnap cũ:
  lần mở đầu tiên VNSnap tự sao chép `config.json`/`history.json` từ
  `%APPDATA%/VSnap/` sang, giữ nguyên API key, phím tắt và thư mục lưu.

Linux/macOS: v0.3.

## Build

```powershell
cargo build --release
# File chạy: target\release\vnsnap.exe
```

Hoặc tải artifact `VNSnap-windows` từ GitHub Actions (workflow Build VNSnap Windows).
