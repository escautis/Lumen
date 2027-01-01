//! Shared custom-painted widgets: fonts, glass panels, buttons, sliders,
//! segmented controls and cover painting.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Painter, Pos2,
    Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui,
};
use eframe::egui::style::ScrollStyle;

use crate::backdrop::{cover_uv, gradient_rect};
use crate::icons::paint_icon;
use crate::theme::{black, white, Rgba, Theme};
use crate::App;

// --------------------------------------------------------------------------
// fonts
// --------------------------------------------------------------------------

pub fn freg() -> FontFamily {
    FontFamily::Proportional
}
pub fn fsemi() -> FontFamily {
    FontFamily::Name("semibold".into())
}
pub fn fbold() -> FontFamily {
    FontFamily::Name("bold".into())
}

const FONT_REG: &str = "segoe-ui";
const FONT_SEMI: &str = "segoe-ui-semibold";
const FONT_BOLD: &str = "segoe-ui-bold";

/// Use the Windows Segoe UI family when present, falling back to egui's
/// bundled fonts. Bold/semibold get their own families.
pub fn setup_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::Path::new("C:\\Windows\\Fonts");
    let load = |file: &str, key: &str, fonts: &mut FontDefinitions| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(key.to_string(), FontData::from_owned(bytes).into());
                true
            }
            Err(_) => false,
        }
    };
    let has_reg = load("segoeui.ttf", FONT_REG, &mut fonts);
    let has_semi = load("seguisb.ttf", FONT_SEMI, &mut fonts);
    let has_bold = load("segoeuib.ttf", FONT_BOLD, &mut fonts);

    let prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if has_reg {
        let mut list = vec![FONT_REG.to_string()];
        list.extend(prop.iter().cloned());
        fonts.families.insert(FontFamily::Proportional, list);
    }
    let prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut semi_list = Vec::new();
    if has_semi {
        semi_list.push(FONT_SEMI.to_string());
    } else if has_bold {
        semi_list.push(FONT_BOLD.to_string());
    }
    semi_list.extend(prop.iter().cloned());
    fonts.families.insert(FontFamily::Name("semibold".into()), semi_list);

    let prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold_list = Vec::new();
    if has_bold {
        bold_list.push(FONT_BOLD.to_string());
    } else if has_semi {
        bold_list.push(FONT_SEMI.to_string());
    }
    bold_list.extend(prop.iter().cloned());
    fonts.families.insert(FontFamily::Name("bold".into()), bold_list);

    ctx.set_fonts(fonts);
}

pub fn setup_style(ctx: &Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.scroll = ScrollStyle::floating();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.visuals.dark_mode = true;
    style.visuals.override_text_color = Some(Color32::from_rgb(235, 235, 238));
    style.visuals.selection.bg_fill = Color32::from_rgba_premultiplied(50, 50, 50, 50);
    style.visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    style.visuals.window_fill = Color32::from_rgb(24, 24, 27);
    style.visuals.window_stroke = Stroke::NONE;
    style.visuals.panel_fill = Color32::TRANSPARENT;
    ctx.set_style(style);
}

// --------------------------------------------------------------------------
// text helpers
// --------------------------------------------------------------------------

pub fn fmt_time(seconds: f64) -> String {
    let s = if seconds.is_finite() && seconds > 0.0 { seconds.floor() as i64 } else { 0 };
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

pub fn draw_text(p: &Painter, pos: Pos2, anchor: Align2, s: &str, size: f32, fam: FontFamily, color: Color32) -> Rect {
    p.text(pos, anchor, s, FontId::new(size, fam), color)
}

pub fn text_width(p: &Painter, s: &str, size: f32, fam: FontFamily) -> f32 {
    p.layout_no_wrap(s.to_string(), FontId::new(size, fam), Color32::WHITE).size().x
}

/// Truncate with an ellipsis so the text fits `max_w`.
pub fn elide(p: &Painter, s: &str, size: f32, fam: FontFamily, max_w: f32) -> String {
    if max_w <= 6.0 {
        return String::new();
    }
    let fid = FontId::new(size, fam);
    if p.layout_no_wrap(s.to_string(), fid.clone(), Color32::WHITE).size().x <= max_w {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut cand: String = chars[..mid].iter().collect();
        cand.push('…');
        let w = p.layout_no_wrap(cand, fid.clone(), Color32::WHITE).size().x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

// --------------------------------------------------------------------------
// glass surfaces
// --------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct GlassOpts {
    pub alt: bool,
    pub border: bool,
    pub hover: bool,
    pub accent: bool,
    pub shadow: bool,
    pub sheen: bool,
    pub mul: f32,
}

impl Default for GlassOpts {
    fn default() -> Self {
        Self { alt: false, border: true, hover: false, accent: false, shadow: false, sheen: true, mul: 1.0 }
    }
}

/// Monochrome liquid-glass surface: frosted photo (when a background photo is
/// active), a 150deg panel gradient, soft drop shadow and hairline border.
pub fn paint_glass(app: &App, p: &Painter, rect: Rect, radius: f32, o: &GlassOpts) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let t = &app.theme;
    let alpha = (app.surface_opacity * o.mul).clamp(0.0, 1.0);
    let cr = CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8);

    if o.shadow && alpha > 0.05 {
        let strength = if t.dark { 1.0 } else { 0.6 };
        for (spread, av) in [(46.0f32, 10.0f32), (26.0, 14.0), (12.0, 18.0), (4.0, 20.0)] {
            let r2 = Rect::from_min_max(
                Pos2::new(rect.left() - spread * 0.45, rect.top() + 7.0 - spread * 0.15),
                Pos2::new(rect.right() + spread * 0.45, rect.bottom() + 7.0 + spread * 0.55),
            );
            let a = (av * alpha * strength).round() as u8;
            if a > 0 {
                p.rect_filled(r2, CornerRadius::same(((radius + spread * 0.5).round() as u8).min(60)), Color32::from_black_alpha(a));
            }
        }
    }

    // frosted photo under the panel
    if app.backdrop.has_glass_photo() && alpha < 0.995 {
        let inset = (radius * 0.35).min(rect.width().min(rect.height()) * 0.45);
        let inner = rect.shrink(inset);
        if inner.width() > 2.0 && inner.height() > 2.0 {
            app.backdrop.paint_frosted(p, app.window_rect, inner);
        }
    }

    let base = if o.alt { t.surface_alt } else { t.surface };
    let _ = base;
    let hovered = o.hover;
    let a = (255.0 * alpha).round() as u8;
    if a > 0 {
        // panel background: light at the top-left falling off to the bottom (150deg)
        let (top, bot) = if t.dark {
            if o.alt {
                (Rgba::rgb(27, 27, 31), Rgba::rgb(20, 20, 24))
            } else {
                (Rgba::rgb(24, 24, 28), Rgba::rgb(15, 15, 18))
            }
        } else if o.alt {
            (Rgba::rgb(250, 250, 252), Rgba::rgb(243, 243, 246))
        } else {
            (Rgba::rgb(255, 255, 255), Rgba::rgb(247, 247, 249))
        };
        let (top, bot) = if hovered {
            let lift = if t.dark { white(255) } else { black(255) };
            let k = if t.dark { 0.05 } else { 0.02 };
            (top.mix(lift, k), bot.mix(lift, k * 0.5))
        } else {
            (top, bot)
        };
        p.rect_filled(rect, cr, bot.with_a(a).c());
        // soft vertical blend, inset so corners stay rounded
        let inset = (radius * 0.45).min(rect.width().min(rect.height()) * 0.4).max(0.5);
        let inner = rect.shrink2(egui::vec2(inset, inset.min(2.0)));
        if inner.height() > 4.0 {
            gradient_rect(p, inner, &[(0.0, top.with_a(a)), (1.0, bot.with_a(a))]);
        }
        let _ = o.sheen;
    }

    if o.border && (alpha > 0.002 || o.accent || o.hover) {
        let bc = if o.accent {
            t.accent.with_a(if t.dark { 128 } else { 118 })
        } else if o.hover {
            t.accent.with_a(if t.dark { 70 } else { 58 })
        } else {
            t.border.with_a(if t.dark { 225 } else { 235 })
        };
        p.rect_stroke(rect.shrink(0.5), cr, Stroke::new(1.0, bc.c()), StrokeKind::Inside);
    }
}

/// Simple rounded flat surface (used for menus, popups, inputs).
pub fn rounded_fill(p: &Painter, rect: Rect, radius: f32, fill: Rgba, border: Option<Rgba>) {
    let cr = CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8);
    p.rect_filled(rect, cr, fill.c());
    if let Some(b) = border {
        p.rect_stroke(rect.shrink(0.5), cr, Stroke::new(1.0, b.c()), StrokeKind::Inside);
    }
}

// --------------------------------------------------------------------------
// buttons
// --------------------------------------------------------------------------

pub fn icon_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    rect: Rect,
    icon: &str,
    icon_size: f32,
    tooltip: &str,
    active: bool,
    dot: bool,
    enabled: bool,
    t: &Theme,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(id), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hovered = enabled && resp.hovered();
    let fg = if !enabled {
        t.text3.with_a(90)
    } else if active {
        t.accent_strong
    } else if hovered {
        t.text
    } else {
        t.text3
    };
    let cr = CornerRadius::same((rect.height() * 0.31).clamp(8.0, 12.0).round() as u8);
    if active && enabled {
        p.rect_filled(rect, cr, if hovered { t.accent_soft.mix(t.accent, 0.10) } else { t.accent_soft }.c());
    } else if hovered {
        let bg = if t.dark { white(19) } else { black(14) };
        p.rect_filled(rect, cr, bg.c());
    }
    let ir = Rect::from_center_size(rect.center(), egui::vec2(icon_size, icon_size));
    paint_icon(p, icon, ir, fg.c(), (icon_size * 0.085).clamp(1.2, 2.0));
    if dot && active && enabled {
        p.circle_filled(Pos2::new(rect.center().x, rect.bottom() - 3.0), 2.0, t.accent.c());
    }
    if enabled && !tooltip.is_empty() {
        resp.on_hover_text(tooltip).clicked()
    } else {
        resp.clicked()
    }
}

/// Icon-only button without the active pill (used by the like hearts): the
/// optional tint marks the selected state while keeping the flat look.
pub fn plain_icon_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    rect: Rect,
    icon: &str,
    icon_size: f32,
    tooltip: &str,
    tint: Option<Rgba>,
    enabled: bool,
    t: &Theme,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(id), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hovered = enabled && resp.hovered();
    let fg = if !enabled {
        t.text3.with_a(90)
    } else if let Some(c) = tint {
        if hovered { c.mix(Rgba::rgb(255, 255, 255), 0.25) } else { c }
    } else if hovered {
        t.text
    } else {
        t.text3
    };
    if hovered {
        let cr = CornerRadius::same((rect.height() * 0.31).clamp(8.0, 12.0).round() as u8);
        let bg = if t.dark { white(19) } else { black(14) };
        p.rect_filled(rect, cr, bg.c());
    }
    let ir = Rect::from_center_size(rect.center(), egui::vec2(icon_size, icon_size));
    paint_icon(p, icon, ir, fg.c(), (icon_size * 0.085).clamp(1.2, 2.0));
    if enabled && !tooltip.is_empty() {
        resp.on_hover_text(tooltip).clicked()
    } else {
        resp.clicked()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillStyle {
    Primary,
    Normal,
    Danger,
}

pub fn pill_button(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    rect: Rect,
    label: &str,
    icon: Option<&str>,
    style: PillStyle,
    enabled: bool,
    t: &Theme,
) -> bool {
    let resp = ui.interact(rect, egui::Id::new(id), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hovered = enabled && resp.hovered();
    let cr = CornerRadius::same((rect.height() * 0.5).round().clamp(0.0, 30.0) as u8);
    let (fill, fg, border) = match style {
        PillStyle::Primary => {
            let fill = if !enabled {
                t.surface_hover.with_a(120)
            } else if hovered {
                t.accent_hi
            } else {
                t.accent
            };
            (fill.with_a(if enabled { 255 } else { 110 }), t.on_accent, None)
        }
        PillStyle::Normal => {
            let fill = if hovered { t.surface_hover } else { t.input_bg };
            (fill.with_a(235), if enabled { t.text } else { t.text3 }, Some(t.border_strong.with_a(150)))
        }
        PillStyle::Danger => {
            let fill = if hovered { t.danger.with_a(46) } else { t.danger.with_a(16) };
            (fill, if enabled { t.danger } else { t.danger.with_a(110) }, Some(t.danger.with_a(130)))
        }
    };
    p.rect_filled(rect, cr, fill.c());
    if let Some(b) = border {
        p.rect_stroke(rect.shrink(0.5), cr, Stroke::new(1.0, b.c()), StrokeKind::Inside);
    }
    let lw = text_width(p, label, 12.0, fsemi());
    let iw = if icon.is_some() { 14.0 + 6.0 } else { 0.0 };
    let x0 = rect.center().x - (lw + iw) / 2.0;
    if let Some(ic) = icon {
        let ir = Rect::from_center_size(Pos2::new(x0 + 7.0, rect.center().y), egui::vec2(13.0, 13.0));
        paint_icon(p, ic, ir, fg.with_a(if enabled { 255 } else { 150 }).c(), 1.5);
    }
    draw_text(
        p,
        Pos2::new(x0 + iw, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        12.0,
        fsemi(),
        fg.with_a(if enabled { 255 } else { 150 }).c(),
    );
    if enabled && hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

// --------------------------------------------------------------------------
// sliders
// --------------------------------------------------------------------------

/// Horizontal slider filling `rect`. Returns Some(new_value 0..1) while dragged.
pub fn slider_h(ui: &mut Ui, id: impl std::hash::Hash, rect: Rect, value: f32, t: &Theme, enabled: bool, accent_fill: bool) -> Option<f32> {
    let value = value.clamp(0.0, 1.0);
    let hit = Rect::from_min_max(Pos2::new(rect.left() - 4.0, rect.top()), Pos2::new(rect.right() + 4.0, rect.bottom()));
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let resp = ui.interact(hit, egui::Id::new(id), sense);
    let p = ui.painter();
    let cy = rect.center().y;
    let pad = 7.0;
    let x0 = rect.left() + pad;
    let x1 = rect.right() - pad;
    let fill_col = if !enabled {
        t.text3.with_a(100)
    } else if accent_fill {
        t.accent
    } else {
        t.text
    };
    let track = t.track_idle;
    p.rect_filled(Rect::from_min_max(Pos2::new(x0, cy - 2.0), Pos2::new(x1, cy + 2.0)), 2.0, track.c());
    let mut changed = None;
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            let k = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            changed = Some(k);
        }
    }
    let k = changed.unwrap_or(value);
    let kx = x0 + (x1 - x0) * k;
    if (x1 - x0) * k > 2.0 {
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, cy - 2.0), Pos2::new(kx, cy + 2.0)), 2.0, fill_col.with_a(if enabled { 255 } else { 140 }).c());
    }
    let active = enabled && (resp.hovered() || resp.dragged());
    // soft accent halo around the thumb
    p.circle_filled(Pos2::new(kx, cy), if active { 11.0 } else { 9.0 }, t.accent_soft.with_a(if active { 70 } else { 34 }).c());
    let kcol = if enabled { fill_col } else { t.text3 };
    let border = if t.dark { Rgba::rgb(222, 212, 255) } else { fill_col.mix(black(255), 0.25) };
    p.circle_filled(Pos2::new(kx, cy), 6.0, kcol.c());
    p.circle_stroke(Pos2::new(kx, cy), 5.3, Stroke::new(1.8, border.with_a(if enabled { 235 } else { 120 }).c()));
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(c) = changed {
        if enabled {
            return Some(c);
        }
    }
    None
}

/// Vertical slider (0 at bottom, 1 at top). Returns Some(new_value 0..1).
pub fn slider_v(ui: &mut Ui, id: impl std::hash::Hash, rect: Rect, value: f32, t: &Theme, enabled: bool) -> Option<f32> {
    let value = value.clamp(0.0, 1.0);
    let hit = Rect::from_min_max(Pos2::new(rect.left(), rect.top() - 4.0), Pos2::new(rect.right(), rect.bottom() + 4.0));
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let resp = ui.interact(hit, egui::Id::new(id), sense);
    let p = ui.painter();
    let cx = rect.center().x;
    let pad = 8.0;
    let y0 = rect.top() + pad; // top = max
    let y1 = rect.bottom() - pad; // bottom = min
    let mut changed = None;
    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            let k = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
            changed = Some(k);
        }
    }
    let k = changed.unwrap_or(value);
    let ky = y1 - (y1 - y0) * k;
    let mid = (y0 + y1) / 2.0;
    p.rect_filled(Rect::from_min_max(Pos2::new(cx - 2.0, y0), Pos2::new(cx + 2.0, y1)), 2.0, t.track_idle.c());
    // fill from the center (0 dB) to the knob
    let (fa, fb) = if ky <= mid { (ky, mid) } else { (mid, ky) };
    if fb - fa > 0.5 {
        p.rect_filled(Rect::from_min_max(Pos2::new(cx - 2.0, fa), Pos2::new(cx + 2.0, fb)), 2.0, t.accent.with_a(210).c());
    }
    p.rect_filled(Rect::from_min_max(Pos2::new(cx - 5.0, mid - 0.5), Pos2::new(cx + 5.0, mid + 0.5)), 0.0, t.border_strong.c());
    if resp.hovered() || resp.dragged() {
        p.circle_filled(Pos2::new(cx, ky), 10.0, t.accent_soft.mix(t.accent, 0.2).with_a(60).c());
    }
    p.circle_filled(Pos2::new(cx, ky), 5.6, t.text.c());
    p.circle_stroke(Pos2::new(cx, ky), 5.6, Stroke::new(1.0, t.window_bg.with_a(140).c()));
    changed
}

// --------------------------------------------------------------------------
// segmented control
// --------------------------------------------------------------------------

pub fn segmented(ui: &mut Ui, id: impl std::hash::Hash, rect: Rect, options: &[&str], selected: usize, t: &Theme) -> Option<usize> {
    let p = ui.painter();
    let cr = CornerRadius::same((rect.height() * 0.5).round() as u8);
    p.rect_filled(rect, cr, t.input_bg.c());
    p.rect_stroke(rect.shrink(0.5), cr, Stroke::new(1.0, t.border.c()), StrokeKind::Inside);
    let n = options.len().max(1);
    let seg_w = rect.width() / n as f32;
    let mut picked = None;
    for (i, label) in options.iter().enumerate() {
        let r = Rect::from_min_max(Pos2::new(rect.left() + i as f32 * seg_w, rect.top()), Pos2::new(rect.left() + (i + 1) as f32 * seg_w, rect.bottom()));
        let resp = ui.interact(r, egui::Id::new((&id, i)), Sense::click());
        let sel = i == selected;
        if sel {
            let inner = r.shrink(2.0);
            p.rect_filled(inner, CornerRadius::same((inner.height() * 0.5).round() as u8), t.accent.c());
        } else if resp.hovered() {
            let inner = r.shrink(2.0);
            p.rect_filled(inner, CornerRadius::same((inner.height() * 0.5).round() as u8), t.surface_hover.with_a(160).c());
        }
        let fg = if sel { t.on_accent } else { t.text2 };
        p.text(r.center(), Align2::CENTER_CENTER, *label, FontId::new(11.5, if sel { fsemi() } else { freg() }), fg.c());
        if resp.clicked() && !sel {
            picked = Some(i);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    picked
}

// --------------------------------------------------------------------------
// cover art
// --------------------------------------------------------------------------

pub fn paint_cover(p: &Painter, rect: Rect, radius: f32, tex: Option<&TextureHandle>, default_tex: Option<&TextureHandle>, t: &Theme) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let cr = CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8);
    let bg = if t.dark { Rgba::rgb(10, 10, 12) } else { Rgba::rgb(30, 30, 34) };
    p.rect_filled(rect, cr, bg.c());
    let chosen = tex.or(default_tex);
    if let Some(tex) = chosen {
        let inset = (radius * 0.3).min(rect.width().min(rect.height()) * 0.12);
        let inner = rect.shrink(inset);
        let uv = cover_uv(tex.size_vec2(), inner.size());
        p.image(tex.id(), inner, uv, Color32::WHITE);
    } else {
        let s = rect.width().min(rect.height()) * 0.42;
        let ir = Rect::from_center_size(rect.center(), egui::vec2(s, s));
        paint_icon(p, "note", ir, Rgba::rgb(232, 232, 236).c(), (s * 0.07).clamp(1.4, 2.4));
    }
}

/// Circular cover art (disc / play button) drawn with a triangle-fan
/// textured mesh so the image is clipped to the circle.
pub fn paint_disc_cover(p: &Painter, center: Pos2, radius: f32, tex: Option<&TextureHandle>, bg: Rgba) {
    if radius <= 0.5 {
        return;
    }
    p.circle_filled(center, radius, bg.c());
    let Some(tex) = tex else { return };
    let uv = cover_uv(tex.size_vec2(), egui::vec2(radius * 2.0, radius * 2.0));
    let uc = uv.center();
    let half = uv.size() * 0.5;
    let mut mesh = Mesh::with_texture(tex.id());
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: uc, color: Color32::WHITE });
    let seg = 48usize;
    for i in 0..seg {
        let a = i as f32 / seg as f32 * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(center.x + c * radius, center.y + s * radius),
            uv: Pos2::new(uc.x + c * half.x, uc.y + s * half.y),
            color: Color32::WHITE,
        });
    }
    for i in 0..seg {
        let a = 1 + i as u32;
        let b = 1 + ((i + 1) % seg) as u32;
        mesh.indices.extend_from_slice(&[0, a, b]);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Parse a "#RRGGBB" string into [r,g,b].
pub fn rgb_of(hex: &str) -> [u8; 3] {
    match Rgba::parse(hex) {
        Some(c) => [c.r, c.g, c.b],
        None => [242, 242, 243],
    }
}

pub fn hex_of(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// Draws a clipped, rounded translucent overlay useful for hover states.
pub fn hover_fill(p: &Painter, rect: Rect, radius: f32, fill: Rgba) {
    p.rect_filled(rect, CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8), fill.c());
}

pub fn gradient_mesh_v(p: &Painter, rect: Rect, stops: &[(f32, Rgba)]) {
    gradient_rect(p, rect, stops);
}

pub fn make_mesh() -> Mesh {
    Mesh::default()
}

/// Circle swatch with an optional active ring.
pub fn paint_swatch(p: &Painter, center: Pos2, r: f32, color: Color32, active: bool, ring: Color32) {
    p.circle_filled(center, r, color);
    p.circle_stroke(center, r, Stroke::new(1.0, Color32::from_rgba_premultiplied(40, 40, 40, 40)));
    if active {
        p.circle_stroke(center, r + 3.0, Stroke::new(2.0, ring));
    }
}

pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn arc_from_arc(_: &Arc<()>) {}
