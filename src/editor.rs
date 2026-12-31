use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Move,
    Arrow,
    Rect,
    Ellipse,
    Pen,
    Highlighter,
    Counter,
    Text,
    Blur,
}

#[derive(Clone)]
pub enum Annotation {
    Arrow { from: [f32; 2], to: [f32; 2], color: [u8; 4], width: f32 },
    Rect { a: [f32; 2], b: [f32; 2], color: [u8; 4], width: f32 },
    Ellipse { a: [f32; 2], b: [f32; 2], color: [u8; 4], width: f32 },
    Stroke { points: Vec<[f32; 2]>, color: [u8; 4], width: f32, highlight: bool },
    Counter { pos: [f32; 2], number: u32, color: [u8; 4] },
    Text { pos: [f32; 2], text: String, color: [u8; 4], size: f32 },
    Blur { a: [f32; 2], b: [f32; 2] },
}

pub const COLORS: [(&str, [u8; 4]); 6] = [
    ("Đỏ", [239, 68, 68, 255]),
    ("Xanh dương", [59, 130, 246, 255]),
    ("Vàng", [234, 179, 8, 255]),
    ("Xanh lá", [34, 197, 94, 255]),
    ("Đen", [17, 24, 39, 255]),
    ("Trắng", [255, 255, 255, 255]),
];

fn blend(dst: &mut Rgba<u8>, src: [u8; 4]) {
    let a = src[3] as f32 / 255.0;
    for i in 0..3 {
        dst[i] = (src[i] as f32 * a + dst[i] as f32 * (1.0 - a)).round() as u8;
    }
    dst[3] = 255;
}

fn stamp(img: &mut RgbaImage, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    let r = radius.max(0.5);
    let x0 = (cx - r).floor() as i32;
    let x1 = (cx + r).ceil() as i32;
    let y0 = (cy - r).floor() as i32;
    let y1 = (cy + r).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
                continue;
            }
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy <= r * r {
                blend(img.get_pixel_mut(x as u32, y as u32), color);
            }
        }
    }
}

fn line(img: &mut RgbaImage, a: [f32; 2], b: [f32; 2], width: f32, color: [u8; 4]) {
    let dist = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let steps = (dist.ceil() as i32).max(1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        stamp(img, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, width / 2.0, color);
    }
}

fn filled_triangle(img: &mut RgbaImage, p: [[f32; 2]; 3], color: [u8; 4]) {
    let min_x = p.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor() as i32;
    let max_x = p.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as i32;
    let min_y = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor() as i32;
    let max_y = p.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as i32;
    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
    if area.abs() < f32::EPSILON {
        return;
    }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            let w0 = ((p[1][0] - fx) * (p[2][1] - fy) - (p[1][1] - fy) * (p[2][0] - fx)) / area;
            let w1 = ((p[2][0] - fx) * (p[0][1] - fy) - (p[2][1] - fy) * (p[0][0] - fx)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                blend(img.get_pixel_mut(x as u32, y as u32), color);
            }
        }
    }
}

pub fn pixelate_region(img: &mut RgbaImage, a: [f32; 2], b: [f32; 2]) {
    let x0 = a[0].min(b[0]).max(0.0) as u32;
    let y0 = a[1].min(b[1]).max(0.0) as u32;
    let x1 = (a[0].max(b[0]) as u32).min(img.width());
    let y1 = (a[1].max(b[1]) as u32).min(img.height());
    let block = 12u32;
    let mut by = y0;
    while by < y1 {
        let mut bx = x0;
        while bx < x1 {
            let ex = (bx + block).min(x1);
            let ey = (by + block).min(y1);
            let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
            for y in by..ey {
                for x in bx..ex {
                    let p = img.get_pixel(x, y);
                    sr += p[0] as u64;
                    sg += p[1] as u64;
                    sb += p[2] as u64;
                    n += 1;
                }
            }
            if n > 0 {
                let avg = Rgba([(sr / n) as u8, (sg / n) as u8, (sb / n) as u8, 255]);
                for y in by..ey {
                    for x in bx..ex {
                        *img.get_pixel_mut(x, y) = avg;
                    }
                }
            }
            bx = ex;
        }
        by += block;
    }
}

pub fn pixelated_copy(base: &RgbaImage) -> RgbaImage {
    let mut img = base.clone();
    let (w, h) = (img.width() as f32, img.height() as f32);
    pixelate_region(&mut img, [0.0, 0.0], [w, h]);
    img
}

fn load_font() -> Option<FontArc> {
    // Font hệ thống để chữ ghi chú trên ảnh đủ dấu tiếng Việt;
    // font mặc định của egui chỉ là dự phòng cuối.
    if let Some(bytes) = crate::fonts::load_system_font() {
        if let Ok(font) = FontArc::try_from_vec(bytes) {
            return Some(font);
        }
    }
    let defs = egui::FontDefinitions::default();
    let data = defs.font_data.get("Ubuntu-Light")?;
    FontArc::try_from_vec(data.font.to_vec()).ok()
}

fn draw_text(img: &mut RgbaImage, pos: [f32; 2], text: &str, color: [u8; 4], size: f32, font: &FontArc) {
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut caret = pos[0];
    let baseline = pos[1] + scaled.ascent();
    // Nền mờ phía sau chữ cho dễ đọc
    let width: f32 = text.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum();
    for y in (pos[1] as i32 - 2)..=((pos[1] + size) as i32 + 2) {
        for x in (pos[0] as i32 - 3)..=((pos[0] + width) as i32 + 3) {
            if x >= 0 && y >= 0 && x < img.width() as i32 && y < img.height() as i32 {
                blend(img.get_pixel_mut(x as u32, y as u32), [0, 0, 0, 110]);
            }
        }
    }
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(p) = prev {
            caret += scaled.kern(p, id);
        }
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let x = bounds.min.x as i32 + gx as i32;
                let y = bounds.min.y as i32 + gy as i32;
                if x >= 0 && y >= 0 && x < img.width() as i32 && y < img.height() as i32 {
                    let mut c2 = color;
                    c2[3] = (coverage * 255.0) as u8;
                    blend(img.get_pixel_mut(x as u32, y as u32), c2);
                }
            });
        }
        caret += scaled.h_advance(id);
        prev = Some(id);
    }
}

/// Render toàn bộ annotation gộp vào ảnh gốc.
pub fn render(base: &RgbaImage, annotations: &[Annotation]) -> RgbaImage {
    let mut img = base.clone();
    let font = load_font();
    for ann in annotations {
        match ann {
            Annotation::Blur { a, b } => pixelate_region(&mut img, *a, *b),
            Annotation::Arrow { from, to, color, width } => {
                line(&mut img, *from, *to, *width, *color);
                let angle = (to[1] - from[1]).atan2(to[0] - from[0]);
                let head = (width * 5.0).max(14.0);
                let left = [to[0] - head * (angle - 0.45).cos(), to[1] - head * (angle - 0.45).sin()];
                let right = [to[0] - head * (angle + 0.45).cos(), to[1] - head * (angle + 0.45).sin()];
                filled_triangle(&mut img, [*to, left, right], *color);
            }
            Annotation::Rect { a, b, color, width } => {
                let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
                let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
                line(&mut img, [x0, y0], [x1, y0], *width, *color);
                line(&mut img, [x1, y0], [x1, y1], *width, *color);
                line(&mut img, [x1, y1], [x0, y1], *width, *color);
                line(&mut img, [x0, y1], [x0, y0], *width, *color);
            }
            Annotation::Ellipse { a, b, color, width } => {
                let cx = (a[0] + b[0]) / 2.0;
                let cy = (a[1] + b[1]) / 2.0;
                let rx = ((b[0] - a[0]) / 2.0).abs().max(1.0);
                let ry = ((b[1] - a[1]) / 2.0).abs().max(1.0);
                let steps = ((rx + ry) * 2.0).ceil() as i32;
                let mut prev = [cx + rx, cy];
                for i in 1..=steps {
                    let t = i as f32 / steps as f32 * std::f32::consts::TAU;
                    let p = [cx + rx * t.cos(), cy + ry * t.sin()];
                    line(&mut img, prev, p, *width, *color);
                    prev = p;
                }
            }
            Annotation::Stroke { points, color, width, highlight } => {
                let mut c = *color;
                if *highlight {
                    c[3] = 90;
                }
                for pair in points.windows(2) {
                    line(&mut img, pair[0], pair[1], *width, c);
                }
                if points.len() == 1 {
                    stamp(&mut img, points[0][0], points[0][1], width / 2.0, c);
                }
            }
            Annotation::Counter { pos, number, color } => {
                stamp(&mut img, pos[0], pos[1], 14.0, *color);
                if let Some(f) = &font {
                    let text = number.to_string();
                    let size = 18.0;
                    let w = text.len() as f32 * size * 0.55;
                    draw_text(&mut img, [pos[0] - w / 2.0, pos[1] - size / 2.0], &text, [255, 255, 255, 255], size, f);
                }
            }
            Annotation::Text { pos, text, color, size } => {
                if let Some(f) = &font {
                    draw_text(&mut img, *pos, text, *color, *size, f);
                }
            }
        }
    }
    img
}
