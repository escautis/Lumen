//! Full-width player bar: track info, transport, gradient progress track,
//! lyrics / EQ / volume tools, plus the reusable 5-band equalizer bank.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::audio::{self, PlayState, EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EQ_PRESETS};
use crate::backdrop::gradient_rect;
use crate::icons::paint_icon;
use crate::theme::{black, white, Rgba};
use crate::widgets::{
    draw_text, elide, freg, fsemi, fmt_time, icon_button, paint_cover, paint_disc_cover, plain_icon_button, slider_h,
    slider_v, text_width,
};
use super::waves;
use crate::{App, Menu};

pub const EQ_CHIPS_H: f32 = 96.0;
pub const EQ_SLIDERS_H: f32 = 160.0;
pub const EQ_BANK_H: f32 = EQ_CHIPS_H + 12.0 + EQ_SLIDERS_H;

/// Three-column grid with fractional widths and minimum widths.
fn grid3(avail: f32, fr: [f32; 3], mins: [f32; 3], gap: f32) -> [f32; 3] {
    let a = (avail - 2.0 * gap).max(0.0);
    let mut w = [0.0f32; 3];
    let mut fixed = [false; 3];
    let mut remaining = a;
    let mut fr_sum: f32 = fr[0] + fr[1] + fr[2];
    for _ in 0..4 {
        for i in 0..3 {
            if !fixed[i] {
                w[i] = if fr_sum > 0.0 { remaining * fr[i] / fr_sum } else { 0.0 };
            }
        }
        let mut changed = false;
        for i in 0..3 {
            if !fixed[i] && w[i] < mins[i] {
                fixed[i] = true;
                w[i] = mins[i];
                remaining -= mins[i];
                fr_sum -= fr[i];
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for v in w.iter_mut() {
        if *v < 0.0 {
            *v = 0.0;
        }
    }
    w
}

impl App {
    pub fn draw_dock(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let full = self.window_rect;
        let compact = full.width() <= crate::ui::COMPACT_W;
        let narrow = !compact && full.width() <= crate::ui::NARROW_W;

        // ---- background: near-opaque bar (frosted photo when active)
        if self.backdrop.has_glass_photo() {
            self.backdrop.paint_frosted(&p, full, rect);
        }
        p.rect_filled(rect, 0.0, t.bar_bg.with_a(245).c());
        let line = if t.dark { white(19) } else { black(16) };
        p.rect_filled(Rect::from_min_size(rect.min, egui::vec2(rect.width(), 1.0)), 0.0, line.c());

        let (pad_x, pad_y) = if compact { (12.0, 9.0) } else { (21.0, 11.0) };
        let inner = Rect::from_min_max(
            Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
            Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
        );
        if inner.width() < 200.0 || inner.height() < 28.0 {
            return;
        }
        let cy = inner.center().y;

        // ---- columns
        let gap = if compact { 10.0 } else { 18.0 };
        let (left_r, center_r, right_r) = if compact {
            let progress_w = (full.width() * 0.52).min(235.0);
            let tr_w = progress_w.max(123.0).min(inner.width() - 60.0);
            let lw = (inner.width() - tr_w - gap).max(40.0);
            (
                Rect::from_min_size(inner.min, egui::vec2(lw, inner.height())),
                Rect::from_min_size(Pos2::new(inner.right() - tr_w, inner.top()), egui::vec2(tr_w, inner.height())),
                Rect::NOTHING,
            )
        } else {
            let (fr, mins) = if narrow {
                ([1.0, 1.25, 0.65], [190.0, 320.0, 100.0])
            } else {
                ([1.0, 1.18, 1.0], [215.0, 360.0, 245.0])
            };
            let w = grid3(inner.width(), fr, mins, gap);
            let l = Rect::from_min_size(inner.min, egui::vec2(w[0], inner.height()));
            let c = Rect::from_min_size(Pos2::new(l.right() + gap, inner.top()), egui::vec2(w[1], inner.height()));
            let r = Rect::from_min_size(Pos2::new(c.right() + gap, inner.top()), egui::vec2(w[2], inner.height()));
            (l, c, r)
        };

        // ---------------------------------------------------- left: track info
        let current = self.index.get(&self.current_key).copied();
        let tr = current.map(|i| self.tracks[i].clone());
        let (title, artist) = match &tr {
            Some(tr) => (tr.title.clone(), tr.display_artist()),
            None => ("Nada tocando".to_string(), "Fedra Music".to_string()),
        };
        let cover_s = if compact { 43.0 } else { 49.0 };
        let cov = Rect::from_min_size(Pos2::new(left_r.left(), cy - cover_s / 2.0), egui::vec2(cover_s, cover_s));
        let tex = tr.as_ref().and_then(|tr| self.covers.get(&tr.path, 128));
        paint_cover(&p, cov, 10.0, tex.as_ref(), self.default_cover.as_ref(), &t);
        let cov_border = if t.dark { white(26) } else { black(26) };
        p.rect_stroke(cov.shrink(0.5), CornerRadius::same(10), Stroke::new(1.0, cov_border.c()), StrokeKind::Inside);

        // favorite button hugs the track copy (hidden on compact); plain heart
        let tx = cov.right() + if compact { 9.0 } else { 12.0 };
        let title_s = 12.0;
        let art_s = 10.5;
        let mode_s = 10.5;
        let lh1 = title_s * 1.35;
        let lh2 = art_s * 1.35;
        let lh3 = mode_s * 1.35;
        let like_w = 32.0f32.min(left_r.height());
        let copy_max = if compact {
            (left_r.right() - tx).max(20.0)
        } else {
            (left_r.right() - tx - like_w - 10.0).max(20.0)
        };
        let natural_w = text_width(&p, &title, title_s, fsemi())
            .max(text_width(&p, &artist, art_s, freg()))
            .max(52.0);
        let tw = natural_w.min(copy_max);
        let like_r = if compact {
            None
        } else {
            let cx = (tx + tw + 10.0 + like_w / 2.0).min(left_r.right() - like_w / 2.0);
            let r = Rect::from_center_size(Pos2::new(cx, cy), egui::vec2(like_w, like_w));
            let is_fav = !self.current_key.is_empty() && self.fav_keys.contains(&self.current_key);
            if plain_icon_button(
                ui,
                "dock_fav",
                r,
                if is_fav { "heart_fill" } else { "heart" },
                18.0,
                if is_fav { "Remover das favoritas" } else { "Favoritar música" },
                if is_fav { Some(t.accent_strong) } else { None },
                tr.is_some(),
                &t,
            ) {
                self.toggle_current_favorite();
            }
            Some(r)
        };
        let _ = like_r;

        let block_h = lh1 + 4.0 + lh2 + 5.0 + lh3;
        let top = cy - block_h / 2.0;
        let t_txt = elide(&p, &title, title_s, fsemi(), tw);
        draw_text(&p, Pos2::new(tx, top + lh1 / 2.0), Align2::LEFT_CENTER, &t_txt, title_s, fsemi(), t.text.c());
        let art_col = if t.dark { Rgba::rgb(133, 132, 139) } else { t.text3 };
        let a_txt = elide(&p, &artist, art_s, freg(), tw);
        draw_text(&p, Pos2::new(tx, top + lh1 + 4.0 + lh2 / 2.0), Align2::LEFT_CENTER, &a_txt, art_s, freg(), art_col.c());
        let off_y = top + lh1 + 4.0 + lh2 + 5.0 + lh3 / 2.0;
        paint_icon(&p, "offline", Rect::from_center_size(Pos2::new(tx + 6.0, off_y), egui::vec2(12.0, 12.0)), t.text3.c(), 1.7);
        draw_text(&p, Pos2::new(tx + 17.0, off_y), Align2::LEFT_CENTER, "Offline", mode_s, freg(), t.text3.c());

        // ---------------------------------------------------- center: transport
        let has_tracks = !self.tracks.is_empty();
        let play_enabled = has_tracks;
        let ccenter = center_r.center().x;
        let play_s = if compact { 43.0 } else { 48.0 };
        let row_gap = if compact { 9.0 } else { (full.width() * 0.0165).clamp(11.0, 26.0) };
        let btn_s = 31.0f32;
        let btn_cy = if compact {
            // transport block right-aligned: buttons on top, progress below
            center_r.top() + play_s / 2.0
        } else {
            let block_h = play_s + 7.0 + 14.0;
            center_r.center().y - block_h / 2.0 + play_s / 2.0
        };
        let play_cx = if compact {
            center_r.right() - row_gap - btn_s - row_gap - btn_s - row_gap - play_s / 2.0
        } else {
            ccenter
        };
        let play_r = Rect::from_center_size(Pos2::new(play_cx, btn_cy), egui::vec2(play_s, play_s));
        let prev_r = Rect::from_center_size(Pos2::new(play_r.left() - row_gap - btn_s / 2.0, btn_cy), egui::vec2(btn_s, btn_s));
        let next_r = Rect::from_center_size(Pos2::new(play_r.right() + row_gap + btn_s / 2.0, btn_cy), egui::vec2(btn_s, btn_s));
        let shuffle_r = Rect::from_center_size(Pos2::new(prev_r.left() - row_gap - btn_s / 2.0, btn_cy), egui::vec2(btn_s, btn_s));
        let repeat_r = Rect::from_center_size(Pos2::new(next_r.right() + row_gap + btn_s / 2.0, btn_cy), egui::vec2(btn_s, btn_s));

        if !compact {
            if icon_button(ui, "dock_shuffle", shuffle_r, "shuffle", 18.0, "Modo aleatório (S)", self.shuffle, false, has_tracks, &t) {
                self.toggle_shuffle();
            }
            let rep_active = self.repeat != "off";
            let rep_icon = if self.repeat == "one" { "repeat_one" } else { "repeat" };
            let rep_tip = match self.repeat.as_str() {
                "all" => "Repetir: todas",
                "one" => "Repetir: uma faixa",
                _ => "Repetir: desligado",
            };
            if icon_button(ui, "dock_repeat", repeat_r, rep_icon, 18.0, rep_tip, rep_active, false, has_tracks, &t) {
                self.cycle_repeat();
            }
        }
        if icon_button(ui, "dock_prev", prev_r, "prev", 19.0, "Faixa anterior", false, false, has_tracks, &t) {
            let ctx = ui.ctx().clone();
            self.prev_track(&ctx);
        }
        if icon_button(ui, "dock_next", next_r, "next", 19.0, "Próxima faixa", false, false, has_tracks, &t) {
            let ctx = ui.ctx().clone();
            self.next_track(&ctx, false);
        }

        // ---- play core: circular art + play/pause badge
        {
            let resp = ui.interact(play_r, Id::new("dock_play"), if play_enabled { Sense::click() } else { Sense::hover() });
            let st = self.audio.state();
            let playing = st == PlayState::Playing;
            let hovered = play_enabled && resp.hovered();
            let pressed = resp.is_pointer_button_down_on();
            let scale = if pressed { 0.94 } else if hovered { 1.045 } else { 1.0 };
            let r = Rect::from_center_size(play_r.center(), play_r.size() * scale);
            let center = r.center();
            let rad = r.width() / 2.0;
            // soft drop shadow
            p.circle_filled(center + egui::vec2(0.0, 3.0), rad + 1.0, Color32::from_black_alpha(if t.dark { 80 } else { 40 }));
            let mut bg = t.play_bg;
            if !play_enabled {
                bg = bg.with_a(120);
            } else if hovered {
                bg = if t.dark { Rgba::rgb(36, 33, 41) } else { t.surface_hover };
            }
            p.circle_filled(center, rad, bg.c());
            let border = if !play_enabled {
                t.border_strong.with_a(120)
            } else if hovered {
                t.accent_strong
            } else if t.dark {
                white(166)
            } else {
                black(70)
            };
            p.circle_stroke(center, rad - 0.5, Stroke::new(1.0, border.c()));
            // art inside the disc (reference: 35px image in a 48px core)
            let art_r = rad * (35.0 / 48.0);
            let art_tex = tex.as_ref().or(self.default_cover.as_ref());
            let tint = if play_enabled { 237u8 } else { 120u8 };
            paint_disc_cover_tint(&p, center, art_r, art_tex, Rgba::rgb(0, 0, 0), tint);
            // state badge (right:-2, bottom:-1, 19px + 2px ring)
            let badge_r = 9.5;
            let badge_c = Pos2::new(r.right() - 9.5, r.bottom() - 10.0);
            p.circle_filled(badge_c, badge_r + 2.0, t.window_bg.c());
            p.circle_filled(badge_c, badge_r, Rgba::rgb(240, 238, 244).c());
            let gcol = Rgba::rgb(17, 17, 20).c();
            let gicon = if playing { "pause" } else { "play" };
            let gr = Rect::from_center_size(badge_c + egui::vec2(if playing { 0.0 } else { 0.6 }, 0.0), egui::vec2(9.0, 9.0));
            paint_icon(&p, gicon, gr, gcol, 1.2);
            if play_enabled && hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if play_enabled && resp.clicked() {
                let ctx = ui.ctx().clone();
                self.toggle_play(&ctx);
            }
        }

        // ---- seek row
        let dur_ms = self.audio.duration_ms();
        let pos_ms = self.audio.position_ms();
        let dur_s = if dur_ms > 0 { dur_ms as f64 / 1000.0 } else { 0.0 };
        let seek_val = if self.seeking {
            ui.ctx().memory(|m| m.data.get_temp::<f32>(Id::new("seek_drag_val"))).unwrap_or(0.0)
        } else if dur_ms > 0 {
            (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pos_txt = fmt_time((seek_val * dur_s as f32) as f64);
        let dur_txt = fmt_time(dur_s);
        let seek_enabled = dur_ms > 0 && !self.current_key.is_empty();
        let (tw, tgap, fs) = if compact { (28.0, 6.0, 9.0) } else { (34.0, 9.0, 10.0) };
        let prog_w = if compact {
            (full.width() * 0.52).min(235.0).min(center_r.width())
        } else {
            center_r.width().min(545.0)
        };
        let seek_cy = if compact {
            (btn_cy + play_s / 2.0 + 7.0 + 7.0).min(center_r.bottom() - 8.0)
        } else {
            (btn_cy + play_s / 2.0 + 7.0 + 7.0).min(center_r.bottom() - 8.0)
        };
        let prog_r = if compact {
            Rect::from_min_size(Pos2::new(center_r.right() - prog_w, seek_cy - 9.0), egui::vec2(prog_w, 18.0))
        } else {
            Rect::from_min_size(Pos2::new(ccenter - prog_w / 2.0, seek_cy - 9.0), egui::vec2(prog_w, 18.0))
        };
        let pos_c = Pos2::new(prog_r.left() + tw / 2.0, seek_cy);
        let dur_c = Pos2::new(prog_r.right() - tw / 2.0, seek_cy);
        draw_text(&p, pos_c, Align2::CENTER_CENTER, &pos_txt, fs, freg(), t.text_dim.c());
        draw_text(&p, dur_c, Align2::CENTER_CENTER, &dur_txt, fs, freg(), t.text_dim.c());
        let slider_r = Rect::from_min_max(
            Pos2::new(prog_r.left() + tw + tgap, seek_cy - 9.0),
            Pos2::new(prog_r.right() - tw - tgap, seek_cy + 9.0),
        );
        if slider_r.width() > 20.0 {
            // liquid line spectrum along the seek track: bass on the left,
            // treble on the right, mirrored around the progress line. Painted
            // first so the track and thumb of slider_h stay on top.
            if seek_enabled && self.analyzer.level > 0.001 {
                let pal = waves::wave_colors(self, tr.as_ref(), &t);
                let animate = !self.reduce_motion_active();
                let now = ui.input(|i| i.time) as f32;
                let wave_r = Rect::from_min_max(
                    Pos2::new(slider_r.left() + 7.0, slider_r.top()),
                    Pos2::new(slider_r.right() - 7.0, slider_r.bottom()),
                );
                waves::paint_line_wave(
                    &p,
                    wave_r,
                    &self.analyzer,
                    &pal,
                    !t.dark,
                    if animate { now } else { 0.0 },
                    animate,
                );
            }
            let r = slider_h(ui, "dock_seek", slider_r, seek_val, &t, seek_enabled, true);
            if let Some(v) = r {
                self.seeking = true;
                ui.ctx().memory_mut(|m| m.data.insert_temp(Id::new("seek_drag_val"), v));
            } else if self.seeking {
                self.seeking = false;
                let v = ui.ctx().memory(|m| m.data.get_temp::<f32>(Id::new("seek_drag_val"))).unwrap_or(0.0);
                self.seek_to_ratio(v);
            }
        }

        // ---------------------------------------------------- right: tools
        if !compact {
            let btn = 32.0f32;
            let gap_t = 7.0;
            let mut bx = right_r.right();
            let mut tool = |id: &'static str, icon: &str, tip: &str, active: bool, ui: &mut Ui, bx: &mut f32| -> bool {
                let r = Rect::from_center_size(Pos2::new(*bx - btn / 2.0, cy), egui::vec2(btn, btn));
                *bx -= btn + gap_t;
                icon_button(ui, id, r, icon, 19.0, tip, active, active, true, &t)
            };
            let show_extra = !narrow;
            let zen_active = self.zen_mode;
            let zen = if show_extra {
                tool("dock_zen", "expand", "Modo focado (capa e letras)", zen_active, ui, &mut bx)
            } else {
                bx -= btn + gap_t;
                false
            };
            let scale_active = matches!(self.menu, Some(Menu::Scale));
            let scale_center = Pos2::new(bx - btn / 2.0, cy);
            let scale = if show_extra {
                tool("dock_scale", "scale", "Escala da lista", scale_active, ui, &mut bx)
            } else {
                bx -= btn + gap_t;
                false
            };
            // volume slider fills what remains (clamped 54..92)
            let want_vol = (full.width() * 0.06).clamp(54.0, 92.0);
            let vol_w = want_vol.min((bx - right_r.left() - gap_t).max(40.0));
            let vol_r = Rect::from_center_size(Pos2::new(bx - vol_w / 2.0, cy), egui::vec2(vol_w, 18.0));
            bx -= vol_w + gap_t;
            let vol_val = if self.muted { 0.0 } else { self.volume };
            if let Some(v) = slider_h(ui, "dock_vol", vol_r, vol_val, &t, true, true) {
                self.set_volume(v, true);
            }
            let mute_icon = if self.muted || self.volume <= 0.001 { "volume_off" } else { "volume" };
            let mute = tool("dock_mute", mute_icon, "Silenciar / ativar som (M)", self.muted, ui, &mut bx);
            let eq = tool("dock_eq", "sliders", "Equalizador (E)", self.eq_popup, ui, &mut bx);
            let lyrics = tool("dock_lyrics", "note", "Mostrar / ocultar letras (L)", self.show_lyrics, ui, &mut bx);

            if mute {
                self.toggle_mute();
            }
            if eq {
                self.eq_popup = !self.eq_popup;
                if self.eq_popup {
                    self.settings_open = false;
                }
            }
            if lyrics {
                let v = !self.show_lyrics;
                self.set_lyrics_visible(v);
            }
            if scale {
                if matches!(self.menu, Some(Menu::Scale)) {
                    self.menu = None;
                } else {
                    let anchor = Rect::from_center_size(scale_center, egui::vec2(btn, btn));
                    ui.ctx().memory_mut(|m| {
                        m.data.insert_temp(Id::new("anchor_scale"), anchor);
                        m.data.insert_temp(Id::new("scale_from_dock"), true);
                    });
                    self.menu = Some(Menu::Scale);
                }
            }
            if zen {
                self.toggle_zen_mode();
            }
        }
    }

    /// 3x3 preset chips + 5 vertical band sliders. Returns a change when the
    /// user picks a preset or moves a band.
    pub fn draw_eq_bank(&mut self, ui: &mut Ui, rect: Rect, t: &crate::theme::Theme) -> Option<(&'static str, [f32; 5])> {
        if rect.width() < 100.0 {
            return None;
        }
        let p = ui.painter().clone();
        let active_preset = self.eq_preset.as_str();
        let chip_gap = 6.0;
        let chip_h = 28.0;
        let chip_w = (rect.width() - 2.0 * chip_gap) / 3.0;
        let mut result: Option<(&'static str, [f32; 5])> = None;

        // ---- preset chips
        for (idx, (key, label, _)) in EQ_PRESETS.iter().enumerate() {
            let col = idx % 3;
            let row = idx / 3;
            let r = Rect::from_min_size(
                Pos2::new(rect.left() + col as f32 * (chip_w + chip_gap), rect.top() + row as f32 * (chip_h + chip_gap)),
                egui::vec2(chip_w, chip_h),
            );
            let resp = ui.interact(r, Id::new(("eq_chip", idx)), Sense::click());
            let active = *key == active_preset;
            let hovered = resp.hovered();
            let cr = CornerRadius::same((chip_h * 0.5).round() as u8);
            if active {
                let topc = t.accent.mix(t.accent_hi, 0.4);
                gradient_rect(&p, r.shrink(0.5), &[(0.0, topc), (1.0, t.accent)]);
            } else {
                let base = if hovered { t.surface_alt.mix(if t.dark { white(255) } else { black(255) }, 0.06) } else { t.surface_alt };
                p.rect_filled(r.shrink(0.5), cr, base.with_a(210).c());
                p.rect_stroke(r.shrink(0.5), cr, Stroke::new(1.0, t.border.with_a(220).c()), StrokeKind::Inside);
            }
            let fg = if active { t.on_accent } else if hovered { t.text } else { t.text2 };
            let lbl = elide(&p, label, 11.5, fsemi(), chip_w - 10.0);
            draw_text(&p, r.center(), Align2::CENTER_CENTER, &lbl, 11.5, fsemi(), fg.c());
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if *key == "custom" {
                    result = Some(("custom", self.eq_gains));
                } else {
                    result = Some((*key, audio::preset_gains(key)));
                }
            }
        }

        // ---- band sliders
        let sliders_top = rect.top() + EQ_CHIPS_H + 12.0;
        let sliders = Rect::from_min_size(Pos2::new(rect.left(), sliders_top), egui::vec2(rect.width(), EQ_SLIDERS_H));
        let band_w = 48.0f32.min(rect.width() / 5.0);
        let total = band_w * 5.0;
        let sx = sliders.center().x - total / 2.0;
        let mut gains = self.eq_gains;
        let mut changed_idx: Option<usize> = None;
        for i in 0..5 {
            let br = Rect::from_min_size(Pos2::new(sx + i as f32 * band_w, sliders.top()), egui::vec2(band_w, sliders.height()));
            let db = gains[i];
            let slider_rect = Rect::from_min_max(Pos2::new(br.left() + 4.0, br.top() + 26.0), Pos2::new(br.right() - 4.0, br.bottom() - 26.0));
            let val = ((db - EQ_MIN_DB) / (EQ_MAX_DB - EQ_MIN_DB)).clamp(0.0, 1.0);
            if let Some(v) = slider_v(ui, ("eq_band", i), slider_rect, val, t, true) {
                let raw = EQ_MIN_DB + v * (EQ_MAX_DB - EQ_MIN_DB);
                let snapped = (raw * 2.0).round() / 2.0;
                gains[i] = snapped.clamp(EQ_MIN_DB, EQ_MAX_DB);
                changed_idx = Some(i);
            }
            let db_txt = if gains[i].abs() >= 0.5 { format!("{:+.0}", gains[i]) } else { "0".to_string() };
            let col = if gains[i].abs() >= 0.5 { t.accent_hi } else { t.text3 };
            draw_text(&p, Pos2::new(br.center().x, br.top() + 10.0), Align2::CENTER_CENTER, &db_txt, 10.5, fsemi(), col.c());
            draw_text(&p, Pos2::new(br.center().x, br.bottom() - 8.0), Align2::CENTER_CENTER, EQ_BAND_LABELS[i], 11.0, fsemi(), t.text2.c());
        }
        if changed_idx.is_some() {
            result = Some(("custom", gains));
        }
        result
    }
}

/// Circular art clipped to a disc with an alpha tint (used by the play core).
pub fn paint_disc_cover_tint(p: &egui::Painter, center: Pos2, radius: f32, tex: Option<&egui::TextureHandle>, bg: Rgba, alpha: u8) {
    let _ = paint_disc_cover;
    if radius <= 0.5 {
        return;
    }
    p.circle_filled(center, radius, bg.c());
    let Some(tex) = tex else { return };
    let uv = crate::backdrop::cover_uv(tex.size_vec2(), egui::vec2(radius * 2.0, radius * 2.0));
    let uc = uv.center();
    let half = uv.size() * 0.5;
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let col = Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha);
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: uc, color: col });
    let seg = 48usize;
    for i in 0..seg {
        let a = i as f32 / seg as f32 * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(center.x + c * radius, center.y + s * radius),
            uv: Pos2::new(uc.x + c * half.x, uc.y + s * half.y),
            color: col,
        });
    }
    for i in 0..seg {
        let a = 1 + i as u32;
        let b = 1 + ((i + 1) % seg) as u32;
        mesh.indices.extend_from_slice(&[0, a, b]);
    }
    p.add(egui::Shape::mesh(mesh));
}

#[allow(dead_code)]
fn unused(_: &FontId) {}
