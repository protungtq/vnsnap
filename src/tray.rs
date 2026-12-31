use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct Tray {
    pub _icon: TrayIcon,
    region_item: MenuItem,
    window_item: MenuItem,
    fullscreen_item: MenuItem,
    pub region_id: MenuId,
    pub window_id: MenuId,
    pub fullscreen_id: MenuId,
    pub settings_id: MenuId,
    pub quit_id: MenuId,
}

fn make_icon() -> Result<Icon, String> {
    // Icon 32x32 vẽ bằng code: nền xanh bo góc + vòng tròn trắng (ống kính)
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let (fx, fy) = (x as f32 - 15.5, y as f32 - 15.5);
            let dist = (fx * fx + fy * fy).sqrt();
            let corner = (fx.abs() > 11.0 && fy.abs() > 11.0)
                && ((fx.abs() - 11.0).powi(2) + (fy.abs() - 11.0).powi(2)).sqrt() > 4.5;
            if corner {
                continue;
            }
            let color: [u8; 4] = if dist < 5.0 {
                [37, 99, 235, 255]
            } else if dist < 9.0 {
                [255, 255, 255, 255]
            } else {
                [37, 99, 235, 255]
            };
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
    Icon::from_rgba(rgba, size, size).map_err(|e| e.to_string())
}

pub fn build_tray(labels: &(String, String, String)) -> Result<Tray, String> {
    let menu = Menu::new();
    let region = MenuItem::new(format!("Chụp vùng  ({})", labels.0), true, None);
    let window = MenuItem::new(format!("Chụp cửa sổ  ({})", labels.1), true, None);
    let fullscreen = MenuItem::new(format!("Chụp toàn màn hình  ({})", labels.2), true, None);
    let settings = MenuItem::new("Cài đặt", true, None);
    let quit = MenuItem::new("Thoát VNSnap", true, None);
    menu.append(&region).map_err(|e| e.to_string())?;
    menu.append(&window).map_err(|e| e.to_string())?;
    menu.append(&fullscreen).map_err(|e| e.to_string())?;
    menu.append(&PredefinedMenuItem::separator()).map_err(|e| e.to_string())?;
    menu.append(&settings).map_err(|e| e.to_string())?;
    menu.append(&quit).map_err(|e| e.to_string())?;

    let ids = (
        region.id().clone(),
        window.id().clone(),
        fullscreen.id().clone(),
        settings.id().clone(),
        quit.id().clone(),
    );
    let items = (region, window, fullscreen);
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("VNSnap — {} chụp vùng", labels.0))
        .with_icon(make_icon()?)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(Tray {
        _icon: icon,
        region_item: items.0,
        window_item: items.1,
        fullscreen_item: items.2,
        region_id: ids.0,
        window_id: ids.1,
        fullscreen_id: ids.2,
        settings_id: ids.3,
        quit_id: ids.4,
    })
}

impl Tray {
    /// Cập nhật nhãn phím tắt trên menu tray sau khi người dùng đổi phím.
    pub fn update_labels(&self, labels: &(String, String, String)) {
        self.region_item
            .set_text(format!("Chụp vùng  ({})", labels.0));
        self.window_item
            .set_text(format!("Chụp cửa sổ  ({})", labels.1));
        self.fullscreen_item
            .set_text(format!("Chụp toàn màn hình  ({})", labels.2));
        let _ = self
            ._icon
            .set_tooltip(Some(format!("VNSnap — {} chụp vùng", labels.0)));
    }
}
