//! Center card pages: Now Playing hero (circular artwork + spectrum) and the
//! Playlists hub.

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::audio::PlayState;
use crate::icons::paint_icon;
use crate::library;
use crate::theme::Rgba;
use crate::widgets::{
    draw_text, elide, fbold, fmt_time, freg, fsemi, icon_button, paint_cover, paint_disc_cover, paint_glass, pill_button,
    plain_icon_button, text_width, GlassOpts, PillStyle,
};
use crate::{App, Modal, View, FAVORITES_ID};

impl App {
    pub fn draw_center(&mut self, ui: &mut Ui, rect: Rect) {
        match &self.view {
            View::Playlists => self.draw_playlists_hub(ui, rect),
            _ => self.draw_hero(ui, rect),
        }
    }

    // ------------------------------------------------------------ hero
    fn draw_hero(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        paint_glass(self, &p, rect, 18.0, &GlassOpts::default());
        let full = self.window_rect;
        let short = full.height() <= crate::ui::SHORT_H;
        let compact = full.width() <= crate::ui::COMPACT_W;
        let (pt, pl, pb) = if compact {
            (13.0, 12.0, 11.0)
        } else if short {
            (12.0, 20.0, 11.0)
        } else {
            (18.0, 22.0, 17.0)
        };
        let inner = Rect::from_min_max(
            Pos2::new(rect.left() + pl, rect.top() + pt),
            Pos2::new(rect.right() - pl, rect.bottom() - pb),
        );
        if inner.width() < 80.0 || inner.height() < 130.0 {
            return;
        }

        let current = self.index.get(&self.current_key).copied();
        let tr = current.map(|i| self.tracks[i].clone());
        let playing = self.audio.state() == PlayState::Playing;
        let now = ui.input(|i| i.time) as f32;

        // meta block pinned to the bottom, artwork stage above it
        let meta_h = if short { 112.0f32 } else { 126.0f32 }.min(inner.height() * 0.44);
        let meta_w = inner.width().min(590.0);
        let meta = Rect::from_min_max(
            Pos2::new(inner.center().x - meta_w / 2.0, inner.bottom() - meta_h),
            Pos2::new(inner.center().x + meta_w / 2.0, inner.bottom()),
        );
        let stage_area = Rect::from_min_max(inner.min, Pos2::new(inner.right(), meta.top() - 8.0));
        // Reference geometry: the stage is as wide as the panel allows (up to
        // 590) even when shorter than wide; the disc is 46% of the width while
        // the spectrum orbits are percentages of the height.
        let stage_w = stage_area.width().min(590.0);
        let stage_h = stage_area.height().min(stage_w);
        if stage_w < 70.0 || stage_h < 70.0 {
            return;
        }
        let stage = Rect::from_center_size(stage_area.center(), egui::vec2(stage_w, stage_h));
        let c = stage.center();
        let k = (stage_w / 590.0).max(0.35);

        // ---- halo (breathing when playing)
        paint_halo(&p, c, stage_w, stage_h, playing, now, !t.dark);

        // ---- spectrum rings
        paint_spectrum(&p, c, stage_w, stage_h, playing, now, !t.dark);

        // ---- artwork disc
        let disc_r = stage_w * 0.46 * 0.5;
        p.circle_filled(c + egui::vec2(0.0, 8.0 * k.max(0.6)), disc_r * 1.04, Color32::from_black_alpha(150));
        p.circle_filled(c, disc_r + 7.0 * k.max(0.5), Rgba::new(5, 5, 7, 200).c());
        p.circle_filled(c, disc_r + 3.0, Rgba::new(170, 133, 255, 30).c());
        let tex = tr.as_ref().and_then(|tr| self.covers.get(&tr.path, 640));
        let tex_ref = tex.as_ref().or(self.default_cover.as_ref());
        paint_disc_cover(&p, c, disc_r, tex_ref, Rgba::rgb(0, 0, 0));
        p.circle_stroke(c, disc_r - 0.5, Stroke::new(1.0, Rgba::new(244, 239, 255, 56).c()));

        // ---- meta
        let has_track = tr.is_some();
        let (title, artist, album, kind_dur) = match &tr {
            Some(tr) => {
                let dur = if self.audio.duration_ms() > 0 { self.audio.duration_ms() as f64 / 1000.0 } else { tr.duration };
                (
                    tr.title.clone(),
                    tr.display_artist(),
                    tr.album.clone(),
                    format!("{} · {}", tr.kind(), fmt_time(dur)),
                )
            }
            None => (
                "Nada tocando".to_string(),
                "Fedra Music".to_string(),
                String::new(),
                String::new(),
            ),
        };
        let heart_w = 36.0;
        let text_w = (meta.width() - heart_w - 12.0).max(60.0);
        let title_s = (full.width() * 0.02).clamp(18.0, 22.0);
        let mut y = meta.top();
        if has_track {
            // eyebrow: accent dot + label
            let dot = Pos2::new(meta.left() + 3.0, y + 7.0);
            p.circle_filled(dot, 7.0, t.accent.with_a(46).c());
            p.circle_filled(dot, 3.0, t.accent.c());
            let eyebrow_col = if t.dark { Rgba::rgb(170, 166, 181) } else { t.text3 };
            draw_text(&p, Pos2::new(meta.left() + 15.0, y + 7.0), Align2::LEFT_CENTER, "TOCANDO AGORA", 9.0, fsemi(), eyebrow_col.c());
            y += 6.0 + 13.0 + 4.0;
        } else {
            y += 2.0;
        }
        let title_txt = elide(&p, &title, title_s, fbold(), text_w);
        draw_text(&p, Pos2::new(meta.left(), y + title_s * 0.62), Align2::LEFT_CENTER, &title_txt, title_s, fbold(), t.text.c());
        y += title_s * 1.3 + 4.0;
        let artist_col = if t.dark { Rgba::rgb(187, 185, 194) } else { t.text2 };
        let artist_txt = elide(&p, &artist, 12.0, freg(), text_w);
        draw_text(&p, Pos2::new(meta.left(), y + 8.0), Align2::LEFT_CENTER, &artist_txt, 12.0, freg(), artist_col.c());
        y += 16.0 + 4.0;
        if !album.is_empty() {
            let alb_col = if t.dark { Rgba::rgb(224, 222, 230) } else { t.text };
            let alb_txt = elide(&p, &album, 11.0, freg(), text_w);
            draw_text(&p, Pos2::new(meta.left(), y + 7.0), Align2::LEFT_CENTER, &alb_txt, 11.0, freg(), alb_col.c());
            y += 15.0 + 4.0;
        }
        // release line: clock + artist · album · kind/duration (whatever exists)
        let mut parts: Vec<String> = Vec::new();
        if let Some(tr) = &tr {
            if !tr.artist.trim().is_empty() {
                parts.push(tr.artist.clone());
            }
            if !tr.album.trim().is_empty() {
                parts.push(tr.album.clone());
            }
            parts.push(kind_dur);
        } else {
            parts.push("Adicione músicas ou arraste arquivos para cá".to_string());
        }
        let rel = parts.join(" · ");
        let rel_col = if t.dark { Rgba::rgb(119, 118, 125) } else { t.text3 };
        let clock_r = Rect::from_center_size(Pos2::new(meta.left() + 6.0, y + 7.0), egui::vec2(12.0, 12.0));
        paint_icon(&p, "clock", clock_r, rel_col.c(), 1.27);
        let rel_txt = elide(&p, &rel, 10.5, freg(), text_w - 20.0);
        draw_text(&p, Pos2::new(meta.left() + 18.0, y + 7.0), Align2::LEFT_CENTER, &rel_txt, 10.5, freg(), rel_col.c());

        // heart button (top right of meta)
        let heart_r = Rect::from_min_size(Pos2::new(meta.right() - heart_w, meta.top()), egui::vec2(heart_w, heart_w));
        let is_fav = !self.current_key.is_empty() && self.fav_keys.contains(&self.current_key);
        let heart_icon = if is_fav { "heart_fill" } else { "heart" };
        if plain_icon_button(
            ui,
            "hero_fav",
            heart_r,
            heart_icon,
            19.0,
            if is_fav { "Remover das favoritas" } else { "Favoritar música" },
            if is_fav { Some(t.accent_strong) } else { None },
            has_track,
            &t,
        ) {
            self.toggle_current_favorite();
        }
    }

    // ------------------------------------------------------------ playlists hub
    fn draw_playlists_hub(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        paint_glass(self, &p, rect, 18.0, &GlassOpts::default());
        let inner = Rect::from_min_max(Pos2::new(rect.left() + 24.0, rect.top() + 22.0), Pos2::new(rect.right() - 24.0, rect.bottom() - 20.0));
        if inner.width() < 80.0 || inner.height() < 80.0 {
            return;
        }
        let head_h = 34.0;
        draw_text(&p, Pos2::new(inner.left(), inner.top() + head_h / 2.0), Align2::LEFT_CENTER, "Playlists", 22.0, fbold(), t.text.c());
        let btn = Rect::from_min_size(Pos2::new(inner.right() - 144.0, inner.top()), egui::vec2(144.0, head_h));
        if pill_button(ui, "hub_new_playlist", btn, "Nova playlist", Some("plus"), PillStyle::Primary, true, &t) {
            self.modal = Some(Modal::NewPlaylist { initial: None, name: String::new() });
            self.modal_focus = false;
        }
        let list = Rect::from_min_max(Pos2::new(inner.left(), inner.top() + head_h + 14.0), inner.max);
        if list.height() < 60.0 {
            return;
        }

        let mut entries: Vec<(String, String, usize, Option<String>, bool)> = Vec::new();
        let fav_cover = self.favorites.iter().find_map(|f| self.index.get(&library::norm_key(f)).map(|&i| self.tracks[i].path.clone()));
        entries.push((FAVORITES_ID.to_string(), "Favoritas".to_string(), self.favorites.len(), fav_cover, true));
        for pl in &self.playlists {
            let cov = pl.tracks.iter().find_map(|f| self.index.get(&library::norm_key(f)).map(|&i| self.tracks[i].path.clone()));
            entries.push((pl.id.clone(), pl.name.clone(), pl.tracks.len(), cov, false));
        }

        let card_h = 70.0;
        let gap = 8.0;
        let total_h = entries.len() as f32 * card_h + (entries.len().saturating_sub(1)) as f32 * gap;
        let max_scroll = (total_h - list.height()).max(0.0);
        let sid = Id::new("hub_scroll");
        let off = crate::ui::wheel_scroll(ui.ctx(), list, sid, max_scroll, 1.0);
        let clip = p.with_clip_rect(list.intersect(ui.clip_rect()));
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let mut open: Option<String> = None;
        let mut rename: Option<(String, String)> = None;
        let mut delete: Option<String> = None;
        let mut hovered_any = false;

        for (i, (id, name, count, cover_path, builtin)) in entries.iter().enumerate() {
            let y = list.top() + i as f32 * (card_h + gap) - off;
            let r = Rect::from_min_size(Pos2::new(list.left(), y), egui::vec2(list.width(), card_h));
            if r.bottom() < list.top() - 4.0 || r.top() > list.bottom() + 4.0 {
                continue;
            }
            let vis = r.intersect(list);
            let rr = r.intersect(Rect::from_min_max(Pos2::new(vis.left(), vis.top()), Pos2::new(vis.right(), vis.bottom())));
            if rr.height() <= 1.0 {
                continue;
            }
            paint_glass(self, &clip, rr, 14.0, &GlassOpts { alt: true, border: true, shadow: false, ..Default::default() });
            let resp = ui.interact(r, Id::new(("hub_card", i)), Sense::click());
            let hovered = resp.hovered() || hover_pos.map(|hp| r.contains(hp)).unwrap_or(false);
            if hovered && !r.contains(Pos2::new(r.right() - 70.0, r.center().y)) {
                clip.rect_filled(rr.shrink(2.0), CornerRadius::same(12), t.surface_hover.with_a(50).c());
            }
            if hovered {
                hovered_any = true;
            }
            // cover
            let cs = 46.0;
            let cov = Rect::from_min_size(Pos2::new(r.left() + 12.0, r.center().y - cs / 2.0), egui::vec2(cs, cs));
            let tex = cover_path.as_ref().and_then(|cp| self.covers.get(cp, 128));
            paint_cover(&clip, cov, 10.0, tex.as_ref(), self.default_cover.as_ref(), &t);
            if *builtin {
                clip.circle_filled(Pos2::new(cov.right() - 8.0, cov.bottom() - 8.0), 10.0, t.accent.c());
                paint_icon(&clip, "heart_fill", Rect::from_center_size(Pos2::new(cov.right() - 8.0, cov.bottom() - 8.0), egui::vec2(11.0, 11.0)), t.on_accent.c(), 1.0);
            }
            paint_icon(&clip, "playlist", Rect::from_center_size(Pos2::new(cov.right() + 20.0, r.center().y), egui::vec2(18.0, 18.0)), t.text3.c(), 1.4);
            // texts
            let tx = cov.right() + 40.0;
            let right_reserved = if *builtin { 14.0 } else { 84.0 };
            let tw = (r.right() - right_reserved - tx).max(40.0);
            let nm = elide(&clip, name, 15.0, fsemi(), tw);
            draw_text(&clip, Pos2::new(tx, r.center().y - 10.0), Align2::LEFT_CENTER, &nm, 15.0, fsemi(), t.text.c());
            let sub = if *count == 1 { "1 música".to_string() } else { format!("{count} músicas") };
            draw_text(&clip, Pos2::new(tx, r.center().y + 11.0), Align2::LEFT_CENTER, &sub, 12.0, freg(), t.text3.c());

            if !*builtin {
                let del_r = Rect::from_center_size(Pos2::new(r.right() - 24.0, r.center().y), egui::vec2(30.0, 30.0));
                let ren_r = Rect::from_center_size(Pos2::new(r.right() - 58.0, r.center().y), egui::vec2(30.0, 30.0));
                if icon_button(ui, ("hub_ren", i), ren_r, "edit", 15.0, "Renomear playlist", false, false, true, &t) {
                    rename = Some((id.clone(), name.clone()));
                }
                if icon_button(ui, ("hub_del", i), del_r, "trash", 15.0, "Excluir playlist", false, false, true, &t) {
                    delete = Some(id.clone());
                }
                let over_btn = hover_pos.map(|hp| ren_r.contains(hp) || del_r.contains(hp)).unwrap_or(false);
                if resp.clicked() && !over_btn {
                    open = Some(id.clone());
                }
            } else if resp.clicked() {
                open = Some(id.clone());
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        crate::ui::paint_scrollbar(&p, list, off, list.height(), total_h, &t, hovered_any);

        if self.playlists.is_empty() && total_h + 40.0 < list.height() {
            let hint = "Crie uma playlist para organizar suas músicas.";
            draw_text(&p, Pos2::new(list.center().x, list.top() + total_h + 36.0), Align2::CENTER_CENTER, hint, 12.5, freg(), t.text3.c());
        }
        if let Some(pos) = ui.input(|i| if i.pointer.primary_clicked() { i.pointer.interact_pos() } else { None }) {
            if list.contains(pos) && open.is_none() && rename.is_none() && delete.is_none() && self.menu.is_some() {
                self.menu = None;
            }
        }
        if let Some(pid) = open {
            self.menu = None;
            self.navigate(View::Playlist(pid));
        }
        if let Some((id, name)) = rename {
            self.modal = Some(Modal::RenamePlaylist { id, name });
            self.modal_focus = false;
        }
        if let Some(id) = delete {
            self.delete_playlist(&id);
        }
    }
}

/// Soft radial halo behind the artwork: elliptical vertex-coloured fan whose
/// alpha follows the reference radial-gradient, breathing while playing.
fn paint_halo(p: &egui::Painter, c: Pos2, w: f32, h: f32, playing: bool, time: f32, light: bool) {
    let k = (w / 590.0).max(0.35);
    let breathe = 0.5 + 0.5 * (time * std::f32::consts::TAU / 2.1).sin();
    let scale = if playing { 1.01 + 0.09 * breathe } else { 1.0 };
    let op = (if playing { 0.53 + 0.41 * breathe } else { 0.76 }) * if light { 0.55 } else { 1.0 };
    // CSS radial-gradient(circle farthest-corner): gradient radius reaches the
    // stage corner, scaled 1.06 by the halo's inset transform.
    let base_r = (w * 0.5).hypot(h * 0.5) * 1.06 * scale;
    // (radius fraction of base_r, rgb, alpha before opacity)
    let stops: [(f32, [f32; 3], f32); 5] = [
        (0.0, [120.0, 72.0, 242.0], 0.035),
        (0.22, [120.0, 72.0, 242.0], 0.035),
        (0.39, [139.0, 83.0, 255.0], 0.16),
        (0.50, [112.0, 57.0, 222.0], 0.12),
        (0.70, [112.0, 57.0, 222.0], 0.0),
    ];
    let seg = 64usize;
    let mut mesh = egui::Mesh::default();
    let col_of = |s: &(f32, [f32; 3], f32)| -> Color32 {
        let a = (s.2 * op * 255.0).clamp(0.0, 255.0) as u8;
        Rgba::new(s.1[0] as u8, s.1[1] as u8, s.1[2] as u8, a).c()
    };
    mesh.colored_vertex(c, col_of(&stops[0]));
    for s in stops.iter().skip(1) {
        let r = base_r * s.0;
        let col = col_of(s);
        for i in 0..seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r), col);
        }
    }
    // soft outer skirt (blur tail, filter: blur(17px)): transparent ring beyond the last stop
    let skirt_r = base_r * 0.70 + 17.0 * k;
    let skirt = Color32::from_rgba_premultiplied(0, 0, 0, 0);
    for i in 0..seg {
        let a = i as f32 / seg as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(Pos2::new(c.x + a.cos() * skirt_r, c.y + a.sin() * skirt_r), skirt);
    }
    let ring_n = stops.len(); // rings after the center: 4 stops + skirt
    for i in 0..seg {
        let j = (i + 1) % seg;
        mesh.add_triangle(0, 1 + i as u32, 1 + j as u32);
        for ring in 0..(ring_n - 1) {
            let a0 = 1 + (ring * seg + i) as u32;
            let a1 = 1 + (ring * seg + j) as u32;
            let b0 = 1 + ((ring + 1) * seg + i) as u32;
            let b1 = 1 + ((ring + 1) * seg + j) as u32;
            mesh.add_triangle(a0, b0, a1);
            mesh.add_triangle(a1, b0, b1);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// One radial spectrum bar with the reference's along-the-bar gradient: base
/// colour at the orbit, lighter colour at the tip, rounded caps.
fn paint_bar(p: &egui::Painter, p0: Pos2, p1: Pos2, width: f32, c_base: Rgba, c_tip: Rgba, op: f32) {
    let a = (op.clamp(0.0, 1.0) * 255.0).round() as u8;
    let c0 = c_base.with_a(a);
    let c1 = c_tip.with_a(a);
    let d = p1 - p0;
    if d.length_sq() < 0.01 {
        p.circle_filled(p0, width * 0.5, c1.c());
        return;
    }
    let n = egui::vec2(-d.y, d.x).normalized() * (width * 0.5);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(p0 - n, c0.c());
    mesh.colored_vertex(p0 + n, c0.c());
    mesh.colored_vertex(p1 - n, c1.c());
    mesh.colored_vertex(p1 + n, c1.c());
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(mesh));
    p.circle_filled(p0, width * 0.5, c0.c());
    p.circle_filled(p1, width * 0.5, c1.c());
}

/// Radial spectrum: outer ring (64 dark bars) + inner ring (48 violet bars).
/// Bars grow from the orbit radius outwards and only animate while playing.
fn paint_spectrum(p: &egui::Painter, c: Pos2, w: f32, h: f32, playing: bool, time: f32, light: bool) {
    let k = (w / 590.0).max(0.32);
    let tau = std::f32::consts::TAU;

    // ---- outer ring (spectrum-black; softened greys on the light theme)
    let n = 64usize;
    let orbit = 0.35 * h;
    let bw = 3.0 * k;
    let (c_a, c_b) = if light {
        (Rgba::rgb(0xd9, 0xd6, 0xe2), Rgba::rgb(0x9f, 0x9a, 0xb0))
    } else {
        (Rgba::rgb(0x21, 0x1e, 0x27), Rgba::rgb(0x51, 0x49, 0x5b))
    };
    for i in 0..n {
        let fi = i as f32;
        let wave = (fi * 1.71 + 1.2).sin() * 0.5 + 0.5;
        let second = (fi * 0.63 + 2.4).sin() * 0.5 + 0.5;
        let rest = (5.0 + wave * 8.0) * k;
        let peak = rest + (13.0 + second * 28.0) * k;
        let dur = 0.62 + (((i * 7) % 64) as f32 / 64.0) * 0.78;
        let delay = -(((i * 5) % 64) as f32 / 64.0) * dur;
        let s = loop_phase(time, dur, delay, playing);
        let hgt = rest + (peak - rest) * s;
        let op = if playing { 0.55 + (0.92 - 0.55) * s } else { 1.0 };
        let ang = fi * (tau / n as f32);
        let dir = egui::vec2(ang.sin(), -ang.cos());
        let p0 = c + dir * orbit;
        let p1 = c + dir * (orbit + hgt);
        let glow = if light { Rgba::rgb(178, 172, 196) } else { c_a.mix(Rgba::rgb(54, 47, 65), 0.7) };
        let gl_a = ((if playing { 70.0 } else { 40.0 }) * op) as u8;
        p.line_segment([p0, p1], Stroke::new(bw + 4.0 * k, glow.with_a(gl_a).c()));
        paint_bar(p, p0, p1, bw, c_a, c_b, op);
    }

    // ---- inner ring (spectrum-purple, accent violet)
    let n = 48usize;
    let orbit = 0.275 * h;
    let bw = 3.5 * k;
    let (c_a, c_b) = if light {
        (Rgba::rgb(0x8b, 0x6c, 0xe8), Rgba::rgb(0xc9, 0xb6, 0xff))
    } else {
        (Rgba::rgb(0x60, 0x41, 0x97), Rgba::rgb(0xc0, 0xa5, 0xff))
    };
    for i in 0..n {
        let fi = i as f32;
        let wave = (fi * 1.71 + 3.8).sin() * 0.5 + 0.5;
        let second = (fi * 0.63 + 7.6).sin() * 0.5 + 0.5;
        let rest = (4.0 + wave * 6.0) * k;
        let peak = rest + (10.0 + second * 21.0) * k;
        let dur = 0.31 + (((i * 7) % 48) as f32 / 48.0) * 0.53;
        let delay = -(((i * 5) % 48) as f32 / 48.0) * dur;
        let s = loop_phase(time, dur, delay, playing);
        let hgt = rest + (peak - rest) * s;
        let op = if playing { 0.55 + (1.0 - 0.55) * s } else { 1.0 };
        let ang = fi * (tau / n as f32);
        let dir = egui::vec2(ang.sin(), -ang.cos());
        let p0 = c + dir * orbit;
        let p1 = c + dir * (orbit + hgt);
        let glow_a = ((if playing { 100.0 } else { 52.0 }) * op) as u8;
        p.line_segment([p0, p1], Stroke::new(bw + 6.0 * k, Rgba::new(167, 139, 250, glow_a).c()));
        paint_bar(p, p0, p1, bw, c_a, c_b, op);
    }
}

/// 0 at rest, rising to 1 at half the cycle (CSS alternate ease-in-out).
fn loop_phase(time: f32, dur: f32, delay: f32, playing: bool) -> f32 {
    if !playing {
        return 0.0;
    }
    let ph = ((time + delay) / dur).rem_euclid(1.0);
    let tri = 1.0 - (2.0 * ph - 1.0).abs();
    tri * tri * (3.0 - 2.0 * tri)
}
