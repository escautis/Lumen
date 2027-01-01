//! Custom-drawn UI, split by region: top bar, sidebar + track list, center
//! pages (now playing / playlists hub), lyrics, playerbar and overlays.

mod center;
mod dock;
mod lyrics;
pub mod mini;
mod overlays;
mod settings;
mod sidebar;
mod topbar;
mod waves;

pub use mini::MiniState;

use eframe::egui::{self, Context, Id, Pos2, Rect, Stroke, StrokeKind, Ui};

use crate::theme::{Rgba, Theme};
use crate::App;

pub const TOPBAR_H: f32 = 68.0;
pub const DOCK_H: f32 = 91.0;
pub const LYRICS_W: f32 = 348.0;
pub const HANDLE_W: f32 = 8.0;
pub const WORKSPACE_GAP: f32 = 14.0;
pub const NARROW_W: f32 = 1160.0;
pub const COMPACT_W: f32 = 760.0;
pub const SHORT_H: f32 = 700.0;

pub fn topbar_height(full: Rect) -> f32 {
    if full.width() <= COMPACT_W {
        60.0
    } else if full.height() <= SHORT_H {
        57.0
    } else {
        TOPBAR_H
    }
}

pub fn dock_height(full: Rect) -> f32 {
    if full.width() <= COMPACT_W {
        83.0
    } else if full.height() <= SHORT_H {
        78.0
    } else {
        DOCK_H
    }
}

/// Keep egui's built-in widgets (text edits, tooltips) in sync with the theme.
pub fn apply_style(ctx: &Context, t: &Theme) {
    let mut style = (*ctx.style()).clone();
    let v = &mut style.visuals;
    v.override_text_color = Some(t.text.c());
    v.selection.bg_fill = t.accent.with_a(140).c();
    v.selection.stroke = Stroke::new(1.0, t.on_accent.c());
    v.extreme_bg_color = t.input_bg.c();
    v.window_fill = if t.dark { Rgba::rgb(24, 24, 28).c() } else { Rgba::rgb(250, 250, 251).c() };
    v.window_stroke = Stroke::new(1.0, t.border_strong.c());
    v.panel_fill = egui::Color32::TRANSPARENT;
    v.widgets.noninteractive.bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = t.input_bg.c();
    v.widgets.hovered.bg_fill = t.surface_hover.c();
    v.widgets.active.bg_fill = t.surface_active.c();
    v.text_cursor.stroke = Stroke::new(1.5, t.accent.c());
    ctx.set_style(style);
}

// ---------------------------------------------------------------- scrolling

pub fn scroll_get(ctx: &Context, id: Id) -> f32 {
    ctx.memory(|m| m.data.get_temp::<f32>(id)).unwrap_or(0.0)
}

pub fn scroll_set(ctx: &Context, id: Id, v: f32) {
    ctx.memory_mut(|m| m.data.insert_temp(id, v));
}

/// Apply mouse-wheel scrolling over `rect`. Returns the new offset (clamped to
/// `0..=max_scroll`). `step` scales the wheel delta.
pub fn wheel_scroll(ctx: &Context, rect: Rect, id: Id, max_scroll: f32, step: f32) -> f32 {
    let mut cur = scroll_get(ctx, id);
    let inside = ctx.input(|i| i.pointer.hover_pos().map(|p| rect.contains(p)).unwrap_or(false));
    if inside && max_scroll > 0.0 {
        let dy = ctx.input(|i| {
            let s = i.smooth_scroll_delta.y;
            if s.abs() > 0.0 { s } else { i.raw_scroll_delta.y }
        });
        if dy.abs() > 0.0 {
            cur -= dy * step;
        }
    }
    let cur = cur.clamp(0.0, max_scroll.max(0.0));
    scroll_set(ctx, id, cur);
    cur
}

/// Draw a slim scrollbar on the right edge when needed.
pub fn paint_scrollbar(p: &egui::Painter, track: Rect, offset: f32, view_h: f32, content_h: f32, t: &Theme, hovered: bool) {
    if content_h <= view_h + 1.0 || view_h <= 4.0 {
        return;
    }
    let bar_w = if hovered { 6.0 } else { 4.0 };
    let x = track.right() - bar_w - 2.0;
    let thumb_h = (view_h * view_h / content_h).clamp(24.0, view_h);
    let max_off = (content_h - view_h).max(1.0);
    let y = track.top() + (view_h - thumb_h) * (offset / max_off).clamp(0.0, 1.0);
    let r = Rect::from_min_size(Pos2::new(x, y), egui::vec2(bar_w, thumb_h));
    let col = if hovered { t.scroll_hover } else { t.scroll_thumb };
    p.rect_filled(r, egui::CornerRadius::same(3), col.with_a(if hovered { 230 } else { 200 }).c());
}

// ---------------------------------------------------------------- helpers

pub fn hline(p: &egui::Painter, rect: Rect, t: &Theme) {
    p.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - 0.5), egui::vec2(rect.width(), 1.0)), 0.0, t.border.with_a(200).c());
}

pub fn vline(p: &egui::Painter, rect: Rect, t: &Theme) {
    p.rect_filled(Rect::from_min_size(Pos2::new(rect.center().x - 0.5, rect.top()), egui::vec2(1.0, rect.height())), 0.0, t.border.with_a(200).c());
}

/// Rounded rect border only.
pub fn outline(p: &egui::Painter, rect: Rect, radius: f32, color: Rgba, w: f32) {
    p.rect_stroke(
        rect.shrink(w * 0.5),
        egui::CornerRadius::same(radius.round().clamp(0.0, 60.0) as u8),
        Stroke::new(w, color.c()),
        StrokeKind::Inside,
    );
}

pub fn clip_rect(p: &egui::Painter, rect: Rect) -> egui::Painter {
    p.with_clip_rect(rect.intersect(p.clip_rect()))
}

impl App {
    pub fn draw_ui(&mut self, ctx: &Context) {
        apply_style(ctx, &self.theme);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                self.window_rect = full;
                ui.allocate_rect(full, egui::Sense::hover());
                let p = ui.painter().clone();
                self.backdrop.paint_window(&p, full, &self.theme);

                let topbar = Rect::from_min_size(full.min, egui::vec2(full.width(), topbar_height(full)));
                let dock_h = dock_height(full);
                let dock = Rect::from_min_max(
                    Pos2::new(full.left(), full.bottom() - dock_h),
                    Pos2::new(full.right(), full.bottom()),
                );
                let body = Rect::from_min_max(
                    Pos2::new(full.left(), topbar.bottom()),
                    Pos2::new(full.right(), dock.top()),
                );

                self.draw_topbar(ui, topbar);
                self.draw_body(ui, body, full);
                self.draw_dock(ui, dock);
                self.draw_overlays(ui, dock);

                if self.drag_hover {
                    self.paint_drop_overlay(&p, full);
                }
            });
    }

    fn draw_body(&mut self, ui: &mut Ui, body: Rect, full: Rect) {
        let compact = full.width() <= COMPACT_W;
        let narrow = !compact && full.width() <= NARROW_W;
        let short = !compact && full.height() <= SHORT_H;
        let pad_lr = if compact { 10.0 } else { 16.0 };
        let pad_t = if compact { 10.0 } else if short { 9.0 } else { 13.0 };
        let pad_b = if compact { 10.0 } else if short { 9.0 } else { 14.0 };
        let area = Rect::from_min_max(
            Pos2::new(body.left() + pad_lr, body.top() + pad_t),
            Pos2::new(body.right() - pad_lr, body.bottom() - pad_b),
        );
        if area.width() < 60.0 || area.height() < 60.0 {
            return;
        }
        let zen = self.zen_mode;
        let show_side = !compact && !zen;
        let mut x = area.left();
        if show_side {
            let sb_w = self.clamp_sidebar(self.sidebar_width);
            let sb = Rect::from_min_max(Pos2::new(x, area.top()), Pos2::new(x + sb_w, area.bottom()));
            self.draw_sidebar(ui, sb);
            let handle = Rect::from_min_max(
                Pos2::new(sb.right() + 2.0, area.top() + 10.0),
                Pos2::new(sb.right() + WORKSPACE_GAP - 2.0, area.bottom() - 10.0),
            );
            if self.draw_sidebar_handle(ui, handle) {
                self.sidebar_width = self.clamp_sidebar(self.sidebar_width);
            }
            x = sb.right() + WORKSPACE_GAP;
        }
        let mut right = area.right();
        let inline_lyrics = self.show_lyrics && !narrow && !compact;
        if inline_lyrics {
            let lw = LYRICS_W.min((area.width() * 0.36).max(240.0)).min(area.width() - 320.0);
            let lr = Rect::from_min_max(Pos2::new(right - lw, area.top()), Pos2::new(right, area.bottom()));
            self.draw_lyrics(ui, lr, false);
            right -= lw + WORKSPACE_GAP;
        }
        let mut center = Rect::from_min_max(Pos2::new(x, area.top()), Pos2::new(right.max(x), area.bottom()));
        // Narrow layouts: lyrics collapse into a slim bottom strip; expanding
        // opens the floating panel over the workspace (wide layouts keep the
        // inline panel untouched).
        let narrow_lyrics = self.show_lyrics && (narrow || compact);
        let mut strip_rect: Option<Rect> = None;
        if narrow_lyrics && !self.lyrics_expanded {
            let strip_h = lyrics::LYRICS_STRIP_H;
            if center.width() > 180.0 && center.height() > strip_h + 180.0 {
                let strip = Rect::from_min_max(
                    Pos2::new(center.left(), area.bottom() - strip_h),
                    Pos2::new(center.right(), area.bottom()),
                );
                center = Rect::from_min_max(center.min, Pos2::new(center.right(), strip.top() - 10.0));
                strip_rect = Some(strip);
            }
        }
        if center.width() > 40.0 {
            self.draw_center(ui, center);
        }
        if let Some(strip) = strip_rect {
            self.draw_lyrics_strip(ui, strip);
        }
        if narrow_lyrics && self.lyrics_expanded {
            // floating lyrics panel over the workspace, anchored to the right
            let w = 350.0f32.min(full.width() - 30.0);
            let top = full.top() + if compact { 68.0 } else { 78.0 };
            let bottom = full.bottom() - if compact { 93.0 } else { 105.0 };
            let lr = Rect::from_min_max(Pos2::new(full.right() - 15.0 - w, top), Pos2::new(full.right() - 15.0, bottom));
            if lr.height() > 80.0 {
                self.draw_lyrics(ui, lr, true);
            }
        }
    }

    fn paint_drop_overlay(&self, p: &egui::Painter, full: Rect) {
        let t = &self.theme;
        p.rect_filled(full, 0.0, Rgba::new(t.window_bg.r, t.window_bg.g, t.window_bg.b, 190).c());
        let inner = full.shrink(24.0);
        p.rect_stroke(
            inner,
            egui::CornerRadius::same(18),
            Stroke::new(2.0, t.accent.with_a(190).c()),
            StrokeKind::Inside,
        );
        p.text(
            inner.center(),
            egui::Align2::CENTER_CENTER,
            "Solte arquivos ou pastas de música para adicionar à biblioteca",
            egui::FontId::new(17.0, crate::widgets::fsemi()),
            t.text.c(),
        );
    }
}
