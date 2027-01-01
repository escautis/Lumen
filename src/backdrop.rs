//! Background photo + frosted glass backdrop support.
//!
//! The window paints a cover-fitted photo behind the glass panels. Panels draw
//! the blurred version of the photo underneath their own rectangle, giving a
//! real frosted/translucent glass look without per-frame blur.

use eframe::egui::{self, Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use image::RgbaImage;

use crate::theme::{black, Rgba, Theme};

pub const DEFAULT_BG_OPACITY: f32 = 0.55;
pub const DEFAULT_SURFACE_OPACITY: f32 = 0.80;
const MAX_PHOTO_SIDE: u32 = 2400;
const MAX_BLUR_SIDE: u32 = 1400;

pub struct Backdrop {
    pub photo_tex: Option<TextureHandle>,
    pub blur_tex: Option<TextureHandle>,
    pub photo_path: String,
    pub photo_opacity: f32,
    pub surface_opacity: f32,
    pub error: String,
    serial: u64,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self::new()
    }
}

impl Backdrop {
    pub fn new() -> Self {
        Self {
            photo_tex: None,
            blur_tex: None,
            photo_path: String::new(),
            photo_opacity: DEFAULT_BG_OPACITY,
            surface_opacity: DEFAULT_SURFACE_OPACITY,
            error: String::new(),
            serial: 0,
        }
    }

    pub fn has_photo(&self) -> bool {
        self.photo_tex.is_some()
    }

    pub fn has_glass_photo(&self) -> bool {
        self.has_photo() && self.photo_opacity > 0.004 && self.surface_opacity < 0.995
    }

    pub fn clear(&mut self) {
        self.photo_tex = None;
        self.blur_tex = None;
        self.photo_path.clear();
    }

    /// Load a background photo from disk and build the blurred glass texture.
    pub fn set_photo(&mut self, ctx: &Context, path: &str) -> bool {
        self.error.clear();
        self.clear();
        if path.is_empty() {
            return false;
        }
        let decoded = image::ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| e.to_string())
            .and_then(|r| r.decode().map_err(|e| e.to_string()));
        let mut img: RgbaImage = match decoded {
            Ok(im) => im.to_rgba8(),
            Err(e) => {
                self.error = e;
                return false;
            }
        };
        let (w, h) = (img.width(), img.height());
        if w == 0 || h == 0 {
            self.error = "Imagem inválida".into();
            return false;
        }
        if w.max(h) > MAX_PHOTO_SIDE {
            img = image::imageops::resize(
                &img,
                scaled_side(w, h, MAX_PHOTO_SIDE),
                scaled_side(h, w, MAX_PHOTO_SIDE),
                image::imageops::FilterType::Triangle,
            );
        }
        self.serial += 1;
        let photo_name = format!("bg_photo_{}", self.serial);
        let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let photo_tex = ctx.load_texture(&photo_name, ci, TextureOptions::LINEAR);

        // blurred version for frosted panels
        let mut blur_src = if img.width().max(img.height()) > MAX_BLUR_SIDE {
            let bw = scaled_side(img.width(), img.height(), MAX_BLUR_SIDE);
            let bh = scaled_side(img.height(), img.width(), MAX_BLUR_SIDE);
            image::imageops::resize(&img, bw, bh, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let radius = ((blur_src.width().max(blur_src.height()) as f32 / 64.0).round() as u32).clamp(4, 28);
        blur_src = box_blur(&blur_src, radius, 3);
        let blur_name = format!("bg_blur_{}", self.serial);
        let bci = ColorImage::from_rgba_unmultiplied(
            [blur_src.width() as usize, blur_src.height() as usize],
            blur_src.as_raw(),
        );
        let blur_tex = ctx.load_texture(&blur_name, bci, TextureOptions::LINEAR);

        self.photo_tex = Some(photo_tex);
        self.blur_tex = Some(blur_tex);
        self.photo_path = path.to_string();
        true
    }

    /// Paint base window color, cover-fitted photo and legibility veil.
    pub fn paint_window(&self, painter: &Painter, rect: Rect, t: &Theme) {
        painter.rect_filled(rect, 0.0, t.window_bg.c());
        // subtle violet wash at the top, as in the body background
        if t.dark && rect.width() > 10.0 && rect.height() > 10.0 {
            let c = Pos2::new(rect.left() + rect.width() * 0.51, rect.top() + rect.height() * 0.33);
            let ax = rect.width() * 0.294;
            let ay = rect.height() * 0.294;
            let inner = Rgba::new(95, 82, 119, 27);
            let outer = Rgba::new(95, 82, 119, 0);
            let seg = 48usize;
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(c, inner.c());
            for k in 0..2 {
                let f = if k == 0 { 0.42 } else { 1.0 };
                for i in 0..seg {
                    let a = i as f32 / seg as f32 * std::f32::consts::TAU;
                    mesh.colored_vertex(Pos2::new(c.x + a.cos() * ax * f, c.y + a.sin() * ay * f), outer.c());
                }
            }
            for i in 0..seg {
                let j = (i + 1) % seg;
                mesh.add_triangle(0, 1 + i as u32, 1 + j as u32);
                let (a0, a1) = (1 + i as u32, 1 + j as u32);
                let (b0, b1) = (1 + seg as u32 + i as u32, 1 + seg as u32 + j as u32);
                mesh.add_triangle(a0, b0, a1);
                mesh.add_triangle(a1, b0, b1);
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        if !self.has_photo() || self.photo_opacity <= 0.004 {
            return;
        }
        let Some(tex) = &self.photo_tex else { return };
        let uv = cover_uv(tex.size_vec2(), rect.size());
        let a = (self.photo_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        painter.image(tex.id(), rect, uv, Color32::from_rgba_premultiplied(a, a, a, a));
        let (top, mid, bot) = if t.dark {
            (black(92), black(44), black(128))
        } else {
            (Rgba::new(248, 248, 250, 78), Rgba::new(248, 248, 250, 34), Rgba::new(248, 248, 250, 108))
        };
        gradient_rect(painter, rect, &[(0.0, top), (0.45, mid), (1.0, bot)]);
    }

    /// Paint the frosted (blurred) photo under a glass panel.
    pub fn paint_frosted(&self, painter: &Painter, window_rect: Rect, panel_rect: Rect) {
        if !self.has_glass_photo() {
            return;
        }
        let Some(blur) = &self.blur_tex else { return };
        if window_rect.width() <= 0.0 || window_rect.height() <= 0.0 {
            return;
        }
        let full_uv = cover_uv(blur.size_vec2(), window_rect.size());
        let fx = |x: f32| full_uv.min.x + (x - window_rect.min.x) / window_rect.width() * (full_uv.max.x - full_uv.min.x);
        let fy = |y: f32| full_uv.min.y + (y - window_rect.min.y) / window_rect.height() * (full_uv.max.y - full_uv.min.y);
        let sub = Rect::from_min_max(
            egui::pos2(fx(panel_rect.min.x), fy(panel_rect.min.y)),
            egui::pos2(fx(panel_rect.max.x), fy(panel_rect.max.y)),
        );
        let clip = panel_rect.intersect(painter.clip_rect());
        if clip.width() <= 0.0 || clip.height() <= 0.0 {
            return;
        }
        painter.with_clip_rect(clip).image(blur.id(), panel_rect, sub, Color32::WHITE);
    }
}

/// UV crop (centered) so a texture covers `target` preserving aspect ratio.
pub fn cover_uv(tex: Vec2, target: Vec2) -> Rect {
    if tex.x <= 0.0 || tex.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    let tex_aspect = tex.x / tex.y;
    let target_aspect = target.x / target.y;
    if tex_aspect > target_aspect {
        let shown = target_aspect / tex_aspect;
        let x0 = (1.0 - shown) * 0.5;
        Rect::from_min_max(egui::pos2(x0, 0.0), egui::pos2(x0 + shown, 1.0))
    } else {
        let shown = tex_aspect / target_aspect;
        let y0 = (1.0 - shown) * 0.5;
        Rect::from_min_max(egui::pos2(0.0, y0), egui::pos2(1.0, y0 + shown))
    }
}

fn scaled_side(side: u32, other: u32, max_side: u32) -> u32 {
    if side == 0 {
        return 1;
    }
    let scaled = (max_side as f64 * other as f64 / side as f64).round() as u32;
    scaled.max(1)
}

/// Vertical color gradient quad.
pub fn gradient_rect(painter: &Painter, rect: Rect, stops: &[(f32, Rgba)]) {
    if stops.is_empty() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for (t, c) in stops {
        let y = rect.top() + rect.height() * t.clamp(0.0, 1.0);
        mesh.colored_vertex(egui::pos2(rect.left(), y), c.c());
        mesh.colored_vertex(egui::pos2(rect.right(), y), c.c());
    }
    for i in 0..stops.len().saturating_sub(1) {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Horizontal gradient quad (left → right).
pub fn gradient_rect_h(painter: &Painter, rect: Rect, stops: &[(f32, Rgba)]) {
    if stops.is_empty() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for (t, c) in stops {
        let x = rect.left() + rect.width() * t.clamp(0.0, 1.0);
        mesh.colored_vertex(egui::pos2(x, rect.top()), c.c());
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), c.c());
    }
    for i in 0..stops.len().saturating_sub(1) {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, d, c);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Fast separable box blur repeated `passes` times (gaussian-like).
pub fn box_blur(src: &RgbaImage, radius: u32, passes: u32) -> RgbaImage {
    let (w, h) = (src.width() as usize, src.height() as usize);
    if w == 0 || h == 0 || radius == 0 {
        return src.clone();
    }
    let mut cur: Vec<u8> = src.as_raw().clone();
    let mut tmp: Vec<u8> = vec![0; cur.len()];
    let r = radius as usize;
    for _ in 0..passes {
        // horizontal
        for y in 0..h {
            let row = y * w * 4;
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for x in 0..=r.min(w - 1) {
                let p = row + x * 4;
                for c in 0..4 {
                    acc[c] += cur[p + c] as u32;
                }
                count += 1;
            }
            for x in 0..w {
                let o = row + x * 4;
                for c in 0..4 {
                    tmp[o + c] = (acc[c] / count) as u8;
                }
                let add_x = x + r + 1;
                if add_x < w {
                    let p = row + add_x * 4;
                    for c in 0..4 {
                        acc[c] += cur[p + c] as u32;
                    }
                    count += 1;
                }
                if x >= r {
                    let sub_x = x - r;
                    let p = row + sub_x * 4;
                    for c in 0..4 {
                        acc[c] -= cur[p + c] as u32;
                    }
                    count -= 1;
                }
            }
        }
        // vertical
        for x in 0..w {
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for y in 0..=r.min(h - 1) {
                let p = (y * w + x) * 4;
                for c in 0..4 {
                    acc[c] += tmp[p + c] as u32;
                }
                count += 1;
            }
            for y in 0..h {
                let o = (y * w + x) * 4;
                for c in 0..4 {
                    cur[o + c] = (acc[c] / count) as u8;
                }
                let add_y = y + r + 1;
                if add_y < h {
                    let p = (add_y * w + x) * 4;
                    for c in 0..4 {
                        acc[c] += tmp[p + c] as u32;
                    }
                    count += 1;
                }
                if y >= r {
                    let sub_y = y - r;
                    let p = (sub_y * w + x) * 4;
                    for c in 0..4 {
                        acc[c] -= tmp[p + c] as u32;
                    }
                    count -= 1;
                }
            }
        }
    }
    RgbaImage::from_raw(w as u32, h as u32, cur).unwrap_or_else(|| src.clone())
}
