use crate::capture;
use crate::clipboard;
use crate::config::Config;
use crate::editor::{self, Annotation, Tool, COLORS};
use crate::hotkey::{self, Hotkeys};
use crate::tray::{self, Tray};
use crate::uploader::{self, HistoryEntry, Host, UploadResult};
use egui::{Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, ViewportCommand};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use image::RgbaImage;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// HWND thật của cửa sổ chính, main.rs lấy từ raw-window-handle lúc khởi tạo.
/// Thread tray/hotkey dùng handle này để ẩn/hiện cửa sổ; tìm theo tiêu đề
/// ("VNSnap") không thấy vì tiêu đề thật là "VNSnap — Cài đặt" — đó là lý do
/// bản cũ ẩn xuống tray rồi bấm menu/phím tắt không hiện lại được.
static WINDOW_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn set_window_hwnd(hwnd: isize) {
    WINDOW_HWND.store(hwnd, Ordering::SeqCst);
    crate::log_line(&format!("window hwnd = {hwnd}"));
}
use std::time::{Duration, Instant};
use tray_icon::menu::MenuEvent;

#[derive(Clone, Copy, PartialEq, Debug)]
enum CaptureMode {
    Region,
    Window,
    Fullscreen,
}

enum State {
    Idle,
    Selecting {
        frozen: RgbaImage,
        texture: TextureHandle,
        drag_start: Option<Pos2>,
        selection: Option<Rect>,
    },
    Annotating(Box<Annotate>),
    Settings,
    Toast { message: String, until: Instant },
}

struct Annotate {
    base: RgbaImage,
    texture: TextureHandle,
    pixel_texture: TextureHandle,
    annotations: Vec<Annotation>,
    redo: Vec<Annotation>,
    tool: Tool,
    color_idx: usize,
    width: f32,
    counter_next: u32,
    /// Vùng ảnh trên màn hình overlay (chụp vùng) — None nghĩa là cửa sổ thường, ảnh fit cửa sổ.
    overlay_rect: Option<Rect>,
    frozen: Option<(RgbaImage, TextureHandle)>,
    draft: Option<Annotation>,
    text_input: Option<([f32; 2], String)>,
    move_drag: Option<(Pos2, Rect)>,
    status: String,
}

/// Lệnh từ thread tray/hotkey gửi về UI thread.
/// Quan trọng: khi cửa sổ ẩn xuống tray, eframe/winit trên Windows có thể
/// ngừng gọi update() hoàn toàn, nên tray/hotkey KHÔNG được poll trong
/// update(). Thread riêng nhận sự kiện, tự ẩn cửa sổ, chụp màn hình, rồi
/// hiện lại cửa sổ + gửi kết quả về đây; lúc đó update() chạy lại và xử lý.
enum Command {
    Captured(CaptureMode, Result<RgbaImage, String>),
    ShowSettings,
    Uploaded(Host, Result<UploadResult, String>),
}

pub struct VNSnapApp {
    config: Config,
    state: State,
    tray: Option<Tray>,
    hotkeys: Option<Hotkeys>,
    /// Id phím tắt đang dùng, chia sẻ với thread tray/hotkey để khi đổi
    /// phím tắt trong Cài đặt thread nhận đúng id mới ngay.
    hotkey_ids: Arc<Mutex<(u32, u32, u32)>>,
    /// Ô phím tắt đang chờ người dùng bấm tổ hợp phím (0/1/2).
    capturing_hotkey: Option<usize>,
    init_error: String,
    hotkey_labels: (String, String, String),
    hotkey_warnings: Vec<String>,
    quitting: bool,
    commands: Receiver<Command>,
    command_tx: Sender<Command>,
    ctx: egui::Context,
    history: Vec<HistoryEntry>,
    show_keys: bool,
    settings_status: String,
}

impl VNSnapApp {
    pub fn new(ctx: egui::Context) -> Self {
        let config = Config::load();
        let mut errors = Vec::new();
        let hotkeys = match hotkey::register_hotkeys(&config.hotkey_specs()) {
            Ok(h) => Some(h),
            Err(e) => {
                errors.push(format!("Không khởi tạo được phím tắt: {e}"));
                None
            }
        };
        let hotkey_labels = hotkeys
            .as_ref()
            .map(|h| {
                (
                    h.region_label.clone(),
                    h.window_label.clone(),
                    h.fullscreen_label.clone(),
                )
            })
            .unwrap_or_else(|| {
                (
                    config.hotkey_region.clone(),
                    config.hotkey_window.clone(),
                    config.hotkey_fullscreen.clone(),
                )
            });
        let hotkey_warnings = hotkeys
            .as_ref()
            .map(|h| h.warnings.clone())
            .unwrap_or_default();
        // Đăng ký phím tắt trước để menu tray hiện đúng phím thực tế
        // (kể cả khi phải dùng phím dự phòng do trùng).
        let tray = match tray::build_tray(&hotkey_labels) {
            Ok(t) => Some(t),
            Err(e) => {
                errors.push(format!("Khay hệ thống: {e}"));
                None
            }
        };
        if !errors.is_empty() {
            crate::log_line(&format!("init errors: {}", errors.join("; ")));
        }
        let (command_tx, commands) = channel::<Command>();
        let hotkey_ids = Arc::new(Mutex::new(
            hotkeys.as_ref().map(|h| h.ids()).unwrap_or((0, 0, 0)),
        ));
        spawn_event_thread(&tray, hotkey_ids.clone(), command_tx.clone(), ctx.clone());
        Self {
            config,
            // Mở app là hiện cửa sổ Cài đặt/hướng dẫn, không ẩn im lặng.
            state: State::Settings,
            tray,
            hotkeys,
            hotkey_ids,
            capturing_hotkey: None,
            init_error: errors.join("; "),
            hotkey_labels,
            hotkey_warnings,
            quitting: false,
            commands,
            command_tx,
            ctx,
            history: uploader::load_history(),
            show_keys: false,
            settings_status: String::new(),
        }
    }

    fn start_capture(&mut self, _ctx: &egui::Context, mode: CaptureMode) {
        crate::log_line(&format!("start_capture {mode:?}"));
        let tx = self.command_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || run_capture(mode, tx, ctx));
    }

    /// Lưu cài đặt + áp phím tắt mới ngay (không cần mở lại app).
    fn save_settings(&mut self, ctx: &egui::Context) {
        // Chuẩn hóa + kiểm tra trùng phím trước khi lưu.
        let specs = self.config.hotkey_specs();
        let mut labels = Vec::new();
        for (spec, name) in specs.iter().zip(["chụp vùng", "chụp cửa sổ", "chụp toàn màn hình"]) {
            match hotkey::parse_hotkey(spec) {
                Ok((_, _, label)) => labels.push(label),
                Err(e) => {
                    self.settings_status = format!("Phím tắt {name} chưa đúng: {e}");
                    return;
                }
            }
        }
        if labels[0] == labels[1] || labels[0] == labels[2] || labels[1] == labels[2] {
            self.settings_status =
                "Ba phím tắt đang trùng nhau, hãy đổi cho khác nhau rồi lưu lại".into();
            return;
        }
        self.config.hotkey_region = labels[0].clone();
        self.config.hotkey_window = labels[1].clone();
        self.config.hotkey_fullscreen = labels[2].clone();
        if let Err(e) = self.config.save() {
            self.settings_status = format!("Lưu cài đặt lỗi: {e}");
            return;
        }
        // Đăng ký lại phím tắt theo cấu hình mới.
        let specs = self.config.hotkey_specs();
        match &mut self.hotkeys {
            Some(hotkeys) => hotkeys.replace(&specs),
            None => match hotkey::register_hotkeys(&specs) {
                Ok(h) => self.hotkeys = Some(h),
                Err(e) => {
                    self.init_error = format!("Không khởi tạo được phím tắt: {e}");
                }
            },
        }
        if let Some(hotkeys) = &self.hotkeys {
            self.hotkey_labels = hotkeys.labels();
            self.hotkey_warnings = hotkeys.warnings.clone();
            if let Ok(mut ids) = self.hotkey_ids.lock() {
                *ids = hotkeys.ids();
            }
            if let Some(tray) = &self.tray {
                tray.update_labels(&self.hotkey_labels);
            }
            crate::log_line(&format!(
                "hotkeys updated: {} / {} / {}",
                self.hotkey_labels.0, self.hotkey_labels.1, self.hotkey_labels.2
            ));
        }
        self.settings_status = "Đã lưu cài đặt".into();
        self.hide(ctx);
    }

    fn do_capture(&mut self, ctx: &egui::Context, mode: CaptureMode, result: Result<RgbaImage, String>) {
        crate::log_line(&format!("do_capture {mode:?} ok={}", result.is_ok()));
        match mode {
            CaptureMode::Region => match result {
                Ok(frozen) => {
                    let texture = load_texture(ctx, "frozen", &frozen);
                    self.state = State::Selecting {
                        frozen,
                        texture,
                        drag_start: None,
                        selection: None,
                    };
                    show_overlay(ctx);
                }
                Err(e) => self.toast(ctx, format!("Chụp lỗi: {e}")),
            },
            CaptureMode::Fullscreen | CaptureMode::Window => match result {
                Ok(img) => self.open_editor_window(ctx, img),
                Err(e) => self.toast(ctx, format!("Chụp lỗi: {e}")),
            },
        }
    }

    fn open_editor_window(&mut self, ctx: &egui::Context, img: RgbaImage) {
        let texture = load_texture(ctx, "base", &img);
        let pixel_texture = load_texture(ctx, "pixel", &editor::pixelated_copy(&img));
        self.state = State::Annotating(Box::new(Annotate {
            base: img,
            texture,
            pixel_texture,
            annotations: Vec::new(),
            redo: Vec::new(),
            tool: Tool::Arrow,
            color_idx: 0,
            width: 3.0,
            counter_next: 1,
            overlay_rect: None,
            frozen: None,
            draft: None,
            text_input: None,
            move_drag: None,
            status: String::new(),
        }));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(1100.0, 760.0)));
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    set_window_visible(true);
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn toast(&mut self, ctx: &egui::Context, message: String) {
        self.state = State::Toast {
            message,
            until: Instant::now() + Duration::from_millis(4200),
        };
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(540.0, 92.0)));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(24.0, 24.0)));
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    set_window_visible(true);
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.state = State::Idle;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        // Ẩn bằng Win32 ShowWindow(SW_HIDE) thay vì ViewportCommand::Visible(false):
        // winit vẫn coi cửa sổ đang hiện nên vòng lặp sự kiện/update() vẫn chạy,
        // thread tray/hotkey hiện lại bằng chính HWND đã lưu là ăn ngay.
        // Ẩn qua egui khiến cửa sổ mất hẳn khỏi vòng lặp, bấm tray/phím tắt
        // không còn ai xử lý lệnh hiện lại.
        set_window_visible(false);
    }

    fn drain_commands(&mut self, ctx: &egui::Context) {
        while let Ok(cmd) = self.commands.try_recv() {
            match cmd {
                Command::Captured(mode, result) => self.do_capture(ctx, mode, result),
                Command::Uploaded(host, result) => match result {
                    Ok(uploaded) => {
                        uploader::push_history(&mut self.history, host, &uploaded);
                        let copied = clipboard::copy_text(&uploaded.url).is_ok();
                        crate::log_line(&format!("upload {} ok", host.label()));
                        self.toast(
                            ctx,
                            if copied {
                                format!("Đã upload lên {}, link đã copy:\n{}", host.label(), uploaded.url)
                            } else {
                                format!("Đã upload lên {}:\n{}", host.label(), uploaded.url)
                            },
                        );
                    }
                    Err(e) => {
                        crate::log_line(&format!("upload {} error: {e}", host.label()));
                        if let State::Annotating(ann) = &mut self.state {
                            ann.status = format!("Upload lỗi: {e}");
                        } else {
                            self.toast(ctx, format!("Upload lỗi: {e}"));
                        }
                    }
                },
                Command::ShowSettings => {
                    self.state = State::Settings;
                    set_window_visible(true);
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                    ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(680.0, 720.0)));
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    set_window_visible(true);
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
            }
        }
    }

}

fn load_texture(ctx: &egui::Context, name: &str, img: &RgbaImage) -> TextureHandle {
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

fn show_overlay(ctx: &egui::Context) {
    ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    set_window_visible(true);
    ctx.send_viewport_cmd(ViewportCommand::Focus);
}

impl eframe::App for VNSnapApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.12, 0.12, 0.14, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(80));
        // Đóng cửa sổ = ẩn xuống tray, chỉ Thoát ở menu tray mới tắt hẳn.
        if !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide(ctx);
            return;
        }
        self.drain_commands(ctx);

        if matches!(self.state, State::Idle) {
            return;
        }

        let mut action: Option<Action> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(ctx.style().visuals.panel_fill))
            .show(ctx, |ui| {
                action = match &mut self.state {
                    State::Selecting { frozen, texture, drag_start, selection } => {
                        ui_selecting(ui, frozen, texture, drag_start, selection)
                    }
                    State::Annotating(ann) => ui_annotating(ui, ann),
                    State::Settings => ui_settings(ui, &mut self.config, &mut self.history, &mut self.show_keys, &mut self.settings_status, &self.init_error, &self.hotkey_labels, &self.hotkey_warnings, &mut self.capturing_hotkey),
                    State::Toast { message, .. } => {
                        ui.centered_and_justified(|ui| {
                            ui.label(egui::RichText::new(message.clone()).size(15.0));
                        });
                        None
                    }
                    _ => None,
                };
            });

        if let State::Toast { until, .. } = &self.state {
            if Instant::now() >= *until {
                self.hide(ctx);
            }
        }

        if let Some(action) = action {
            self.handle_action(ctx, action);
        }
    }
}

enum Action {
    StartCapture(CaptureMode),
    SaveSettings,
    Cancel,
    ConfirmSelection(Rect),
    Copy,
    Save,
    Upload,
    CloseSettings,
}

impl VNSnapApp {
    fn handle_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::StartCapture(mode) => self.start_capture(ctx, mode),
            Action::SaveSettings => self.save_settings(ctx),
            Action::Cancel | Action::CloseSettings => self.hide(ctx),
            Action::ConfirmSelection(rect) => {
                let old = std::mem::replace(&mut self.state, State::Idle);
                if let State::Selecting { frozen, texture, .. } = old {
                    let screen = ctx.screen_rect();
                    let rx = frozen.width() as f32 / screen.width();
                    let ry = frozen.height() as f32 / screen.height();
                    let x = ((rect.min.x - screen.min.x) * rx).max(0.0) as u32;
                    let y = ((rect.min.y - screen.min.y) * ry).max(0.0) as u32;
                    let w = (rect.width() * rx) as u32;
                    let h = (rect.height() * ry) as u32;
                    let base = capture::crop(&frozen, x, y, w, h);
                    let base_texture = load_texture(ctx, "base", &base);
                    let pixel_texture = load_texture(ctx, "pixel", &editor::pixelated_copy(&base));
                    self.state = State::Annotating(Box::new(Annotate {
                        base,
                        texture: base_texture,
                        pixel_texture,
                        annotations: Vec::new(),
                        redo: Vec::new(),
                        tool: Tool::Arrow,
                        color_idx: 0,
                        width: 3.0,
                        counter_next: 1,
                        overlay_rect: Some(rect),
                        frozen: Some((frozen, texture)),
                        draft: None,
                        text_input: None,
                        move_drag: None,
                        status: String::new(),
                    }));
                }
            }
            Action::Copy => {
                if let State::Annotating(ann) = &self.state {
                    let rendered = editor::render(&ann.base, &ann.annotations);
                    match clipboard::copy_image(&rendered) {
                        Ok(()) => self.toast(ctx, "Đã copy ảnh vào clipboard".into()),
                        Err(e) => self.toast(ctx, format!("Copy lỗi: {e}")),
                    }
                }
            }
            Action::Upload => {
                let host = Host::from_str(&self.config.upload_host);
                let key = self.config.key_for(host).trim().to_owned();
                if let State::Annotating(ann) = &mut self.state {
                    if key.is_empty() {
                        ann.status = format!(
                            "Chưa gắn API key {} — mở Cài đặt (chuột phải icon VNSnap ở khay hệ thống) → mục Upload để nhập key",
                            host.label()
                        );
                    } else {
                        ann.status = format!("Đang upload lên {}...", host.label());
                        let rendered = editor::render(&ann.base, &ann.annotations);
                        let tx = self.command_tx.clone();
                        let ctx2 = self.ctx.clone();
                        std::thread::spawn(move || {
                            let result = encode_png(&rendered).and_then(|png| {
                                let name = format!(
                                    "VNSnap_{}",
                                    chrono::Local::now().format("%Y%m%d_%H%M%S")
                                );
                                uploader::upload(host, &key, &png, &name)
                            });
                            let _ = tx.send(Command::Uploaded(host, result));
                            ctx2.request_repaint();
                        });
                    }
                }
            }
            Action::Save => {
                if let State::Annotating(ann) = &self.state {
                    let rendered = editor::render(&ann.base, &ann.annotations);
                    match save_image(&self.config, &rendered) {
                        Ok(path) => self.toast(ctx, format!("Đã lưu {}", path.display())),
                        Err(e) => self.toast(ctx, format!("Lưu lỗi: {e}")),
                    }
                }
            }
        }
    }
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder as _;
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

fn save_image(config: &Config, img: &RgbaImage) -> Result<std::path::PathBuf, String> {
    let dir = std::path::PathBuf::from(&config.save_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    if config.format_jpg {
        let path = dir.join(format!("VNSnap_{stamp}.jpg"));
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, config.jpg_quality);
        rgb.write_with_encoder(encoder).map_err(|e| e.to_string())?;
        Ok(path)
    } else {
        let path = dir.join(format!("VNSnap_{stamp}.png"));
        img.save(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

/// Tổ hợp phím người dùng vừa bấm trong Cài đặt -> chuỗi "Ctrl+Shift+A".
fn combo_from_egui(key: egui::Key, modifiers: egui::Modifiers) -> Option<String> {
    let name = match key {
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::F10 => "F10",
        egui::Key::F11 => "F11",
        egui::Key::F12 => "F12",
        egui::Key::Space => "Space",
        egui::Key::Tab => "Tab",
        egui::Key::Enter => "Enter",
        egui::Key::Home => "Home",
        egui::Key::End => "End",
        egui::Key::PageUp => "PageUp",
        egui::Key::PageDown => "PageDown",
        egui::Key::Insert => "Insert",
        egui::Key::Delete => "Delete",
        egui::Key::ArrowLeft => "Left",
        egui::Key::ArrowRight => "Right",
        egui::Key::ArrowUp => "Up",
        egui::Key::ArrowDown => "Down",
        _ => return None,
    };
    let mut parts = Vec::new();
    if modifiers.ctrl {
        parts.push("Ctrl");
    }
    if modifiers.alt {
        parts.push("Alt");
    }
    if modifiers.shift {
        parts.push("Shift");
    }
    let standalone_ok = name.starts_with('F')
        && name.len() > 1
        && name[1..].chars().all(|c| c.is_ascii_digit());
    if parts.is_empty() && !standalone_ok {
        return None;
    }
    parts.push(name);
    Some(parts.join("+"))
}

fn ui_settings(
    ui: &mut egui::Ui,
    config: &mut Config,
    history: &mut Vec<HistoryEntry>,
    show_keys: &mut bool,
    settings_status: &mut String,
    init_error: &str,
    hotkey_labels: &(String, String, String),
    hotkey_warnings: &[String],
    capturing_hotkey: &mut Option<usize>,
) -> Option<Action> {
    // Đang chờ bấm tổ hợp phím cho ô phím tắt: bắt phím ngay tại đây.
    if let Some(idx) = *capturing_hotkey {
        let pressed: Vec<(egui::Key, egui::Modifiers)> = ui.ctx().input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, modifiers) in pressed {
            if key == egui::Key::Escape {
                *capturing_hotkey = None;
                break;
            }
            if let Some(combo) = combo_from_egui(key, modifiers) {
                match idx {
                    0 => config.hotkey_region = combo,
                    1 => config.hotkey_window = combo,
                    _ => config.hotkey_fullscreen = combo,
                }
                *capturing_hotkey = None;
                break;
            }
        }
    }
    let mut action = None;
    // Tông navy/cyan khớp thanh công cụ chụp vùng.
    let bg = Color32::from_rgb(15, 23, 42);
    let card = Color32::from_rgb(30, 41, 59);
    let card_stroke = Color32::from_rgb(51, 65, 85);
    let text = Color32::from_rgb(241, 245, 249);
    let muted = Color32::from_rgb(148, 163, 184);
    let cyan = Color32::from_rgb(34, 211, 238);

    let visuals = &mut ui.style_mut().visuals;
    visuals.override_text_color = Some(text);
    visuals.widgets.noninteractive.bg_fill = card;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(51, 65, 85);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, text);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(71, 85, 105);
    visuals.widgets.active.bg_fill = Color32::from_rgb(8, 145, 178);
    visuals.selection.bg_fill = Color32::from_rgb(8, 145, 178);
    visuals.extreme_bg_color = Color32::from_rgb(2, 6, 23);
    ui.style_mut().spacing.item_spacing = Vec2::new(10.0, 10.0);
    ui.style_mut().spacing.button_padding = Vec2::new(14.0, 9.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
    egui::Frame::none().fill(bg).inner_margin(24.0).show(ui, |ui| {
        // Đầu trang: logo + tên + phiên bản
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 11.0, cyan);
            painter.circle_filled(rect.center(), 9.0, bg);
            painter.circle_filled(rect.center(), 4.0, cyan);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("VNSnap")
                        .size(26.0)
                        .strong()
                        .color(text),
                );
                ui.label(
                    egui::RichText::new(concat!(
                        "Chụp ảnh màn hình  •  phiên bản ",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(13.0)
                    .color(muted),
                );
            });
        });
        ui.add_space(18.0);

        // Thẻ chụp nhanh
        egui::Frame::none()
            .fill(card)
            .stroke(Stroke::new(1.0_f32, card_stroke))
            .rounding(14.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Chụp nhanh")
                        .size(16.0)
                        .strong()
                        .color(text),
                );
                ui.add_space(4.0);
                ui.columns(3, |cols| {
                    let items = [
                        ("Chụp vùng", &hotkey_labels.0, CaptureMode::Region),
                        ("Chụp cửa sổ", &hotkey_labels.1, CaptureMode::Window),
                        (
                            "Toàn màn hình",
                            &hotkey_labels.2,
                            CaptureMode::Fullscreen,
                        ),
                    ];
                    for (col, (name, key, mode)) in cols.iter_mut().zip(items) {
                        col.vertical_centered(|ui| {
                            let btn = egui::Button::new(
                                egui::RichText::new(name).size(15.0).strong().color(text),
                            )
                            .fill(Color32::from_rgb(8, 145, 178))
                            .rounding(10.0)
                            .min_size(Vec2::new(ui.available_width(), 42.0));
                            if ui.add(btn).clicked() {
                                action = Some(Action::StartCapture(mode));
                            }
                            ui.add_space(2.0);
                            ui.label(egui::RichText::new(key).size(12.5).color(muted));
                        });
                    }
                });
            });

        if !init_error.is_empty() || !hotkey_warnings.is_empty() {
            ui.add_space(12.0);
            egui::Frame::none()
                .fill(Color32::from_rgb(69, 26, 3))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(217, 119, 6)))
                .rounding(12.0)
                .inner_margin(14.0)
                .show(ui, |ui| {
                    if !init_error.is_empty() {
                        ui.label(
                            egui::RichText::new(init_error)
                                .size(13.5)
                                .color(Color32::from_rgb(254, 215, 170)),
                        );
                    }
                    for warning in hotkey_warnings {
                        ui.label(
                            egui::RichText::new(warning)
                                .size(13.5)
                                .color(Color32::from_rgb(254, 215, 170)),
                        );
                    }
                });
        }

        ui.add_space(12.0);
        // Thẻ phím tắt
        egui::Frame::none()
            .fill(card)
            .stroke(Stroke::new(1.0_f32, card_stroke))
            .rounding(14.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Phím tắt")
                        .size(16.0)
                        .strong()
                        .color(text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Bấm \u{201c}Bấm phím\u{2026}\u{201d} rồi nhấn tổ hợp phím muốn dùng, hoặc gõ trực tiếp dạng Ctrl+Shift+A. Bấm Lưu cài đặt là phím mới dùng được ngay, không cần mở lại VNSnap.",
                    )
                    .size(13.0)
                    .color(muted),
                );
                ui.add_space(8.0);
                let rows: [(&str, &mut String); 3] = [
                    ("Chụp vùng", &mut config.hotkey_region),
                    ("Chụp cửa sổ", &mut config.hotkey_window),
                    ("Chụp toàn màn hình", &mut config.hotkey_fullscreen),
                ];
                for (idx, (name, value)) in rows.into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            Vec2::new(150.0, 36.0),
                            egui::Label::new(
                                egui::RichText::new(name).size(14.0).color(text),
                            ),
                        );
                        let avail = ui.available_width();
                        ui.add(
                            egui::TextEdit::singleline(value)
                                .desired_width((avail - 150.0).max(110.0))
                                .margin(Vec2::new(10.0, 8.0)),
                        );
                        let capturing = *capturing_hotkey == Some(idx);
                        let btn = egui::Button::new(
                            egui::RichText::new(if capturing {
                                "Đang chờ phím…"
                            } else {
                                "Bấm phím…"
                            })
                            .size(13.5)
                            .color(Color32::WHITE),
                        )
                        .fill(if capturing {
                            Color32::from_rgb(217, 119, 6)
                        } else {
                            Color32::from_rgb(51, 65, 85)
                        })
                        .rounding(8.0)
                        .min_size(Vec2::new(138.0, 36.0));
                        if ui.add(btn).clicked() {
                            *capturing_hotkey = if capturing { None } else { Some(idx) };
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.label(
                    egui::RichText::new(format!(
                        "Đang dùng: {} chụp vùng · {} chụp cửa sổ · {} toàn màn hình",
                        hotkey_labels.0, hotkey_labels.1, hotkey_labels.2
                    ))
                    .size(12.5)
                    .color(muted),
                );
            });

        ui.add_space(12.0);
        // Thẻ lưu ảnh
        egui::Frame::none()
            .fill(card)
            .stroke(Stroke::new(1.0_f32, card_stroke))
            .rounding(14.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Lưu ảnh")
                        .size(16.0)
                        .strong()
                        .color(text),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Thư mục lưu ảnh")
                        .size(13.5)
                        .color(muted),
                );
                ui.horizontal(|ui| {
                    let avail = ui.available_width();
                    ui.add(
                        egui::TextEdit::singleline(&mut config.save_dir)
                            .desired_width((avail - 150.0).max(120.0))
                            .margin(Vec2::new(10.0, 8.0)),
                    );
                    let pick = egui::Button::new(
                        egui::RichText::new("Chọn thư mục…").size(14.0).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(8, 145, 178))
                    .rounding(8.0)
                    .min_size(Vec2::new(138.0, 36.0));
                    if ui.add(pick).clicked() {
                        let mut dialog = rfd::FileDialog::new()
                            .set_title("Chọn thư mục lưu ảnh VNSnap");
                        if std::path::Path::new(&config.save_dir).is_dir() {
                            dialog = dialog.set_directory(&config.save_dir);
                        }
                        if let Some(dir) = dialog.pick_folder() {
                            config.save_dir = dir.to_string_lossy().into_owned();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Định dạng:").color(muted));
                    ui.radio_value(&mut config.format_jpg, false, "PNG");
                    ui.radio_value(&mut config.format_jpg, true, "JPG");
                    if config.format_jpg {
                        ui.add(
                            egui::Slider::new(&mut config.jpg_quality, 40..=100)
                                .text("Chất lượng JPG"),
                        );
                    }
                });
            });


        ui.add_space(12.0);
        // Thẻ upload + API key
        egui::Frame::none()
            .fill(card)
            .stroke(Stroke::new(1.0_f32, card_stroke))
            .rounding(14.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Upload ảnh (Ctrl+U)")
                        .size(16.0)
                        .strong()
                        .color(text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Gắn API key của host bạn dùng, chụp xong bấm Ctrl+U hoặc nút Upload là ảnh được tải lên, link tự copy vào clipboard. Key chỉ lưu trong config.json trên máy này.",
                    )
                    .size(13.0)
                    .color(muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Host mặc định:").color(muted));
                    for host in Host::ALL {
                        let selected = Host::from_str(&config.upload_host) == host;
                        if ui.radio(selected, host.label()).clicked() {
                            config.upload_host = host.as_str().to_owned();
                        }
                    }
                });
                ui.add_space(6.0);
                let fields: [(&str, &mut String, &str); 3] = [
                    ("API key ImgBB", &mut config.imgbb_key, "Lấy tại imgbb.com → About → API"),
                    ("API key Freeimage", &mut config.freeimage_key, "Lấy tại freeimage.host → API"),
                    ("API key Postimages", &mut config.postimages_key, "Lấy trong trang hồ sơ postimages.org"),
                ];
                for (label, value, hint) in fields {
                    ui.label(egui::RichText::new(label).size(13.5).color(muted));
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .password(!*show_keys)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY)
                            .margin(Vec2::new(10.0, 8.0)),
                    );
                    ui.add_space(4.0);
                }
                ui.checkbox(show_keys, "Hiện API key");
            });

        ui.add_space(12.0);
        // Thẻ lịch sử upload
        egui::Frame::none()
            .fill(card)
            .stroke(Stroke::new(1.0_f32, card_stroke))
            .rounding(14.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Lịch sử upload")
                            .size(16.0)
                            .strong()
                            .color(text),
                    );
                    if !history.is_empty() && ui.small_button("Xóa hết").clicked() {
                        history.clear();
                        uploader::save_history(history);
                        *settings_status = "Đã xóa lịch sử upload".into();
                    }
                });
                ui.add_space(6.0);
                if history.is_empty() {
                    ui.label(
                        egui::RichText::new("Chưa upload ảnh nào. Chụp ảnh rồi bấm Ctrl+U để tải lên host đã chọn.")
                            .size(13.0)
                            .color(muted),
                    );
                } else {
                    let mut delete_idx: Option<usize> = None;
                    for (i, entry) in history.iter().take(20).enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{} · {}", entry.time, entry.host))
                                    .size(12.5)
                                    .color(muted),
                            );
                            if ui.small_button("Copy link").clicked() {
                                match clipboard::copy_text(&entry.url) {
                                    Ok(()) => *settings_status = format!("Đã copy link: {}", entry.url),
                                    Err(e) => *settings_status = format!("Copy lỗi: {e}"),
                                }
                            }
                            if ui.small_button("Mở").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&entry.url));
                            }
                            if ui.small_button("Xóa").clicked() {
                                delete_idx = Some(i);
                            }
                        });
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&entry.url).size(12.5).color(cyan),
                            )
                            .truncate(),
                        );
                        ui.add_space(4.0);
                    }
                    if let Some(i) = delete_idx {
                        history.remove(i);
                        uploader::save_history(history);
                    }
                }
                if !settings_status.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(settings_status.as_str())
                            .size(13.0)
                            .color(Color32::from_rgb(74, 222, 128)),
                    );
                }
            });

        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(
                "VNSnap chạy ngầm ở khay hệ thống (góc phải thanh taskbar). Đóng cửa sổ này ứng dụng vẫn chạy; muốn tắt hẳn, bấm chuột phải biểu tượng VNSnap ở khay hệ thống rồi chọn Thoát VNSnap.",
            )
            .size(13.0)
            .color(muted),
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let save = egui::Button::new(
                egui::RichText::new("Lưu cài đặt")
                    .size(15.0)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(Color32::from_rgb(8, 145, 178))
            .rounding(10.0)
            .min_size(Vec2::new(150.0, 42.0));
            if ui.add(save).clicked() {
                action = Some(Action::SaveSettings);
            }
            let close = egui::Button::new(
                egui::RichText::new("Đóng").size(15.0).color(text),
            )
            .fill(Color32::from_rgb(51, 65, 85))
            .rounding(10.0)
            .min_size(Vec2::new(110.0, 42.0));
            if ui.add(close).clicked() {
                action = Some(Action::CloseSettings);
            }
        });
    });
        });
    action
}

const NAVY: Color32 = Color32::from_rgb(15, 23, 42);
const CYAN: Color32 = Color32::from_rgb(34, 211, 238);

/// Thanh pill đen trên cùng như ảnh mẫu: logo + hướng dẫn phím.
fn draw_top_bar(painter: &egui::Painter, screen: Rect) {
    let text = "VNSnap   |   Kéo để chọn vùng  •  Esc để hủy  •  Enter để chụp  •  Ctrl+C để copy";
    let font = egui::FontId::proportional(14.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let w = galley.size().x + 44.0;
    let rect = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.min.y + 30.0),
        Vec2::new(w, 36.0),
    );
    painter.rect_filled(rect, 9.0, Color32::from_rgba_unmultiplied(10, 14, 24, 235));
    painter.rect_stroke(rect, 9.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255,255,255,40)));
    // logo: ô vuông cyan bo góc + chấm trắng
    let logo = Rect::from_center_size(Pos2::new(rect.min.x + 22.0, rect.center().y), Vec2::splat(18.0));
    painter.rect_filled(logo, 5.0, CYAN);
    painter.circle_filled(logo.center(), 4.0, NAVY);
    painter.galley(Pos2::new(rect.min.x + 38.0, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
}

/// Khung chọn: nét đứt cyan, tay nắm 8 điểm, nhãn kích thước pill đen phía trên-trái.
fn draw_selection_frame(painter: &egui::Painter, rect: Rect, label: &str) {
    let dash = 7.0;
    let gap = 5.0;
    let stroke = Stroke::new(1.6_f32, CYAN);
    let mut x = rect.min.x;
    while x < rect.max.x {
        let x2 = (x + dash).min(rect.max.x);
        painter.line_segment([Pos2::new(x, rect.min.y), Pos2::new(x2, rect.min.y)], stroke);
        painter.line_segment([Pos2::new(x, rect.max.y), Pos2::new(x2, rect.max.y)], stroke);
        x += dash + gap;
    }
    let mut y = rect.min.y;
    while y < rect.max.y {
        let y2 = (y + dash).min(rect.max.y);
        painter.line_segment([Pos2::new(rect.min.x, y), Pos2::new(rect.min.x, y2)], stroke);
        painter.line_segment([Pos2::new(rect.max.x, y), Pos2::new(rect.max.x, y2)], stroke);
        y += dash + gap;
    }
    let handles = [
        rect.min, Pos2::new(rect.center().x, rect.min.y), Pos2::new(rect.max.x, rect.min.y),
        Pos2::new(rect.min.x, rect.center().y), Pos2::new(rect.max.x, rect.center().y),
        Pos2::new(rect.min.x, rect.max.y), Pos2::new(rect.center().x, rect.max.y), rect.max,
    ];
    for h in handles {
        let r = Rect::from_center_size(h, Vec2::splat(9.0));
        painter.rect_filled(r, 2.0, CYAN);
        painter.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::WHITE));
    }
    if !label.is_empty() {
        let font = egui::FontId::proportional(13.0);
        let galley = painter.layout_no_wrap(label.to_owned(), font, Color32::WHITE);
        let pill = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.min.y - galley.size().y - 16.0),
            Vec2::new(galley.size().x + 18.0, galley.size().y + 10.0),
        );
        painter.rect_filled(pill, 6.0, Color32::from_rgba_unmultiplied(10, 14, 24, 235));
        painter.galley(pill.min + Vec2::new(9.0, 5.0), galley, Color32::WHITE);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph { Tool(Tool), Undo, Redo, Copy, Save, Upload, Cancel }

/// Nút icon vẽ bằng hình học (không phụ thuộc emoji/font), nền sáng khi chọn/hover.
fn icon_button(ui: &mut egui::Ui, glyph: Glyph, selected: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 8.0, Color32::from_rgba_unmultiplied(34, 211, 238, 55));
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, CYAN));
    } else if resp.hovered() {
        painter.rect_filled(rect, 8.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    }
    let c = rect.center();
    let col = if selected { CYAN } else { Color32::from_gray(226) };
    let st = Stroke::new(1.8_f32, col);
    let p = |dx: f32, dy: f32| Pos2::new(c.x + dx, c.y + dy);
    match glyph {
        Glyph::Tool(Tool::Move) => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-6.0,-9.0), p(8.0,3.0), p(1.0,4.0), p(5.0,10.0), p(1.5,11.5), p(-2.0,5.0), p(-6.0,9.0)],
                Color32::TRANSPARENT, st));
        }
        Glyph::Tool(Tool::Arrow) => {
            painter.line_segment([p(-8.0,8.0), p(7.0,-7.0)], st);
            painter.line_segment([p(7.0,-7.0), p(0.0,-7.0)], st);
            painter.line_segment([p(7.0,-7.0), p(7.0,0.0)], st);
        }
        Glyph::Tool(Tool::Rect) => { painter.rect_stroke(Rect::from_center_size(c, Vec2::new(18.0,14.0)), 1.0, st); }
        Glyph::Tool(Tool::Ellipse) => { painter.add(egui::Shape::ellipse_stroke(c, Vec2::new(10.0,8.0), st)); }
        Glyph::Tool(Tool::Pen) => {
            painter.add(egui::Shape::line(vec![p(-9.0,6.0), p(-4.0,-4.0), p(1.0,4.0), p(6.0,-6.0), p(9.0,2.0)], st));
        }
        Glyph::Tool(Tool::Highlighter) => {
            painter.line_segment([p(-3.0,9.0), p(6.0,-6.0)], Stroke::new(5.0_f32, Color32::from_rgba_unmultiplied(250,204,21,200)));
            painter.line_segment([p(6.0,-6.0), p(9.0,-9.0)], st);
        }
        Glyph::Tool(Tool::Counter) => {
            painter.circle_stroke(c, 10.0, st);
            painter.text(c, egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(13.0), col);
        }
        Glyph::Tool(Tool::Text) => {
            painter.text(c, egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(20.0), col);
        }
        Glyph::Tool(Tool::Blur) => {
            for i in -1..=1 { for j in -1..=1 {
                let r = Rect::from_center_size(p(i as f32*7.0, j as f32*7.0), Vec2::splat(5.0));
                painter.rect_filled(r, 1.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if (i+j)%2==0 {230} else {110}));
            }}
        }
        Glyph::Undo | Glyph::Redo => {
            let dir = if glyph == Glyph::Undo { -1.0 } else { 1.0 };
            let pts: Vec<Pos2> = (0..=12).map(|i| {
                let t = i as f32 / 12.0 * std::f32::consts::PI * 1.2;
                p(dir * 9.0 * t.cos(), -9.0 * t.sin() + 3.0)
            }).collect();
            painter.add(egui::Shape::line(pts, st));
            let tip = p(dir * 9.0, -6.0);
            painter.line_segment([tip, tip + Vec2::new(-dir*6.0, 1.0)], st);
            painter.line_segment([tip, tip + Vec2::new(-dir*1.0, 6.0)], st);
        }
        Glyph::Copy => {
            painter.rect_stroke(Rect::from_min_size(p(-3.0,-9.0), Vec2::splat(14.0)), 2.0, st);
            painter.rect_filled(Rect::from_min_size(p(-9.0,-3.0), Vec2::splat(14.0)), 2.0, NAVY);
            painter.rect_stroke(Rect::from_min_size(p(-9.0,-3.0), Vec2::splat(14.0)), 2.0, st);
        }
        Glyph::Save => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(19.0)), 2.0, st);
            painter.rect_stroke(Rect::from_min_size(p(-5.0,-9.5), Vec2::new(10.0,7.0)), 1.0, st);
            painter.rect_stroke(Rect::from_min_size(p(-6.0,1.0), Vec2::new(12.0,8.5)), 1.0, st);
        }
        Glyph::Upload => {
            painter.circle_stroke(p(-5.0,4.0), 6.0, st);
            painter.circle_stroke(p(4.0,2.0), 7.5, st);
            painter.line_segment([p(-11.0,10.0), p(11.0,10.0)], st);
            painter.line_segment([p(0.0,6.0), p(0.0,-8.0)], st);
            painter.line_segment([p(0.0,-8.0), p(-4.5,-3.5)], st);
            painter.line_segment([p(0.0,-8.0), p(4.5,-3.5)], st);
        }
        Glyph::Cancel => {
            painter.line_segment([p(-7.0,-7.0), p(7.0,7.0)], st);
            painter.line_segment([p(7.0,-7.0), p(-7.0,7.0)], st);
        }
    }
    resp.on_hover_text(tip.to_owned())
}

fn ui_selecting(
    ui: &mut egui::Ui,
    frozen: &RgbaImage,
    texture: &TextureHandle,
    drag_start: &mut Option<Pos2>,
    selection: &mut Option<Rect>,
) -> Option<Action> {
    let screen = ui.ctx().screen_rect();
    let response = ui.allocate_rect(screen, Sense::drag());
    let painter = ui.painter_at(screen);
    painter.image(texture.id(), screen, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    painter.rect_filled(screen, 0.0, Color32::from_black_alpha(80));

    if response.drag_started() {
        if let Some(pos) = response.interact_pointer_pos() {
            *drag_start = Some(pos);
            *selection = Some(Rect::from_min_max(pos, pos));
        }
    }
    if response.dragged() {
        if let (Some(start), Some(pos)) = (*drag_start, response.interact_pointer_pos()) {
            *selection = Some(Rect::from_two_pos(start, pos));
        }
    }

    let mut action = None;
    if let Some(rect) = *selection {
        // Hiện vùng chọn sáng rõ
        let uv = Rect::from_min_max(
            Pos2::new((rect.min.x - screen.min.x) / screen.width(), (rect.min.y - screen.min.y) / screen.height()),
            Pos2::new((rect.max.x - screen.min.x) / screen.width(), (rect.max.y - screen.min.y) / screen.height()),
        );
        painter.image(texture.id(), rect, uv, Color32::WHITE);
        let rx = frozen.width() as f32 / screen.width();
        let label = format!("Selection: {} \u{00d7} {} px", (rect.width() * rx) as u32, (rect.height() * rx) as u32);
        draw_selection_frame(&painter, rect, &label);
        if response.drag_stopped() && rect.width() > 8.0 && rect.height() > 8.0 {
            action = Some(Action::ConfirmSelection(rect));
        }
    }

    // Kính lúp + tọa độ
    if let Some(pos) = ui.ctx().pointer_latest_pos() {
        let rx = frozen.width() as f32 / screen.width();
        let px = ((pos.x - screen.min.x) * rx) as i32;
        let py = ((pos.y - screen.min.y) * rx) as i32;
        let zoom = 140.0;
        let half = 28.0 / screen.width();
        let uv = Rect::from_min_max(
            Pos2::new((pos.x - screen.min.x) / screen.width() - half, (pos.y - screen.min.y) / screen.height() - half * screen.width() / screen.height()),
            Pos2::new((pos.x - screen.min.x) / screen.width() + half, (pos.y - screen.min.y) / screen.height() + half * screen.width() / screen.height()),
        );
        let mut box_rect = Rect::from_min_size(pos + Vec2::new(24.0, 24.0), Vec2::splat(zoom));
        if box_rect.max.x > screen.max.x {
            box_rect = box_rect.translate(Vec2::new(-zoom - 48.0, 0.0));
        }
        if box_rect.max.y > screen.max.y {
            box_rect = box_rect.translate(Vec2::new(0.0, -zoom - 48.0));
        }
        painter.rect_filled(box_rect, 6.0, Color32::BLACK);
        painter.image(texture.id(), box_rect, uv, Color32::WHITE);
        painter.rect_stroke(box_rect, 6.0, Stroke::new(1.5_f32, Color32::WHITE));
        let c = box_rect.center();
        painter.line_segment([Pos2::new(c.x - 8.0, c.y), Pos2::new(c.x + 8.0, c.y)], Stroke::new(1.0_f32, Color32::RED));
        painter.line_segment([Pos2::new(c.x, c.y - 8.0), Pos2::new(c.x, c.y + 8.0)], Stroke::new(1.0_f32, Color32::RED));
        painter.text(
            box_rect.min + Vec2::new(6.0, 4.0),
            egui::Align2::LEFT_TOP,
            format!("X {px}  Y {py}"),
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
    }

    draw_top_bar(&painter, screen);
    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        action = Some(Action::Cancel);
    }
    action
}

fn to_img(pos: Pos2, rect: Rect, base: &RgbaImage) -> [f32; 2] {
    [
        (pos.x - rect.min.x) / rect.width() * base.width() as f32,
        (pos.y - rect.min.y) / rect.height() * base.height() as f32,
    ]
}

fn to_screen(p: [f32; 2], rect: Rect, base: &RgbaImage) -> Pos2 {
    Pos2::new(
        rect.min.x + p[0] / base.width() as f32 * rect.width(),
        rect.min.y + p[1] / base.height() as f32 * rect.height(),
    )
}

fn ui_annotating(ui: &mut egui::Ui, ann: &mut Annotate) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let screen = ctx.screen_rect();
    let mut action = None;

    // Phím tắt
    let (esc, undo, redo, copy, save) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Escape),
            i.modifiers.ctrl && i.key_pressed(egui::Key::Z),
            i.modifiers.ctrl && i.key_pressed(egui::Key::Y),
            i.modifiers.ctrl && i.key_pressed(egui::Key::C),
            i.modifiers.ctrl && i.key_pressed(egui::Key::S),
        )
    });
    if ann.text_input.is_none() {
        if esc {
            return Some(Action::Cancel);
        }
        if undo {
            if let Some(a) = ann.annotations.pop() {
                if let Annotation::Counter { number, .. } = a {
                    ann.counter_next = number;
                }
                ann.redo.push(a);
            }
        }
        if redo {
            if let Some(a) = ann.redo.pop() {
                if let Annotation::Counter { number, .. } = a {
                    ann.counter_next = number + 1;
                }
                ann.annotations.push(a);
            }
        }
        if copy || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            return Some(Action::Copy);
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::U)) {
            return Some(Action::Upload);
        }
        if save {
            return Some(Action::Save);
        }
    }

    // Vùng hiển thị ảnh
    let toolbar_h = 92.0;
    let image_rect = if let Some(rect) = ann.overlay_rect {
        rect
    } else {
        let avail = Rect::from_min_max(screen.min, Pos2::new(screen.max.x, screen.max.y - toolbar_h));
        let scale = (avail.width() / ann.base.width() as f32)
            .min(avail.height() / ann.base.height() as f32)
            .min(1.0);
        let size = Vec2::new(ann.base.width() as f32 * scale, ann.base.height() as f32 * scale);
        Rect::from_center_size(avail.center(), size)
    };

    let painter = ui.painter_at(screen);
    if let Some((_, frozen_tex)) = &ann.frozen {
        painter.image(frozen_tex.id(), screen, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(80));
    } else {
        painter.rect_filled(screen, 0.0, Color32::from_gray(32));
    }
    painter.image(ann.texture.id(), image_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    if ann.overlay_rect.is_some() {
        let label = format!("Selection: {} \u{00d7} {} px", ann.base.width(), ann.base.height());
        draw_selection_frame(&painter, image_rect, &label);
        draw_top_bar(&painter, screen);
    } else {
        painter.rect_stroke(image_rect, 0.0, Stroke::new(1.5_f32, CYAN));
    }

    for a in ann.annotations.iter().chain(ann.draft.iter()) {
        draw_annotation(&painter, a, image_rect, &ann.base, &ann.pixel_texture);
    }

    // Tương tác vẽ trên ảnh. PHẢI là click_and_drag: Sense::drag() không
    // sinh sự kiện clicked() nên công cụ Đánh số và Chữ bấm không ăn.
    let response = ui.allocate_rect(image_rect, Sense::click_and_drag());
    let color = COLORS[ann.color_idx].1;
    if ann.text_input.is_none() {
        match ann.tool {
            Tool::Counter => {
                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let p = to_img(pos, image_rect, &ann.base);
                        ann.annotations.push(Annotation::Counter { pos: p, number: ann.counter_next, color });
                        ann.counter_next += 1;
                        ann.redo.clear();
                    }
                }
            }
            Tool::Text => {
                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        ann.text_input = Some((to_img(pos, image_rect, &ann.base), String::new()));
                    }
                }
            }
            Tool::Move => {
                if ann.overlay_rect.is_some() {
                    if response.drag_started() {
                        if let Some(pos) = response.interact_pointer_pos() {
                            ann.move_drag = Some((pos, image_rect));
                        }
                    }
                    if response.dragged() {
                        if let (Some((start, orig)), Some(pos)) = (ann.move_drag, response.interact_pointer_pos()) {
                            // Di chuyển khung: ghi chú v0.1 — ảnh gốc giữ nguyên, chỉ dời vị trí hiển thị
                            ann.overlay_rect = Some(orig.translate(pos - start));
                        }
                    }
                    if response.drag_stopped() {
                        ann.move_drag = None;
                    }
                }
            }
            _ => {
                if response.drag_started() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let p = to_img(pos, image_rect, &ann.base);
                        ann.draft = Some(match ann.tool {
                            Tool::Arrow => Annotation::Arrow { from: p, to: p, color, width: ann.width },
                            Tool::Rect => Annotation::Rect { a: p, b: p, color, width: ann.width },
                            Tool::Ellipse => Annotation::Ellipse { a: p, b: p, color, width: ann.width },
                            Tool::Blur => Annotation::Blur { a: p, b: p },
                            Tool::Highlighter => Annotation::Stroke {
                                points: vec![p],
                                color,
                                width: ann.width * 4.0,
                                highlight: true,
                            },
                            _ => Annotation::Stroke { points: vec![p], color, width: ann.width, highlight: false },
                        });
                    }
                }
                if response.dragged() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let p = to_img(pos, image_rect, &ann.base);
                        match &mut ann.draft {
                            Some(Annotation::Arrow { to, .. }) => *to = p,
                            Some(Annotation::Rect { b, .. }) => *b = p,
                            Some(Annotation::Ellipse { b, .. }) => *b = p,
                            Some(Annotation::Blur { b, .. }) => *b = p,
                            Some(Annotation::Stroke { points, .. }) => points.push(p),
                            _ => {}
                        }
                    }
                }
                if response.drag_stopped() {
                    if let Some(draft) = ann.draft.take() {
                        ann.annotations.push(draft);
                        ann.redo.clear();
                    }
                }
            }
        }
    }

    // Ô nhập text nổi
    if let Some((pos, text)) = &mut ann.text_input {
        let screen_pos = to_screen(*pos, image_rect, &ann.base);
        let mut done = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::new("text-input"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_pos)
            .show(&ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 245))
                    .rounding(8.0)
                    .stroke(Stroke::new(1.5_f32, CYAN))
                    .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                    .show(ui, |ui| {
                        let edit = ui.add(
                            egui::TextEdit::singleline(text)
                                .hint_text("Gõ chữ rồi bấm Enter (Esc để hủy)")
                                .desired_width(280.0)
                                .font(egui::FontId::proportional(17.0)),
                        );
                        edit.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            done = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            cancel = true;
                        }
                    });
            });
        if done || cancel {
            let (pos, text) = ann.text_input.take().unwrap();
            if done && !text.trim().is_empty() {
                ann.annotations.push(Annotation::Text {
                    pos,
                    text,
                    color: COLORS[ann.color_idx].1,
                    size: 22.0,
                });
                ann.redo.clear();
            }
        }
    }

    // Thanh công cụ navy bo góc ở dưới như ảnh mẫu
    let toolbar_w = 880.0_f32.min(screen.width() - 16.0);
    let center_x = if ann.overlay_rect.is_some() { image_rect.center().x } else { screen.center().x };
    let mut tx = (center_x - toolbar_w / 2.0).clamp(screen.min.x + 8.0, (screen.max.x - toolbar_w - 8.0).max(screen.min.x + 8.0));
    let mut ty = image_rect.max.y + 14.0;
    if ty + toolbar_h > screen.max.y {
        ty = (screen.max.y - toolbar_h - 10.0).max(screen.min.y + 56.0);
    }
    if ann.overlay_rect.is_none() {
        tx = screen.center().x - toolbar_w / 2.0;
        ty = screen.max.y - toolbar_h + 2.0;
    }
    egui::Area::new(egui::Id::new("toolbar"))
        .fixed_pos(Pos2::new(tx, ty))
        .show(&ctx, |ui| {
            ui.set_width(toolbar_w);
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 245))
                .rounding(14.0)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255,255,255,45)))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Logo
                        ui.vertical(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                            let p = ui.painter_at(r);
                            p.rect_filled(r, 8.0, CYAN);
                            p.circle_filled(r.center(), 7.0, NAVY);
                            p.circle_filled(r.center(), 3.0, CYAN);
                            ui.label(egui::RichText::new("VNSnap").size(12.0).color(Color32::WHITE).strong());
                        });
                        ui.separator();
                        // Annotation tools
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Annotation Tools").size(11.0).color(Color32::from_gray(160)));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let tools = [
                                    (Tool::Move, "Chọn / dời khung"),
                                    (Tool::Arrow, "Mũi tên"),
                                    (Tool::Rect, "Khung chữ nhật"),
                                    (Tool::Ellipse, "Elip"),
                                    (Tool::Pen, "Bút tự do"),
                                    (Tool::Highlighter, "Dạ quang"),
                                    (Tool::Counter, "Đánh số 1-2-3"),
                                    (Tool::Text, "Chữ"),
                                    (Tool::Blur, "Mờ / pixelate che thông tin"),
                                ];
                                for (tool, tip) in tools {
                                    if icon_button(ui, Glyph::Tool(tool), ann.tool == tool, tip).clicked() {
                                        ann.tool = tool;
                                    }
                                }
                            });
                        });
                        ui.separator();
                        // Properties
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Properties").size(11.0).color(Color32::from_gray(160)));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for i in [0usize, 1, 2, 3, 5, 4] {
                                    let (name, c) = COLORS[i];
                                    let fill = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255);
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    ui.painter().rect_filled(rect, 5.0, fill);
                                    if ann.color_idx == i {
                                        ui.painter().rect_stroke(rect.expand(2.0), 6.0, Stroke::new(2.0_f32, CYAN));
                                    }
                                    if resp.on_hover_text(name).clicked() {
                                        ann.color_idx = i;
                                    }
                                }
                            });
                            ui.spacing_mut().slider_width = 145.0;
                            ui.add(egui::Slider::new(&mut ann.width, 1.0..=10.0).show_value(false));
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if icon_button(ui, Glyph::Undo, false, "Undo (Ctrl+Z)").clicked() {
                                    if let Some(a) = ann.annotations.pop() { ann.redo.push(a); }
                                }
                                if icon_button(ui, Glyph::Redo, false, "Redo (Ctrl+Y)").clicked() {
                                    if let Some(a) = ann.redo.pop() { ann.annotations.push(a); }
                                }
                            });
                        });
                        ui.separator();
                        // Copy / Save / Upload
                        for (glyph, shortcut, label, tip) in [
                            (Glyph::Copy, "Ctrl+C", "Copy", "Copy ảnh đã gộp annotation"),
                            (Glyph::Save, "Ctrl+S", "Save", "Lưu PNG/JPG"),
                            (Glyph::Upload, "Ctrl+U", "Upload", "ImgBB / Freeimage / Postimages"),
                        ] {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(shortcut).size(10.0).color(Color32::from_gray(160)));
                                if icon_button(ui, glyph, false, tip).clicked() {
                                    match glyph {
                                        Glyph::Copy => action = Some(Action::Copy),
                                        Glyph::Save => action = Some(Action::Save),
                                        _ => action = Some(Action::Upload),
                                    }
                                }
                                ui.label(egui::RichText::new(label).size(12.0).color(Color32::WHITE));
                            });
                        }
                        ui.vertical(|ui| {
                            ui.add_space(14.0);
                            if icon_button(ui, Glyph::Cancel, false, "Hủy (Esc)").clicked() {
                                action = Some(Action::Cancel);
                            }
                        });
                    });
                    if !ann.status.is_empty() {
                        ui.label(egui::RichText::new(&ann.status).size(12.0).color(Color32::from_rgb(250, 204, 21)));
                    }
                });
        });

    action
}

fn draw_annotation(
    painter: &egui::Painter,
    ann: &Annotation,
    rect: Rect,
    base: &RgbaImage,
    pixel_texture: &TextureHandle,
) {
    let scale = rect.width() / base.width() as f32;
    let col = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    match ann {
        Annotation::Arrow { from, to, color, width } => {
            let a = to_screen(*from, rect, base);
            let b = to_screen(*to, rect, base);
            painter.line_segment([a, b], Stroke::new(width * scale, col(*color)));
            let angle = (b.y - a.y).atan2(b.x - a.x);
            let head = (width * 5.0 * scale).max(14.0);
            let left = Pos2::new(b.x - head * (angle - 0.45).cos(), b.y - head * (angle - 0.45).sin());
            let right = Pos2::new(b.x - head * (angle + 0.45).cos(), b.y - head * (angle + 0.45).sin());
            painter.add(egui::Shape::convex_polygon(vec![b, left, right], col(*color), Stroke::NONE));
        }
        Annotation::Rect { a, b, color, width } => {
            let r = Rect::from_two_pos(to_screen(*a, rect, base), to_screen(*b, rect, base));
            painter.rect_stroke(r, 0.0, Stroke::new(width * scale, col(*color)));
        }
        Annotation::Ellipse { a, b, color, width } => {
            let r = Rect::from_two_pos(to_screen(*a, rect, base), to_screen(*b, rect, base));
            painter.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, Stroke::new(width * scale, col(*color))));
        }
        Annotation::Stroke { points, color, width, highlight } => {
            let mut c = col(*color);
            if *highlight {
                c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 90);
            }
            let pts: Vec<Pos2> = points.iter().map(|p| to_screen(*p, rect, base)).collect();
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(width * scale, c)));
            } else if let Some(p) = pts.first() {
                painter.circle_filled(*p, width * scale / 2.0, c);
            }
        }
        Annotation::Counter { pos, number, color } => {
            let p = to_screen(*pos, rect, base);
            painter.circle_filled(p, 14.0 * scale.max(0.6), col(*color));
            painter.text(
                p,
                egui::Align2::CENTER_CENTER,
                number.to_string(),
                egui::FontId::proportional(16.0),
                Color32::WHITE,
            );
        }
        Annotation::Text { pos, text, color, size } => {
            let p = to_screen(*pos, rect, base);
            painter.text(p, egui::Align2::LEFT_TOP, text, egui::FontId::proportional(size * scale.max(0.6)), col(*color));
        }
        Annotation::Blur { a, b } => {
            let r = Rect::from_two_pos(to_screen(*a, rect, base), to_screen(*b, rect, base));
            let uv = Rect::from_min_max(
                Pos2::new(a[0].min(b[0]) / base.width() as f32, a[1].min(b[1]) / base.height() as f32),
                Pos2::new(a[0].max(b[0]) / base.width() as f32, a[1].max(b[1]) / base.height() as f32),
            );
            painter.image(pixel_texture.id(), r, uv, Color32::WHITE);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_gray(160)));
        }
    }
}

/// Ẩn/hiện cửa sổ VNSnap bằng Win32 trực tiếp trên HWND thật đã lưu —
/// dùng được cả khi cửa sổ đang ẩn xuống tray. Không tìm theo tiêu đề:
/// tiêu đề thật là "VNSnap — Cài đặt", tìm "VNSnap" không bao giờ thấy
/// (lỗi khiến bản cũ bấm menu tray/phím tắt không hiện lại được).
#[cfg(windows)]
fn set_window_visible(visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsWindow, SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
    };
    unsafe {
        let mut hwnd = WINDOW_HWND.load(Ordering::SeqCst) as windows_sys::Win32::Foundation::HWND;
        if hwnd.is_null() || IsWindow(hwnd) == 0 {
            // Dự phòng: tìm theo tiêu đề đầy đủ.
            for title in ["VNSnap — Cài đặt", "VNSnap", "VSnap — Cài đặt", "VSnap"] {
                let wide: Vec<u16> = format!("{title}\0").encode_utf16().collect();
                hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
                if !hwnd.is_null() {
                    WINDOW_HWND.store(hwnd as isize, Ordering::SeqCst);
                    break;
                }
            }
        }
        if hwnd.is_null() {
            crate::log_line("set_window_visible: khong tim thay cua so VNSnap");
            return;
        }
        if visible {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
fn set_window_visible(_visible: bool) {}

/// Ẩn cửa sổ, chờ ẩn hẳn, chụp, gửi kết quả về UI, hiện lại cửa sổ.
fn run_capture(mode: CaptureMode, tx: Sender<Command>, ctx: egui::Context) {
    set_window_visible(false);
    std::thread::sleep(Duration::from_millis(400));
    let result = match mode {
        CaptureMode::Region | CaptureMode::Fullscreen => capture::capture_primary_monitor(),
        CaptureMode::Window => capture::capture_focused_window(),
    };
    crate::log_line(&format!("run_capture {mode:?} ok={}", result.is_ok()));
    let _ = tx.send(Command::Captured(mode, result));
    set_window_visible(true);
    ctx.request_repaint();
}

fn spawn_event_thread(
    tray: &Option<Tray>,
    hotkey_ids: Arc<Mutex<(u32, u32, u32)>>,
    tx: Sender<Command>,
    ctx: egui::Context,
) {
    let tray_ids = tray.as_ref().map(|t| {
        (
            t.region_id.clone(),
            t.window_id.clone(),
            t.fullscreen_id.clone(),
            t.settings_id.clone(),
            t.quit_id.clone(),
        )
    });
    std::thread::spawn(move || loop {
        let mut acted = false;
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            acted = true;
            if event.state != HotKeyState::Pressed {
                continue;
            }
            // Đọc id hiện hành mỗi lần bấm để phím tắt đổi trong Cài đặt
            // có hiệu lực ngay, không cần mở lại app.
            let (region, window, fullscreen) =
                hotkey_ids.lock().map(|ids| *ids).unwrap_or((0, 0, 0));
            let mode = if region != 0 && event.id == region {
                Some(CaptureMode::Region)
            } else if window != 0 && event.id == window {
                Some(CaptureMode::Window)
            } else if fullscreen != 0 && event.id == fullscreen {
                Some(CaptureMode::Fullscreen)
            } else {
                None
            };
            if let Some(mode) = mode {
                crate::log_line(&format!("hotkey {mode:?}"));
                run_capture(mode, tx.clone(), ctx.clone());
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            acted = true;
            if let Some((region, window, fullscreen, settings, quit)) = &tray_ids {
                if &event.id == region {
                    crate::log_line("tray region");
                    run_capture(CaptureMode::Region, tx.clone(), ctx.clone());
                } else if &event.id == window {
                    crate::log_line("tray window");
                    run_capture(CaptureMode::Window, tx.clone(), ctx.clone());
                } else if &event.id == fullscreen {
                    crate::log_line("tray fullscreen");
                    run_capture(CaptureMode::Fullscreen, tx.clone(), ctx.clone());
                } else if &event.id == settings {
                    crate::log_line("tray settings");
                    let _ = tx.send(Command::ShowSettings);
                    set_window_visible(true);
                    ctx.request_repaint();
                } else if &event.id == quit {
                    crate::log_line("tray quit");
                    std::process::exit(0);
                }
            }
        }
        // Nhấp đúp icon tray mở Cài đặt.
        while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
            acted = true;
            if matches!(event, tray_icon::TrayIconEvent::DoubleClick { .. }) {
                crate::log_line("tray double click settings");
                let _ = tx.send(Command::ShowSettings);
                set_window_visible(true);
                ctx.request_repaint();
            }
        }
        if !acted {
            std::thread::sleep(Duration::from_millis(30));
        }
    });
}
