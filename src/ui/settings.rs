//! Settings popup: Themes gallery (dark, light, auto following Windows and
//! slots for future themes), Appearance, Library & scale, Equalizer and About.

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::audio;
use crate::icons::paint_icon;
use crate::theme::{black, white, Rgba, ACCENT_PRESETS};
use crate::widgets::{draw_text, elide, fbold, freg, fsemi, pill_button, segmented, slider_h, text_width, PillStyle};
use crate::{App, Modal, APP_NAME, APP_VERSION};

const CARD_PAD: f32 = 18.0;
const ROW: f32 = 16.0;
const SLH: f32 = 20.0;
const GAP: f32 = 12.0;
const TITLE_H: f32 = 20.0;
const SEG_H: f32 = 30.0;
const SW: f32 = 26.0;
const SW_STEP: f32 = 33.0;
const SEC_GAP: f32 = 14.0;
const CARD_R: f32 = 14.0;
const HEAD_H: f32 = 64.0;

fn card_bg(t: &crate::theme::Theme) -> Rgba {
    if t.dark {
        t.surface_alt.with_a(210)
    } else {
        Rgba::rgb(247, 247, 249)
    }
}

fn panel_bg(t: &crate::theme::Theme) -> Rgba {
    if t.dark {
        Rgba::rgb(20, 20, 24)
    } else {
        Rgba::rgb(251, 251, 253)
    }
}

fn section(p: &egui::Painter, r: Rect, t: &crate::theme::Theme) {
    p.rect_filled(r, CornerRadius::same(CARD_R as u8), card_bg(t).c());
    p.rect_stroke(
        r.shrink(0.5),
        CornerRadius::same(CARD_R as u8),
        Stroke::new(1.0, t.border.with_a(if t.dark { 210 } else { 235 }).c()),
        StrokeKind::Inside,
    );
}

fn theme_metrics(content_w: f32) -> (f32, f32, f32) {
    let gap = 10.0;
    let card_w = ((content_w - 3.0 * gap) / 4.0).floor().max(80.0);
    let thumb_h = (card_w * 0.56).round().clamp(60.0, 100.0);
    let card_h = 8.0 + thumb_h + 8.0 + 16.0 + 2.0 + 13.0 + 8.0;
    (card_w, thumb_h, card_h)
}

fn accent_inline(inner_w: f32, p: &egui::Painter) -> bool {
    let need = text_width(p, "Cor de destaque", 12.5, freg()) + 14.0 + 9.0 * SW_STEP + SW;
    inner_w >= need
}

fn heights(cw: f32, p: &egui::Painter, about_h: f32) -> [f32; 5] {
    let inner_w = cw - 2.0 * CARD_PAD;
    let inline = accent_inline(inner_w, p);
    let accent_h = if inline { SW } else { ROW + 8.0 + SW };
    let (_, _, card_h) = theme_metrics(inner_w);
    let h_themes = CARD_PAD + TITLE_H + GAP + card_h + CARD_PAD;
    let h_ap = CARD_PAD + TITLE_H + GAP + accent_h + GAP + 1.0 + GAP + 34.0 + 10.0 + (ROW + 4.0 + SLH) + 10.0 + (ROW + 4.0 + SLH) + 12.0 + 28.0 + 6.0 + 20.0 + CARD_PAD;
    let h_lib = CARD_PAD + TITLE_H + GAP + (ROW + 4.0 + SLH) + 10.0 + (ROW + 4.0 + SLH) + 14.0 + 32.0 + CARD_PAD;
    let h_eq = CARD_PAD + 26.0 + GAP + crate::ui::dock::EQ_BANK_H + CARD_PAD;
    let h_about = CARD_PAD + TITLE_H + GAP + SEG_H + GAP + about_h + CARD_PAD;
    [h_themes, h_ap, h_lib, h_eq, h_about]
}

/// Quarter-circle corner masks so a clipped split thumbnail keeps rounded corners.
fn mask_corners(p: &egui::Painter, r: Rect, radius: f32, fill: Rgba) {
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    if rad < 0.5 {
        return;
    }
    let arc = |cx: f32, cy: f32, a0: f32, a1: f32, corner: Pos2| {
        let mut pts = vec![corner];
        let n = 6;
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            pts.push(Pos2::new(cx + rad * a.cos(), cy + rad * a.sin()));
        }
        p.add(egui::Shape::convex_polygon(pts, fill.c(), Stroke::NONE));
    };
    let pi = std::f32::consts::PI;
    arc(r.left() + rad, r.top() + rad, pi, 1.5 * pi, Pos2::new(r.left(), r.top()));
    arc(r.right() - rad, r.top() + rad, 1.5 * pi, 2.0 * pi, Pos2::new(r.right(), r.top()));
    arc(r.right() - rad, r.bottom() - rad, 0.0, 0.5 * pi, Pos2::new(r.right(), r.bottom()));
    arc(r.left() + rad, r.bottom() - rad, 0.5 * pi, pi, Pos2::new(r.left(), r.bottom()));
}

/// Miniature player preview used by the theme cards.
fn paint_thumb(p: &egui::Painter, r: Rect, dark: bool, accent: Rgba) {
    let bg = if dark { Rgba::rgb(10, 10, 13) } else { Rgba::rgb(244, 244, 247) };
    let panel = if dark { Rgba::rgb(24, 24, 29) } else { Rgba::rgb(255, 255, 255) };
    let bar = if dark { Rgba::rgb(11, 11, 13) } else { Rgba::rgb(250, 250, 251) };
    let line = if dark { white(18) } else { black(16) };
    let line2 = if dark { white(38) } else { black(34) };
    let disc = if dark { Rgba::rgb(3, 3, 5) } else { Rgba::rgb(32, 32, 37) };
    let cr = CornerRadius::same(9);
    p.rect_filled(r, cr, bg.c());

    // top bar
    let top_h = 12.0;
    p.rect_filled(
        Rect::from_min_size(r.min, egui::vec2(r.width(), top_h)),
        CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 },
        bar.c(),
    );
    p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), r.top() + top_h - 1.0), egui::vec2(r.width(), 1.0)), 0.0, line.c());
    p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 6.0, r.top() + 3.0), egui::vec2(6.0, 6.0)), CornerRadius::same(2), accent.c());
    p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 15.0, r.top() + 5.0), egui::vec2(18.0, 2.0)), 1.0, line2.c());

    // bottom bar
    let bot_h = 14.0;
    let bot_y = r.bottom() - bot_h;
    p.rect_filled(
        Rect::from_min_size(Pos2::new(r.left(), bot_y), egui::vec2(r.width(), bot_h)),
        CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 },
        bar.c(),
    );
    p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), bot_y), egui::vec2(r.width(), 1.0)), 0.0, line.c());
    let pc = Pos2::new(r.center().x, bot_y + bot_h / 2.0);
    p.circle_filled(pc, 4.4, panel.c());
    p.circle_stroke(pc, 4.4, Stroke::new(0.8, line2.c()));
    p.circle_filled(pc, 1.5, accent.c());
    p.rect_filled(Rect::from_min_size(Pos2::new(pc.x - 42.0, pc.y - 1.0), egui::vec2(28.0, 2.0)), 1.0, line2.c());
    p.rect_filled(Rect::from_min_size(Pos2::new(pc.x + 14.0, pc.y - 1.0), egui::vec2(28.0, 2.0)), 1.0, line2.c());

    // body
    let body_top = r.top() + top_h + 4.0;
    let body_bot = bot_y - 4.0;
    let body_h = (body_bot - body_top).max(8.0);

    // sidebar mini panel
    let sb_w = (r.width() * 0.26).clamp(26.0, 46.0);
    let sb = Rect::from_min_size(Pos2::new(r.left() + 5.0, body_top), egui::vec2(sb_w, body_h));
    p.rect_filled(sb, CornerRadius::same(4), panel.c());
    for i in 0..4 {
        let ly = sb.top() + 5.0 + i as f32 * 6.5;
        if ly < sb.bottom() - 3.0 {
            let w = (sb.width() - 8.0) * if i == 0 { 1.0 } else if i % 2 == 0 { 0.62 } else { 0.8 };
            let col = if i == 0 { accent.with_a(210) } else { line2 };
            p.rect_filled(Rect::from_min_size(Pos2::new(sb.left() + 4.0, ly), egui::vec2(w, 2.0)), 1.0, col.c());
        }
    }

    // lyrics mini panel
    let ly_w = (r.width() * 0.24).clamp(24.0, 44.0);
    let lr = Rect::from_min_size(Pos2::new(r.right() - 5.0 - ly_w, body_top), egui::vec2(ly_w, body_h));
    p.rect_filled(lr, CornerRadius::same(4), panel.c());
    for i in 0..4 {
        let ly = lr.top() + 5.0 + i as f32 * 6.5;
        if ly < lr.bottom() - 3.0 {
            let w = (lr.width() - 8.0) * if i == 1 { 0.95 } else { 0.68 };
            let col = if i == 1 { accent.with_a(220) } else { line2 };
            p.rect_filled(Rect::from_min_size(Pos2::new(lr.left() + 4.0, ly), egui::vec2(w, 2.0)), 1.0, col.c());
        }
    }

    // center circular artwork with accent halo
    let cx = (sb.right() + lr.left()) / 2.0;
    let cyy = (body_top + body_bot) / 2.0;
    let rad = (body_h * 0.34).min((lr.left() - sb.right()) * 0.30).max(6.0);
    let c = Pos2::new(cx, cyy);
    p.circle_stroke(c, rad + 3.0, Stroke::new(1.2, accent.with_a(95).c()));
    p.circle_filled(c, rad, disc.c());
    p.circle_stroke(c, rad, Stroke::new(1.0, accent.with_a(170).c()));
}

impl App {
    pub fn draw_settings_popup(&mut self, ui: &mut Ui, full: Rect) {
        if !self.settings_open {
            return;
        }
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let blocker = ui.interact(full, Id::new("block_settings"), Sense::click());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(if t.dark { 120 } else { 80 }));

        let w = 780.0f32.min(full.width() - 24.0);
        let h = 700.0f32.min(full.height() - 32.0).max(260.0);
        let rect = Rect::from_center_size(full.center(), egui::vec2(w, h));

        // shadow + opaque panel
        for (spread, av) in [(26.0f32, 46u8), (12.0, 60), (4.0, 70)] {
            let r2 = Rect::from_min_max(
                Pos2::new(rect.left() - spread * 0.3, rect.top() + 6.0),
                Pos2::new(rect.right() + spread * 0.3, rect.bottom() + spread * 0.55),
            );
            p.rect_filled(r2, CornerRadius::same(24), Color32::from_black_alpha(av));
        }
        p.rect_filled(rect, CornerRadius::same(18), panel_bg(&t).c());
        p.rect_stroke(rect.shrink(0.5), CornerRadius::same(18), Stroke::new(1.0, t.border.with_a(220).c()), StrokeKind::Inside);

        // ---- header
        let header = Rect::from_min_size(rect.min, egui::vec2(rect.width(), HEAD_H));
        p.rect_filled(
            Rect::from_min_size(rect.min, egui::vec2(rect.width(), HEAD_H)),
            CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 },
            panel_bg(&t).c(),
        );
        draw_text(&p, Pos2::new(header.left() + 24.0, header.center().y), Align2::LEFT_CENTER, "Configurações", 20.0, fbold(), t.text.c());

        // ---- scroll viewport
        let view = Rect::from_min_max(Pos2::new(rect.left() + 24.0, header.bottom()), Pos2::new(rect.right() - 24.0, rect.bottom() - 18.0));
        if view.width() < 120.0 || view.height() < 60.0 {
            return;
        }
        let cw = view.width() - 10.0;
        let inner_w = cw - 2.0 * CARD_PAD;

        let about = format!(
            "{APP_NAME} v{APP_VERSION} · Player de música offline.\nSeus dados ficam em {}",
            self.store.state_path.display()
        );
        let about_job = {
            let mut job = egui::text::LayoutJob::simple(about, egui::FontId::new(11.5, freg()), t.text3.c(), inner_w.max(80.0));
            job.wrap.max_width = inner_w.max(80.0);
            p.layout_job(job)
        };
        let about_h = about_job.size().y.max(16.0);
        let hs = heights(cw, &p, about_h);
        let total_h = 4.0 + hs[0] + SEC_GAP + hs[1] + SEC_GAP + hs[2] + SEC_GAP + hs[3] + SEC_GAP + hs[4] + 8.0;
        let max_scroll = (total_h - view.height()).max(0.0);
        let sid = Id::new("settings_scroll");
        let off = crate::ui::wheel_scroll(ui.ctx(), view, sid, max_scroll, 1.0);
        let clip = p.with_clip_rect(view.intersect(ui.clip_rect()));
        let in_view = |r: Rect| view.intersects(r);
        // Interactive widgets (buttons, sliders, switches, segmented controls)
        // paint through `ui`, so clip the whole scrolled area to the panel
        // viewport while drawing it; otherwise rows scrolled out of view leak
        // over the header and the bottom edge.
        let prev_clip = ui.clip_rect();
        let scroll_clip = view.intersect(prev_clip);
        ui.set_clip_rect(scroll_clip);

        let mut y = view.top() + 4.0 - off;
        let card = |y: f32, hh: f32| Rect::from_min_size(Pos2::new(view.left(), y), egui::vec2(cw, hh));
        let cards = [
            card(y, hs[0]),
            card(y + hs[0] + SEC_GAP, hs[1]),
            card(y + hs[0] + SEC_GAP + hs[1] + SEC_GAP, hs[2]),
            card(y + hs[0] + SEC_GAP + hs[1] + SEC_GAP + hs[2] + SEC_GAP, hs[3]),
            card(y + hs[0] + SEC_GAP + hs[1] + SEC_GAP + hs[2] + SEC_GAP + hs[3] + SEC_GAP, hs[4]),
        ];
        for c in cards.iter() {
            if in_view(*c) {
                section(&clip, *c, &t);
            }
        }

        // ================================================== 1. Temas
        if in_view(cards[0]) {
            let c = cards[0];
            let x = c.left() + CARD_PAD;
            draw_text(&clip, Pos2::new(x, c.top() + CARD_PAD + TITLE_H / 2.0), Align2::LEFT_CENTER, "Temas", 14.0, fsemi(), t.text.c());
            let hint = "Escolha o visual do player";
            draw_text(&clip, Pos2::new(c.right() - CARD_PAD, c.top() + CARD_PAD + TITLE_H / 2.0), Align2::RIGHT_CENTER, hint, 11.0, freg(), t.text_dim.c());
            let (card_w, thumb_h, card_h) = theme_metrics(inner_w);
            let gap = 10.0;
            let top = c.top() + CARD_PAD + TITLE_H + GAP;
            let entries: [(&str, &str, &str, usize); 4] = [
                ("dark", "Escuro", "Visual noturno", 0),
                ("light", "Claro", "Visual claro", 1),
                ("auto", "Automático", "Segue o Windows", 2),
                ("", "Novo tema", "Em breve", 3),
            ];
            let accent = t.accent;
            let mut picked: Option<&'static str> = None;
            for (i, (name, label, caption, kind)) in entries.iter().enumerate() {
                let cr = Rect::from_min_size(Pos2::new(x + i as f32 * (card_w + gap), top), egui::vec2(card_w, card_h));
                let active = *kind < 3 && self.theme_name == *name;
                let sense = if *kind < 3 { Sense::click() } else { Sense::hover() };
                let resp = ui.interact(cr, Id::new(("theme_card", i)), sense);
                let hovered = *kind < 3 && resp.hovered();
                let fill = if active {
                    if t.dark { Rgba::new(167, 139, 250, 22) } else { Rgba::new(167, 139, 250, 24) }
                } else if hovered {
                    if t.dark { white(14) } else { black(9) }
                } else if *kind == 3 {
                    if t.dark { white(4) } else { black(3) }
                } else if t.dark {
                    white(7)
                } else {
                    black(5)
                };
                let border = if active {
                    t.accent.with_a(210)
                } else if hovered {
                    t.border_strong
                } else {
                    t.border.with_a(210)
                };
                clip.rect_filled(cr, CornerRadius::same(12), fill.c());
                clip.rect_stroke(cr.shrink(0.5), CornerRadius::same(12), Stroke::new(if active { 1.5 } else { 1.0 }, border.c()), StrokeKind::Inside);

                let thumb = Rect::from_min_size(Pos2::new(cr.left() + 8.0, cr.top() + 8.0), egui::vec2(card_w - 16.0, thumb_h));
                let thumb_clip = clip.with_clip_rect(thumb.intersect(clip.clip_rect()));
                match kind {
                    0 => paint_thumb(&thumb_clip, thumb, true, accent),
                    1 => paint_thumb(&thumb_clip, thumb, false, accent),
                    2 => {
                        let left_clip = thumb_clip.with_clip_rect(Rect::from_min_max(thumb.min, Pos2::new(thumb.center().x, thumb.bottom())).intersect(thumb_clip.clip_rect()));
                        let right_clip = thumb_clip.with_clip_rect(Rect::from_min_max(Pos2::new(thumb.center().x, thumb.top()), thumb.max).intersect(thumb_clip.clip_rect()));
                        paint_thumb(&left_clip, thumb, true, accent);
                        paint_thumb(&right_clip, thumb, false, accent);
                        mask_corners(&thumb_clip, thumb, 9.0, fill);
                        thumb_clip.rect_stroke(thumb.shrink(0.5), CornerRadius::same(9), Stroke::new(1.0, t.border.with_a(200).c()), StrokeKind::Inside);
                    }
                    _ => {
                        clip.rect_filled(thumb, CornerRadius::same(9), if t.dark { white(5) } else { black(4) }.c());
                        clip.rect_stroke(thumb.shrink(0.5), CornerRadius::same(9), Stroke::new(1.0, t.border.with_a(200).c()), StrokeKind::Inside);
                        paint_icon(&clip, "plus", Rect::from_center_size(thumb.center(), egui::vec2(18.0, 18.0)), t.text_dim.c(), 1.6);
                    }
                }
                if active {
                    let bc = Pos2::new(thumb.right() - 11.0, thumb.top() + 11.0);
                    clip.circle_filled(bc, 8.5, t.accent.c());
                    paint_icon(&clip, "check", Rect::from_center_size(bc, egui::vec2(10.0, 10.0)), t.on_accent.c(), 1.8);
                }
                let lbl_col = if active { t.text } else if *kind == 3 { t.text3 } else { t.text2 };
                draw_text(&clip, Pos2::new(cr.left() + 10.0, thumb.bottom() + 8.0 + 8.0), Align2::LEFT_CENTER, label, 12.5, fsemi(), lbl_col.c());
                draw_text(&clip, Pos2::new(cr.left() + 10.0, thumb.bottom() + 8.0 + 16.0 + 2.0 + 6.5), Align2::LEFT_CENTER, caption, 10.5, freg(), t.text_dim.c());
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && *kind < 3 {
                    picked = Some(name);
                }
            }
            if let Some(name) = picked {
                self.set_theme_name(name);
            }
        }

        // ================================================== 2. Aparência
        if in_view(cards[1]) {
            let c = cards[1];
            let x = c.left() + CARD_PAD;
            let mut yy = c.top() + CARD_PAD;
            draw_text(&clip, Pos2::new(x, yy + TITLE_H / 2.0), Align2::LEFT_CENTER, "Aparência", 14.0, fsemi(), t.text.c());
            yy += TITLE_H + GAP;

            let normal = self.accent_color.to_uppercase();
            let mut picked: Option<String> = None;
            let mut toggle_custom = false;
            let inline = accent_inline(inner_w, &p);
            let (sw_x, sw_y) = if inline {
                draw_text(&clip, Pos2::new(x, yy + SW / 2.0), Align2::LEFT_CENTER, "Cor de destaque", 12.5, freg(), t.text2.c());
                let lw = text_width(&clip, "Cor de destaque", 12.5, freg());
                let sx = x + lw + 14.0;
                yy += SW + GAP;
                (sx, yy - GAP - SW)
            } else {
                draw_text(&clip, Pos2::new(x, yy + ROW / 2.0), Align2::LEFT_CENTER, "Cor de destaque", 12.5, freg(), t.text2.c());
                yy += ROW + 8.0;
                let sy = yy;
                yy += SW + GAP;
                (x, sy)
            };
            let sw_cy = sw_y + SW / 2.0;
            for (i, (_label, hex)) in ACCENT_PRESETS.iter().enumerate() {
                let center = Pos2::new(sw_x + SW / 2.0 + i as f32 * SW_STEP, sw_cy);
                let r = Rect::from_center_size(center, egui::vec2(SW, SW));
                if !view.contains(center) {
                    // still painted below, just not interactive
                }
                let resp = ui.interact(r, Id::new(("accent_sw", i)), Sense::click());
                let active = normal == hex.to_uppercase();
                let hovered = resp.hovered();
                let col = Rgba::parse(hex).unwrap_or(Rgba::rgb(255, 255, 255));
                let rad = if hovered { SW / 2.0 + 0.8 } else { SW / 2.0 - 0.5 };
                clip.circle_filled(center, rad, col.c());
                let edge = if col.luma() > 0.8 { Rgba::new(0, 0, 0, 45) } else { Rgba::new(255, 255, 255, 40) };
                clip.circle_stroke(center, rad, Stroke::new(1.0, edge.c()));
                if active {
                    clip.circle_stroke(center, SW / 2.0 + 3.0, Stroke::new(2.0, if t.dark { t.accent_hi } else { t.text }.c()));
                }
                let clicked = resp.clicked() && view.contains(center);
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    resp.on_hover_text(*_label);
                }
                if clicked {
                    picked = Some(hex.to_string());
                }
            }
            // custom swatch (rainbow ring with plus)
            let center = Pos2::new(sw_x + SW / 2.0 + 9.0 * SW_STEP, sw_cy);
            let r = Rect::from_center_size(center, egui::vec2(SW, SW));
            let resp = ui.interact(r, Id::new("accent_custom"), Sense::click());
            let is_custom = !ACCENT_PRESETS.iter().any(|(_, h)| h.eq_ignore_ascii_case(&normal));
            let hovered = resp.hovered();
            let rad = if hovered { SW / 2.0 + 0.8 } else { SW / 2.0 - 0.5 };
            clip.circle_filled(center, rad, t.input_bg.c());
            let seg_cols = [
                Rgba::rgb(244, 96, 96),
                Rgba::rgb(245, 190, 80),
                Rgba::rgb(90, 210, 130),
                Rgba::rgb(90, 160, 245),
                Rgba::rgb(160, 110, 240),
                Rgba::rgb(240, 110, 190),
            ];
            for (k, col) in seg_cols.iter().enumerate() {
                let a0 = k as f32 / 6.0 * std::f32::consts::TAU - 0.5;
                let a1 = (k + 1) as f32 / 6.0 * std::f32::consts::TAU - 0.5;
                let mut pts = vec![center];
                for s in 0..4 {
                    let a = a0 + (a1 - a0) * s as f32 / 3.0;
                    pts.push(Pos2::new(center.x + rad * a.cos(), center.y + rad * a.sin()));
                }
                clip.add(egui::Shape::convex_polygon(pts, col.with_a(235).c(), Stroke::NONE));
            }
            clip.circle_filled(center, rad * 0.52, card_bg(&t).c());
            paint_icon(&clip, "plus", Rect::from_center_size(center, egui::vec2(11.0, 11.0)), t.text.c(), 1.6);
            clip.circle_stroke(center, SW / 2.0, Stroke::new(1.0, Rgba::new(255, 255, 255, 50).c()));
            if is_custom {
                clip.circle_stroke(center, SW / 2.0 + 3.0, Stroke::new(2.0, if t.dark { t.accent_hi } else { t.text }.c()));
            }
            let custom_clicked = resp.clicked() && view.contains(center);
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                resp.on_hover_text("Escolher cor personalizada");
            }
            if custom_clicked {
                toggle_custom = true;
            }
            if let Some(hex) = picked {
                self.set_accent_color(&hex);
            }
            if toggle_custom {
                if self.accent_picker {
                    self.accent_picker = false;
                } else {
                    let cc = Rgba::parse(&self.accent_color).unwrap_or(Rgba::rgb(167, 139, 250));
                    let tmp_key = Id::new("accent_picker_tmp");
                    ui.ctx().memory_mut(|m| m.data.insert_temp(tmp_key, [cc.r, cc.g, cc.b]));
                    self.accent_picker = true;
                }
            }

            // divider
            clip.rect_filled(Rect::from_min_size(Pos2::new(x, yy), egui::vec2(inner_w, 1.0)), 0.0, t.border.with_a(200).c());
            yy += 1.0 + GAP;

            // background photo row
            draw_text(&clip, Pos2::new(x, yy + 8.0), Align2::LEFT_CENTER, "Foto de fundo", 12.5, freg(), t.text2.c());
            let bg_name = if self.bg_photo.is_empty() {
                "Nenhuma foto escolhida".to_string()
            } else {
                self.bg_photo.clone()
            };
            let rm_r = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - 104.0, yy + 1.0), egui::vec2(104.0, 32.0));
            let pick_r = Rect::from_min_size(Pos2::new(rm_r.left() - 8.0 - 132.0, yy + 1.0), egui::vec2(132.0, 32.0));
            let name_w = (pick_r.left() - 10.0 - x).max(40.0);
            let bg_name_el = elide(&clip, &bg_name, 11.0, freg(), name_w);
            draw_text(&clip, Pos2::new(x, yy + 22.0), Align2::LEFT_CENTER, &bg_name_el, 11.0, freg(), t.text_dim.c());
            if pill_button(ui, "set_bg_pick", pick_r, "Escolher foto", Some("image"), PillStyle::Normal, true, &t) {
                self.choose_background_photo(ui.ctx());
            }
            if pill_button(ui, "set_bg_remove", rm_r, "Remover", Some("trash"), PillStyle::Danger, !self.bg_photo.is_empty(), &t) {
                self.remove_background_photo();
            }
            yy += 34.0 + 10.0;

            // opacity sliders
            self.label_value(&clip, x, yy, inner_w, "Opacidade da foto", &format!("{:.0}%", self.bg_opacity * 100.0), &t);
            let sr = Rect::from_min_size(Pos2::new(x, yy + ROW + 4.0), egui::vec2(inner_w, SLH));
            if let Some(v) = slider_h(ui, "set_bg_opacity", sr, self.bg_opacity, &t, true, true) {
                self.set_bg_opacity(v);
            }
            yy += ROW + 4.0 + SLH + 10.0;
            self.label_value(&clip, x, yy, inner_w, "Opacidade das abas e painéis", &format!("{:.0}%", self.surface_opacity * 100.0), &t);
            let sr = Rect::from_min_size(Pos2::new(x, yy + ROW + 4.0), egui::vec2(inner_w, SLH));
            if let Some(v) = slider_h(ui, "set_surface_opacity", sr, self.surface_opacity, &t, true, true) {
                self.set_surface_opacity(v);
            }
            yy += ROW + 4.0 + SLH + 12.0;

            // reduce motion: switch (automatic follows the Windows setting)
            let reduce = self.reduce_motion_active();
            let sw_cy = yy + 14.0;
            draw_text(&clip, Pos2::new(x, sw_cy), Align2::LEFT_CENTER, "Reduzir animações", 12.5, freg(), t.text2.c());
            let track = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - 40.0, sw_cy - 11.0), egui::vec2(40.0, 22.0));
            let hit = Rect::from_min_max(Pos2::new(track.left() - 6.0, track.top() - 5.0), Pos2::new(track.right() + 6.0, track.bottom() + 5.0));
            let resp = ui.interact(hit, Id::new("set_reduce_motion"), Sense::click());
            let track_col = if reduce { t.accent } else { t.input_bg };
            clip.rect_filled(track, CornerRadius::same(11), track_col.c());
            clip.rect_stroke(
                track.shrink(0.5),
                CornerRadius::same(11),
                Stroke::new(1.0, if reduce { track_col } else { t.border_strong }.c()),
                StrokeKind::Inside,
            );
            let knob_x = if reduce { track.right() - 11.0 } else { track.left() + 11.0 };
            clip.circle_filled(Pos2::new(knob_x, sw_cy), 8.0, if reduce { t.on_accent } else { t.text2 }.c());
            let clicked = resp.clicked() && view.contains(Pos2::new(x, sw_cy));
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                resp.on_hover_text("Segue o Windows quando definido automaticamente");
            }
            if clicked {
                self.set_reduce_motion(Some(!reduce));
            }
            yy += 28.0 + 6.0;
            let win_txt = match self.windows_animations {
                Some(true) => "Windows: animações ligadas",
                Some(false) => "Windows: animações reduzidas",
                None => "Preferência do Windows indisponível",
            };
            let mode_txt = if self.reduce_motion.is_some() { "Definido manualmente" } else { "Automático" };
            let status = format!("{mode_txt} · {win_txt}");
            let show_reset = self.reduce_motion.is_some();
            let reset_w = 156.0f32;
            let status_w = (inner_w - if show_reset { reset_w + 8.0 } else { 0.0 }).max(40.0);
            let status_el = elide(&clip, &status, 11.0, freg(), status_w);
            draw_text(&clip, Pos2::new(x, yy + 10.0), Align2::LEFT_CENTER, &status_el, 11.0, freg(), t.text3.c());
            if show_reset {
                let rb = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - reset_w, yy), egui::vec2(reset_w, 22.0));
                if pill_button(ui, "set_reduce_motion_auto", rb, "Seguir o Windows", None, PillStyle::Normal, true, &t) {
                    self.set_reduce_motion(None);
                }
            }
        }

        // ================================================== 3. Biblioteca e escala
        if in_view(cards[2]) {
            let c = cards[2];
            let x = c.left() + CARD_PAD;
            let mut yy = c.top() + CARD_PAD;
            draw_text(&clip, Pos2::new(x, yy + TITLE_H / 2.0), Align2::LEFT_CENTER, "Biblioteca e escala", 14.0, fsemi(), t.text.c());
            yy += TITLE_H + GAP;

            self.label_value(&clip, x, yy, inner_w, "Escala da lista", &format!("{:.0}%", self.list_scale * 100.0), &t);
            let k = ((self.list_scale - 0.85) / 0.75).clamp(0.0, 1.0);
            let sr = Rect::from_min_size(Pos2::new(x, yy + ROW + 4.0), egui::vec2(inner_w, SLH));
            if let Some(v) = slider_h(ui, "set_scale", sr, k, &t, true, true) {
                self.set_list_scale(0.85 + v * 0.75);
            }
            yy += ROW + 4.0 + SLH + 10.0;

            let lo = 220.0f32;
            let max_w = self.clamp_sidebar(9999.0).max(lo + 1.0);
            let k = ((self.sidebar_width - lo) / (max_w - lo)).clamp(0.0, 1.0);
            self.label_value(&clip, x, yy, inner_w, "Largura da coluna", &format!("{:.0} px", self.sidebar_width), &t);
            let sr = Rect::from_min_size(Pos2::new(x, yy + ROW + 4.0), egui::vec2(inner_w, SLH));
            if let Some(v) = slider_h(ui, "set_width", sr, k, &t, true, true) {
                self.set_sidebar_width(lo + v * (max_w - lo));
            }
            yy += ROW + 4.0 + SLH + 14.0;

            let b_add = Rect::from_min_size(Pos2::new(x, yy), egui::vec2(116.0, 32.0));
            let b_dir = Rect::from_min_size(Pos2::new(b_add.right() + 8.0, yy), egui::vec2(100.0, 32.0));
            let b_clr = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - 100.0, yy), egui::vec2(100.0, 32.0));
            if view.intersects(b_add) && pill_button(ui, "set_add", b_add, "Adicionar", Some("plus"), PillStyle::Primary, true, &t) {
                self.add_paths_dialog();
            }
            if view.intersects(b_dir) && pill_button(ui, "set_dir", b_dir, "Pasta", Some("folder"), PillStyle::Normal, true, &t) {
                self.add_folder_dialog();
            }
            if view.intersects(b_clr) && pill_button(ui, "set_clear", b_clr, "Limpar", Some("trash"), PillStyle::Danger, !self.tracks.is_empty(), &t) {
                self.modal = Some(Modal::ClearLibrary);
                self.modal_focus = false;
            }
        }

        // ================================================== 4. Equalizador
        if in_view(cards[3]) {
            let c = cards[3];
            let x = c.left() + CARD_PAD;
            let top = c.top() + CARD_PAD;
            draw_text(&clip, Pos2::new(x, top + 13.0), Align2::LEFT_CENTER, "Equalizador (5 bandas)", 14.0, fsemi(), t.text.c());
            let zero = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - 64.0, top), egui::vec2(64.0, 26.0));
            if pill_button(ui, "set_eq_zero", zero, "Zerar", None, PillStyle::Normal, true, &t) {
                self.on_eq_changed("flat", audio::preset_gains("flat"));
            }
            let bank = Rect::from_min_size(Pos2::new(x, top + 26.0 + GAP), egui::vec2(inner_w, crate::ui::dock::EQ_BANK_H));
            if let Some((preset, gains)) = self.draw_eq_bank(ui, bank, &t) {
                self.on_eq_changed(preset, gains);
            }
        }

        // ================================================== 5. Sobre
        if in_view(cards[4]) {
            let c = cards[4];
            let x = c.left() + CARD_PAD;
            let mut yy = c.top() + CARD_PAD;
            draw_text(&clip, Pos2::new(x, yy + TITLE_H / 2.0), Align2::LEFT_CENTER, "Sobre", 14.0, fsemi(), t.text.c());
            yy += TITLE_H + GAP;
            draw_text(&clip, Pos2::new(x, yy + SEG_H / 2.0), Align2::LEFT_CENTER, "Ao fechar a janela", 12.5, freg(), t.text2.c());
            let seg = Rect::from_min_size(Pos2::new(c.right() - CARD_PAD - 172.0, yy), egui::vec2(172.0, SEG_H));
            let sel = if self.close_to_tray { 0 } else { 1 };
            if let Some(idx) = segmented(ui, "set_close", seg, &["Bandeja", "Sair"], sel, &t) {
                self.set_close_to_tray(idx == 0);
            }
            yy += SEG_H + GAP;
            clip.galley(Pos2::new(x, yy), about_job.clone(), t.text3.c());
        }

        // Restore the popup clip so the scrollbar and header close button can
        // use the full panel area again.
        ui.set_clip_rect(prev_clip);

        // scrollbar (above the fade of content, inside view)
        crate::ui::paint_scrollbar(&p, view, off, view.height(), total_h, &t, ui.rect_contains_pointer(view));

        // ---- close button drawn last so it sits above any scrolled content
        let close_r = Rect::from_center_size(Pos2::new(rect.right() - 24.0 - 14.0, header.center().y), egui::vec2(30.0, 30.0));
        if crate::widgets::icon_button(ui, "settings_close", close_r, "close", 15.0, "Fechar (Esc)", false, false, true, &t) {
            self.settings_open = false;
            return;
        }

        if blocker_clicked_outside(ui, &blocker, &[rect]) {
            self.settings_open = false;
        }
    }

    fn label_value(&self, p: &egui::Painter, x: f32, y: f32, w: f32, label: &str, value: &str, t: &crate::theme::Theme) {
        draw_text(p, Pos2::new(x, y + ROW / 2.0), Align2::LEFT_CENTER, label, 12.5, freg(), t.text2.c());
        draw_text(p, Pos2::new(x + w, y + ROW / 2.0), Align2::RIGHT_CENTER, value, 12.5, fsemi(), t.accent.c());
    }
}

/// True when the full-screen blocker was clicked outside the floating panel.
fn blocker_clicked_outside(ui: &Ui, blocker: &egui::Response, rects: &[Rect]) -> bool {
    if !blocker.clicked() {
        return false;
    }
    match ui.input(|i| i.pointer.interact_pos()) {
        Some(pos) => !rects.iter().any(|r| r.contains(pos)),
        None => true,
    }
}
