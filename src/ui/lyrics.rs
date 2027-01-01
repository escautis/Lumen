//! Lyrics panel: synchronized (.lrc) lines with click-to-seek and auto-scroll,
//! plain lyrics with proportional scrolling, the empty state and a bottom fade.
//! Also used as a floating panel over the workspace on narrow windows.

use eframe::egui::{self, text::LayoutJob, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Ui};

use crate::backdrop::gradient_rect;
use crate::icons::paint_icon;
use crate::theme::Rgba;
use crate::widgets::{draw_text, elide, freg, fsemi, icon_button, paint_glass, GlassOpts};
use crate::App;

const HEAD_H: f32 = 57.0;
const PAD_X: f32 = 17.0;
const PAD_TOP: f32 = 13.0;
const PAD_BOTTOM: f32 = 22.0;
const LINE_PAD: f32 = 10.0;
const FADE_H: f32 = 43.0;
/// Height of the compact lyrics strip shown at the bottom of narrow layouts.
pub const LYRICS_STRIP_H: f32 = 64.0;

fn centered_galley(p: &egui::Painter, text: &str, size: f32, fam: egui::FontFamily, color: egui::Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let job = LayoutJob::simple(text.to_string(), FontId::new(size, fam), color, width.max(40.0));
    p.layout_job(job)
}

impl App {
    pub fn draw_lyrics(&mut self, ui: &mut Ui, rect: Rect, floating: bool) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        if floating {
            // elevated floating panel shadow
            for (spread, av) in [(28.0f32, 70u8), (14.0, 90), (5.0, 80)] {
                let r2 = Rect::from_min_max(
                    Pos2::new(rect.left() - spread * 0.25, rect.top() + 6.0),
                    Pos2::new(rect.right() + spread * 0.25, rect.bottom() + spread * 0.55),
                );
                p.rect_filled(r2, CornerRadius::same(26), Color32::from_black_alpha(av));
            }
            paint_glass(self, &p, rect, 18.0, &GlassOpts { shadow: false, ..Default::default() });
            p.rect_filled(rect.shrink(1.0), CornerRadius::same(17), t.surface.with_a(if t.dark { 235 } else { 242 }).c());
        } else {
            paint_glass(self, &p, rect, 18.0, &GlassOpts::default());
        }
        if rect.width() < 120.0 || rect.height() < 90.0 {
            return;
        }

        // ---- header (57px): title + collapse/close
        let head = Rect::from_min_size(Pos2::new(rect.left() + PAD_X, rect.top()), egui::vec2(rect.width() - 2.0 * PAD_X, HEAD_H));
        draw_text(&p, Pos2::new(head.left(), head.center().y), Align2::LEFT_CENTER, "Letra", 14.0, fsemi(), t.text.c());
        let close_r = Rect::from_center_size(Pos2::new(head.right() - 14.0, head.center().y), egui::vec2(28.0, 28.0));
        let close_icon = if floating { "min" } else { "close" };
        let close_tip = if floating { "Recolher para a tira" } else { "Fechar painel de letras" };
        if icon_button(ui, "lyrics_close", close_r, close_icon, 14.0, close_tip, false, false, true, &t) {
            if floating {
                self.lyrics_expanded = false;
            } else {
                self.set_lyrics_visible(false);
            }
        }
        let line_y = rect.top() + HEAD_H;
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), line_y), egui::vec2(rect.width(), 1.0)), 0.0, t.border.with_a(200).c());

        // ---- scroll viewport (below the header)
        let area = Rect::from_min_max(Pos2::new(rect.left(), line_y + 1.0), rect.max);
        if area.height() < 40.0 {
            return;
        }
        let base_size = (self.window_rect.width() * 0.0105).clamp(13.0, 16.0);

        let Some(lyrics) = self.lyrics.clone() else {
            self.draw_empty_lyrics(&p, area, &t);
            self.draw_fade(&p, rect, &t);
            return;
        };
        let pos_s = self.audio.position_ms() as f64 / 1000.0;

        if lyrics.synced && !lyrics.lines.is_empty() {
            self.draw_synced(ui, area, &lyrics.lines, pos_s, base_size, &t);
        } else if !lyrics.plain.trim().is_empty() {
            self.draw_plain(ui, area, &lyrics.plain, pos_s, base_size, &t);
        } else {
            self.draw_empty_lyrics(&p, area, &t);
        }
        self.draw_fade(&p, rect, &t);
    }

    /// Compact bottom strip for narrow layouts: previous / current / next line.
    /// Clicking it or its expand button opens the floating lyrics panel.
    pub fn draw_lyrics_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        if rect.width() < 140.0 || rect.height() < 36.0 {
            return;
        }
        paint_glass(self, &p, rect, 14.0, &GlassOpts::default());

        // resolve the three visible lines before any mutable interaction
        let mut prev: Option<String> = None;
        let mut cur: Option<String> = None;
        let mut next: Option<String> = None;
        let mut lyric_cur = false;
        let pos_s = self.audio.position_ms() as f64 / 1000.0;
        if let Some(lyrics) = self.lyrics.as_ref() {
            if lyrics.synced && !lyrics.lines.is_empty() {
                let lines = &lyrics.lines;
                let mut active: Option<usize> = None;
                for (i, (ts, _)) in lines.iter().enumerate() {
                    if *ts <= pos_s + 0.15 {
                        active = Some(i);
                    } else {
                        break;
                    }
                }
                match active {
                    Some(i) => {
                        prev = if i > 0 { Some(lines[i - 1].1.clone()) } else { None };
                        cur = Some(lines[i].1.clone());
                        next = lines.get(i + 1).map(|(_, s)| s.clone());
                        lyric_cur = true;
                    }
                    None => {
                        cur = Some("…".to_string());
                        next = Some(lines[0].1.clone());
                    }
                }
            } else if !lyrics.plain.trim().is_empty() {
                let lines: Vec<&str> = lyrics.plain.lines().collect();
                let dur = self.audio.duration_ms() as f64 / 1000.0;
                let frac = if dur > 0.0 { (pos_s / dur).clamp(0.0, 0.999) } else { 0.0 };
                let idx = ((frac * lines.len() as f64).floor() as usize).min(lines.len().saturating_sub(1));
                if let Some(l) = lines.get(idx) {
                    prev = if idx > 0 { Some(lines[idx - 1].to_string()) } else { None };
                    cur = Some(l.to_string());
                    next = lines.get(idx + 1).map(|s| s.to_string());
                    lyric_cur = true;
                }
            }
        }
        if cur.is_none() {
            cur = Some("Nenhuma letra encontrada".to_string());
        }
        let cur = cur.unwrap_or_default();

        // expand button on the right; the strip surface is registered first so
        // the button sits on top of it (later widgets win the pointer)
        let expand_w = 32.0f32;
        let expand_r = Rect::from_center_size(
            Pos2::new(rect.right() - 12.0 - expand_w * 0.5, rect.center().y),
            egui::vec2(expand_w, 32.0),
        );
        let strip_resp = ui.interact(rect, Id::new("lyrics_strip"), Sense::click());
        let expand_clicked = icon_button(ui, "lyrics_expand", expand_r, "expand", 15.0, "Expandir letra", false, false, true, &t);
        let over_controls = ui.input(|i| i.pointer.hover_pos().map(|hp| expand_r.contains(hp)).unwrap_or(false));
        if strip_resp.hovered() && !over_controls {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let strip_clicked = strip_resp.clicked()
            && ui
                .input(|i| i.pointer.interact_pos().map(|pos| pos.x < expand_r.left() - 2.0).unwrap_or(false));
        if expand_clicked || strip_clicked {
            self.lyrics_expanded = true;
        }

        // icon + previous / current / next lines
        let icon_c = Pos2::new(rect.left() + 22.0, rect.center().y);
        paint_icon(&p, "lyrics", Rect::from_center_size(icon_c, egui::vec2(17.0, 17.0)), t.accent.c(), 1.45);
        let tx = rect.left() + 40.0;
        let tw = (expand_r.left() - 10.0 - tx).max(40.0);
        let cy = rect.center().y;
        let step = (rect.height() * 0.27).clamp(12.0, 18.0);
        let prev_txt = elide(&p, prev.as_deref().unwrap_or(" "), 10.5, freg(), tw);
        draw_text(
            &p,
            Pos2::new(tx, cy - step),
            Align2::LEFT_CENTER,
            &prev_txt,
            10.5,
            freg(),
            t.text3.with_a(if prev.is_some() { 255 } else { 0 }).c(),
        );
        let next_txt = elide(&p, next.as_deref().unwrap_or(" "), 10.5, freg(), tw);
        draw_text(
            &p,
            Pos2::new(tx, cy + step),
            Align2::LEFT_CENTER,
            &next_txt,
            10.5,
            freg(),
            t.text3.with_a(if next.is_some() { 255 } else { 0 }).c(),
        );
        let cur_col = if lyric_cur { t.accent_strong } else { t.text3 };
        let cur_txt = elide(&p, &cur, 13.0, fsemi(), tw);
        draw_text(&p, Pos2::new(tx, cy), Align2::LEFT_CENTER, &cur_txt, 13.0, fsemi(), cur_col.c());
    }

    fn draw_fade(&self, p: &egui::Painter, rect: Rect, t: &crate::theme::Theme) {
        let a = (255.0 * self.surface_opacity).clamp(0.0, 255.0) as u8;
        let base = t.surface.with_a(a);
        let top = t.surface.with_a(0);
        let fr = Rect::from_min_max(
            Pos2::new(rect.left() + 2.0, rect.bottom() - FADE_H - 1.0),
            Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0),
        );
        let clip = p.with_clip_rect(fr.intersect(p.clip_rect()));
        gradient_rect(&clip, fr, &[(0.0, top), (1.0, base)]);
    }

    fn draw_empty_lyrics(&self, p: &egui::Painter, area: Rect, t: &crate::theme::Theme) {
        let cx = area.center().x;
        let cy = area.center().y - 54.0;
        paint_icon(p, "note", Rect::from_center_size(Pos2::new(cx, cy), egui::vec2(38.0, 38.0)), t.text3.c(), 1.5);
        let g1 = centered_galley(p, "Nenhuma letra encontrada", 14.0, fsemi(), t.text2.c(), area.width() - 50.0);
        let y1 = cy + 32.0;
        p.galley(Pos2::new(cx - g1.size().x / 2.0, y1), g1.clone(), t.text2.c());
        let hint = "Coloque um arquivo .lrc na mesma pasta da música para exibir a letra sincronizada aqui.";
        let g2 = centered_galley(p, hint, 12.0, freg(), t.text3.c(), area.width() - 64.0);
        p.galley(Pos2::new(cx - g2.size().x / 2.0, y1 + g1.size().y + 10.0), g2.clone(), t.text3.c());
    }

    fn draw_synced(&mut self, ui: &mut Ui, area: Rect, lines: &[(f64, String)], pos_s: f64, size: f32, t: &crate::theme::Theme) {
        let p = ui.painter().clone();
        let sid = Id::new("lyrics_scroll");
        let max_w = (area.width() - 2.0 * PAD_X - 10.0).max(40.0);
        let inner_x = area.left() + PAD_X;

        // active line: last line whose timestamp <= pos + 0.15
        let mut active = 0usize;
        for (i, (ts, _)) in lines.iter().enumerate() {
            if *ts <= pos_s + 0.15 {
                active = i;
            } else {
                break;
            }
        }
        if let Some(first) = lines.first() {
            if pos_s + 0.15 < first.0 {
                active = usize::MAX;
            }
        }

        // measure all lines (galley layout with wrapping)
        let mut heights = Vec::with_capacity(lines.len());
        let mut total_h = 0.0f32;
        let mut tops = Vec::with_capacity(lines.len());
        for (i, (_, text)) in lines.iter().enumerate() {
            let is_active = i == active;
            let fam = if is_active { fsemi() } else { freg() };
            let gal = p.layout(text.clone(), FontId::new(size, fam), t.text.c(), max_w);
            let h = gal.size().y.max(size * 1.5) + 2.0 * LINE_PAD;
            tops.push(total_h);
            heights.push(h);
            total_h += h;
        }
        let content_h = PAD_TOP + total_h + PAD_BOTTOM;
        let max_scroll = (content_h - area.height()).max(0.0);

        let now = ui.input(|i| i.time);
        let key = Id::new("lyrics_user_hold");
        let user_hold: f64 = ui.ctx().memory(|m| m.data.get_temp::<f64>(key)).unwrap_or(0.0);
        let mut scroll = crate::ui::scroll_get(ui.ctx(), sid);
        let auto_target = if active == usize::MAX || active >= tops.len() {
            0.0
        } else {
            (PAD_TOP + tops[active] + heights[active] * 0.5 - area.height() * 0.40).clamp(0.0, max_scroll)
        };
        // wheel input
        let inside = ui.input(|i| i.pointer.hover_pos().map(|hp| area.contains(hp)).unwrap_or(false));
        let dy = ui.input(|i| {
            let s = i.smooth_scroll_delta.y;
            if s.abs() > 0.0 { s } else { i.raw_scroll_delta.y }
        });
        if inside && dy.abs() > 0.0 && max_scroll > 0.0 {
            scroll = (scroll - dy).clamp(0.0, max_scroll);
            ui.ctx().memory_mut(|m| m.data.insert_temp(key, now + 3.0));
        } else if now > user_hold {
            let k = 0.16;
            scroll += (auto_target - scroll) * k;
            if (auto_target - scroll).abs() < 0.4 {
                scroll = auto_target;
            }
            if active == usize::MAX {
                scroll = 0.0;
            }
        }
        scroll = scroll.clamp(0.0, max_scroll);
        crate::ui::scroll_set(ui.ctx(), sid, scroll);

        // paint visible lines and hit test them
        let clip_p = p.with_clip_rect(area.intersect(p.clip_rect()));
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let mut seek_to: Option<f64> = None;
        let overlay_open = self.menu.is_some()
            || self.modal.is_some()
            || self.eq_popup
            || self.accent_picker
            || self.settings_open
            || self.shortcuts_open;
        let inactive_col = if t.dark { Rgba::rgb(156, 155, 162) } else { t.text3 };
        for (i, (ts, text)) in lines.iter().enumerate() {
            let y0 = area.top() + PAD_TOP + tops[i] - scroll;
            let h = heights[i];
            if y0 + h < area.top() - 4.0 || y0 > area.bottom() + 4.0 {
                continue;
            }
            let is_active = i == active;
            let fam = if is_active { fsemi() } else { freg() };
            let row = Rect::from_min_size(Pos2::new(inner_x, y0), egui::vec2(max_w, h));
            let hovered = !overlay_open && hover_pos.map(|hp| row.contains(hp)).unwrap_or(false);
            let color = if is_active {
                t.accent_strong.c()
            } else if hovered {
                t.text.c()
            } else {
                inactive_col.c()
            };
            let job = LayoutJob::simple(text.clone(), FontId::new(size, fam), color, max_w);
            let gal = clip_p.layout_job(job);
            let gy = y0 + (h - gal.size().y) / 2.0;
            clip_p.galley(Pos2::new(inner_x, gy), gal, color);
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if ui.input(|i| i.pointer.primary_clicked()) {
                    seek_to = Some(*ts);
                }
            }
        }

        // slim scrollbar
        if max_scroll > 0.0 {
            let sb_h = (area.height() - FADE_H).max(20.0);
            let thumb_h = (sb_h * area.height() / content_h).clamp(24.0, sb_h);
            let ty = area.top() + (sb_h - thumb_h) * (scroll / max_scroll).clamp(0.0, 1.0);
            let bar = Rect::from_min_size(Pos2::new(area.right() - 8.0, ty), egui::vec2(4.0, thumb_h));
            p.rect_filled(bar, CornerRadius::same(2), t.scroll_thumb.with_a(200).c());
        }

        if let Some(ts) = seek_to {
            if !self.current_key.is_empty() {
                let ms = (ts.max(0.0) * 1000.0).round() as u64;
                self.audio.seek_ms(ms);
                self.last_lyric_line = usize::MAX;
            }
        }
        if active != self.last_lyric_line {
            self.last_lyric_line = active;
            ui.ctx().request_repaint();
        }
    }

    fn draw_plain(&mut self, ui: &mut Ui, area: Rect, plain: &str, pos_s: f64, size: f32, t: &crate::theme::Theme) {
        let p = ui.painter().clone();
        let clip_p = p.with_clip_rect(area.intersect(p.clip_rect()));
        let sid = Id::new("lyrics_plain_scroll");
        let max_w = (area.width() - 2.0 * PAD_X - 10.0).max(40.0);
        let inner_x = area.left() + PAD_X;

        // measure
        let mut heights = Vec::new();
        let mut tops = Vec::new();
        let mut total_h = 0.0f32;
        let mut galleys = Vec::new();
        for ln in plain.lines() {
            let text = if ln.trim().is_empty() { " " } else { ln };
            let gal = p.layout(text.to_string(), FontId::new(size, freg()), t.text.c(), max_w);
            let h = gal.size().y.max(size * 1.5) + 2.0 * LINE_PAD;
            tops.push(total_h);
            heights.push(h);
            total_h += h;
            galleys.push(gal);
        }
        let content_h = PAD_TOP + total_h + PAD_BOTTOM;
        let max_scroll = (content_h - area.height()).max(0.0);
        let dur = self.audio.duration_ms() as f64 / 1000.0;
        let frac = if dur > 0.0 { (pos_s / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let target = (max_scroll * frac).clamp(0.0, max_scroll);

        let now = ui.input(|i| i.time);
        let key = Id::new("lyrics_plain_hold");
        let user_hold: f64 = ui.ctx().memory(|m| m.data.get_temp::<f64>(key)).unwrap_or(0.0);
        let mut scroll = crate::ui::scroll_get(ui.ctx(), sid);
        let inside = ui.input(|i| i.pointer.hover_pos().map(|hp| area.contains(hp)).unwrap_or(false));
        let dy = ui.input(|i| {
            let s = i.smooth_scroll_delta.y;
            if s.abs() > 0.0 { s } else { i.raw_scroll_delta.y }
        });
        if inside && dy.abs() > 0.0 && max_scroll > 0.0 {
            scroll = (scroll - dy).clamp(0.0, max_scroll);
            ui.ctx().memory_mut(|m| m.data.insert_temp(key, now + 3.5));
        } else if now > user_hold {
            scroll += (target - scroll) * 0.10;
        }
        scroll = scroll.clamp(0.0, max_scroll);
        crate::ui::scroll_set(ui.ctx(), sid, scroll);

        let col = if t.dark { Rgba::rgb(156, 155, 162) } else { t.text3 };
        for (i, gal) in galleys.iter().enumerate() {
            let y0 = area.top() + PAD_TOP + tops[i] - scroll;
            let h = heights[i];
            if y0 + h < area.top() - 4.0 || y0 > area.bottom() + 4.0 {
                continue;
            }
            let gy = y0 + (h - gal.size().y) / 2.0;
            clip_p.galley(Pos2::new(inner_x, gy), gal.clone(), col.c());
        }
        if max_scroll > 0.0 {
            let sb_h = (area.height() - FADE_H).max(20.0);
            let thumb_h = (sb_h * area.height() / content_h).clamp(24.0, sb_h);
            let ty = area.top() + (sb_h - thumb_h) * (scroll / max_scroll).clamp(0.0, 1.0);
            let bar = Rect::from_min_size(Pos2::new(area.right() - 8.0, ty), egui::vec2(4.0, thumb_h));
            p.rect_filled(bar, CornerRadius::same(2), t.scroll_thumb.with_a(200).c());
        }
    }
}
