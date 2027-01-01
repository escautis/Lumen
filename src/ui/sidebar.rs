//! Sidebar card: navigation, list header and the virtualized track list.

use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::icons::paint_icon;
use crate::library;
use crate::theme::{black, white, Rgba};
use crate::widgets::{draw_text, elide, freg, fsemi, icon_button, paint_cover, paint_glass, pill_button, text_width, GlassOpts, PillStyle};
use crate::{App, Menu, View};

pub const NAV_H: f32 = 39.0;

impl App {
    pub fn draw_sidebar(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        paint_glass(self, &p, rect, 18.0, &GlassOpts::default());
        if rect.width() < 60.0 || rect.height() < 120.0 {
            return;
        }

        // ---------------------------------------------------------- navigation
        let nav_pad_x = 10.0;
        let nav_pad_t = 12.0;
        let nav_pad_b = 13.0;
        let mut y = rect.top() + nav_pad_t;
        let cur_view = self.view.clone();
        let navs: [(&str, &str, View); 4] = [
            ("home", "Biblioteca", View::Library),
            ("list_music", "Playlists", View::Playlists),
            ("history", "Ouvidas recentemente", View::Recent),
            ("settings", "Configurações", View::Settings),
        ];
        for (i, (icon, label, view)) in navs.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(rect.left() + nav_pad_x, y), egui::vec2(rect.width() - 2.0 * nav_pad_x, NAV_H));
            let active = match (view, &cur_view) {
                (View::Library, View::Library) => true,
                (View::Playlists, View::Playlists) | (View::Playlists, View::Playlist(_)) => true,
                (View::Recent, View::Recent) => true,
                (View::Settings, _) => self.settings_open,
                _ => false,
            };
            let resp = ui.interact(r, Id::new(("nav_item", i)), Sense::click());
            let hovered = resp.hovered();
            let rr = r.shrink2(egui::vec2(0.0, 0.5));
            if active {
                let bg = if t.dark { white(22) } else { black(15) };
                p.rect_filled(rr, CornerRadius::same(11), bg.c());
            } else if hovered {
                let bg = if t.dark { white(13) } else { black(9) };
                p.rect_filled(rr, CornerRadius::same(11), bg.c());
            }
            let ic_col = if active || hovered { t.text } else { t.text2 };
            paint_icon(
                &p,
                icon,
                Rect::from_center_size(Pos2::new(rr.left() + 12.0 + 9.0, rr.center().y), egui::vec2(18.0, 18.0)),
                ic_col.c(),
                1.4,
            );
            let txt_col = if active || hovered { t.text } else { t.text2 };
            let lbl = elide(&p, label, 13.0, fsemi(), r.width() - 12.0 - 18.0 - 12.0 - 34.0);
            draw_text(&p, Pos2::new(rr.left() + 12.0 + 18.0 + 12.0, rr.center().y), Align2::LEFT_CENTER, &lbl, 13.0, fsemi(), txt_col.c());
            let badge = match view {
                View::Library if !self.tracks.is_empty() => Some(format!("{}", self.tracks.len())),
                View::Playlists if !self.playlists.is_empty() => Some(format!("{}", self.playlists.len())),
                _ => None,
            };
            if let Some(badge) = badge {
                draw_text(&p, Pos2::new(rr.right() - 12.0, rr.center().y), Align2::RIGHT_CENTER, &badge, 11.0, freg(), t.text_dim.c());
            }
            if resp.clicked() {
                if matches!(view, View::Settings) {
                    self.open_settings();
                } else {
                    self.settings_open = false;
                    self.navigate(view.clone());
                }
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            y += NAV_H + 3.0;
        }
        y = y - 3.0 + nav_pad_b;
        // bottom hairline of the nav list
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.left() + nav_pad_x, y), egui::vec2(rect.width() - 2.0 * nav_pad_x, 1.0)), 0.0, t.border.with_a(if t.dark { 150 } else { 170 }).c());

        // ---------------------------------------------------------- songs section
        let sec_pad_x = 8.0;
        let sec_top = y + 16.0;
        let inner_l = rect.left() + sec_pad_x;
        let inner_r = rect.right() - sec_pad_x;
        let inner_w = (inner_r - inner_l).max(40.0);
        let head_h = 28.0;
        let head = Rect::from_min_size(Pos2::new(inner_l, sec_top), egui::vec2(inner_w, head_h));
        let title = self.list_title();
        let tx = head.left() + 7.0;
        draw_text(&p, Pos2::new(tx, head.center().y), Align2::LEFT_CENTER, &title, 14.0, fsemi(), t.text.c());
        let title_w = text_width(&p, &title, 14.0, fsemi());
        let busy = self.scanning || !self.pending_paths.is_empty();
        let rows = self.rows();
        let showing = if busy {
            "Lendo...".to_string()
        } else {
            match rows.len() {
                0 => String::new(),
                1 => "1 faixa".to_string(),
                n => format!("{} faixas", n),
            }
        };
        if !showing.is_empty() {
            // count sits on the right, just before the action icons
            draw_text(&p, Pos2::new(head.right() - 122.0, head.center().y), Align2::RIGHT_CENTER, &showing, 11.0, freg(), t.text_dim.c());
        }

        // header buttons (right to left): folder, add, scale, sort
        let mut bx = head.right() - 6.0;
        let mut b = |id: &'static str, icon: &str, tip: &str, bx: &mut f32| -> bool {
            let r = Rect::from_center_size(Pos2::new(*bx - 14.0, head.center().y), egui::vec2(28.0, 28.0));
            *bx -= 28.0;
            icon_button(ui, id, r, icon, 15.0, tip, false, false, true, &t)
        };
        if b("hdr_folder", "folder", "Adicionar pasta (Ctrl+Shift+O)", &mut bx) {
            self.add_folder_dialog();
        }
        if b("hdr_add", "plus", "Adicionar músicas (Ctrl+O)", &mut bx) {
            self.add_paths_dialog();
        }
        let scale_active = matches!(self.menu, Some(Menu::Scale));
        {
            let r = Rect::from_center_size(Pos2::new(bx - 14.0, head.center().y), egui::vec2(28.0, 28.0));
            bx -= 28.0;
            if icon_button(ui, "hdr_scale", r, "scale", 15.0, "Escala e largura da lista", scale_active, false, true, &t) {
                self.menu = if scale_active { None } else { Some(Menu::Scale) };
                if !scale_active {
                    ui.ctx().memory_mut(|m| {
                        m.data.insert_temp(Id::new("anchor_scale"), r);
                        m.data.insert_temp(Id::new("scale_from_dock"), false);
                    });
                }
            }
        }
        let sort_active = matches!(self.menu, Some(Menu::Sort));
        {
            let r = Rect::from_center_size(Pos2::new(bx - 14.0, head.center().y), egui::vec2(28.0, 28.0));
            if icon_button(ui, "hdr_sort", r, "sort", 15.0, "Ordenar músicas", sort_active, false, true, &t) {
                self.menu = if sort_active { None } else { Some(Menu::Sort) };
                if !sort_active {
                    ui.ctx().memory_mut(|m| m.data.insert_temp(Id::new("anchor_sort"), r));
                }
            }
        }

        // ---------------------------------------------------------- list
        let list = Rect::from_min_max(Pos2::new(inner_l, sec_top + head_h + 12.0), Pos2::new(inner_r, rect.bottom() - 8.0));
        if list.height() < 30.0 {
            return;
        }
        if rows.is_empty() {
            self.draw_empty_list(ui, list, &t);
        } else {
            self.draw_track_list(ui, list, &rows, &t, busy);
        }
    }

    fn draw_empty_list(&mut self, ui: &mut Ui, list: Rect, t: &crate::theme::Theme) {
        let p = ui.painter().clone();
        let msg = match &self.view {
            View::Recent => "Nenhuma música tocada recentemente ainda.".to_string(),
            View::Playlist(pid) if pid == crate::FAVORITES_ID => {
                "Nenhuma música favoritada.\nClique no coração para salvar suas preferidas.".to_string()
            }
            View::Playlist(_) => "Playlist vazia.\nUse o botão direito em uma música para adicionar.".to_string(),
            _ if !self.search.trim().is_empty() => "Nenhuma música encontrada\npara essa busca.".to_string(),
            _ => "Sua biblioteca está vazia.\nAdicione músicas ou arraste arquivos e pastas para cá.".to_string(),
        };
        let lines: Vec<&str> = msg.split('\n').collect();
        let cy = list.center().y - 30.0;
        let line_h = 19.0;
        let total = lines.len() as f32 * line_h;
        for (i, ln) in lines.iter().enumerate() {
            let ly = cy - total / 2.0 + line_h * (i as f32 + 0.5);
            p.text(
                Pos2::new(list.center().x, ly),
                Align2::CENTER_CENTER,
                *ln,
                egui::FontId::new(12.5, freg()),
                t.text3.c(),
            );
        }
        if !matches!(self.view, View::Playlist(_)) {
            let btn = Rect::from_center_size(Pos2::new(list.center().x, cy + total / 2.0 + 30.0), egui::vec2(170.0, 34.0));
            if pill_button(ui, "empty_add", btn, "Adicionar músicas", Some("plus"), PillStyle::Primary, true, t) {
                self.add_paths_dialog();
            }
        }
    }

    fn draw_track_list(&mut self, ui: &mut Ui, list: Rect, rows: &[usize], t: &crate::theme::Theme, busy: bool) {
        let ctx = ui.ctx().clone();
        let scale = self.list_scale.clamp(0.85, 1.60);
        let row_h = (52.0 * scale).max(40.0);
        let content_h = rows.len() as f32 * row_h;
        let max_scroll = (content_h - list.height()).max(0.0);
        let sid = Id::new("track_list_scroll");

        // reveal the current track when it changes
        if let Some(key) = self.scroll_to_key.take() {
            if let Some(pos) = rows.iter().position(|&i| self.keys.get(i).map(|k| k == &key).unwrap_or(false)) {
                let target = pos as f32 * row_h - (list.height() - row_h) * 0.35;
                crate::ui::scroll_set(&ctx, sid, target.clamp(0.0, max_scroll));
            }
        }

        let mut off = crate::ui::wheel_scroll(&ctx, list, sid, max_scroll, 1.0);
        let p = clip_painter(ui, list);
        let playing = self.audio.state() == crate::audio::PlayState::Playing;
        let first = (off / row_h).floor().max(0.0) as usize;
        let last = ((off + list.height()) / row_h).ceil().min(rows.len() as f32) as usize;
        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let mut clicked_play: Option<String> = None;
        let mut open_ctx: Option<(String, Pos2)> = None;

        for vi in first..last {
            let idx = rows[vi];
            if idx >= self.tracks.len() {
                continue;
            }
            let tr = self.tracks[idx].clone();
            let key = self.keys[idx].clone();
            let r = Rect::from_min_size(Pos2::new(list.left(), list.top() + vi as f32 * row_h - off), egui::vec2(list.width(), row_h));
            if r.bottom() < list.top() || r.top() > list.bottom() {
                continue;
            }
            let resp = ui.interact(r, Id::new(("track_row", idx)), Sense::click());
            let active = key == self.current_key;
            let hovered = resp.hovered() || hover_pos.map(|hp| r.contains(hp)).unwrap_or(false);
            let rr = r.shrink2(egui::vec2(0.0, 1.0));

            if active {
                let bg = if t.dark { white(17) } else { black(10) };
                let br = if t.dark { white(9) } else { black(9) };
                p.rect_filled(rr, CornerRadius::same(12), bg.c());
                p.rect_stroke(rr.shrink(0.5), CornerRadius::same(12), Stroke::new(1.0, br.c()), StrokeKind::Inside);
            } else if hovered {
                let bg = if t.dark { white(11) } else { black(8) };
                p.rect_filled(rr, CornerRadius::same(12), bg.c());
            }

            // grid: [36 cover] [1fr title] [.82fr album] [39 duration] gap 10, padding 6 8
            let inner = Rect::from_min_max(Pos2::new(rr.left() + 8.0, rr.top() + 5.0), Pos2::new(rr.right() - 8.0, rr.bottom() - 5.0));
            let cov_side = (36.0 * scale).min(inner.height()).max(24.0);
            let cov = Rect::from_min_size(Pos2::new(inner.left(), inner.center().y - cov_side / 2.0), egui::vec2(cov_side, cov_side));
            let px = (cov_side * 2.0).round() as u32;
            let tex = self.covers.get(&tr.path, px);
            let cov_r = (9.0 * (cov_side / 36.0)).clamp(6.0, 11.0);
            paint_cover(&p, cov, cov_r, tex.as_ref(), self.default_cover.as_ref(), t);

            if hovered || active {
                let a = if active { 200 } else { 145 };
                p.rect_filled(cov, CornerRadius::same(cov_r.round() as u8), Color32::from_black_alpha(a));
                let show_pause = active && playing;
                let isz = (15.0 * scale).clamp(12.0, 20.0);
                let icon = if show_pause { "pause" } else { "play" };
                let mut c = cov.center();
                if icon == "play" {
                    c.x += isz * 0.06;
                }
                paint_icon(&p, icon, Rect::from_center_size(c, egui::vec2(isz, isz)), Color32::WHITE, 1.6);
            }

            // columns
            let gap = 10.0;
            let dur_w = 39.0;
            let tx = cov.right() + gap;
            let right_edge = inner.right();
            let avail = (right_edge - dur_w - gap - tx).max(40.0);
            let show_album = r.width() >= 250.0 && avail >= 110.0;
            let (title_w, album_x) = if show_album {
                let alb_w = avail * 0.45;
                (avail - alb_w - gap, tx + (avail - alb_w - gap) + gap)
            } else {
                (avail, 0.0)
            };

            let ts = (12.0 * scale).max(10.5);
            let ss = (10.5 * scale).max(9.5);
            let lh_t = ts * 1.32;
            let lh_a = ss * 1.32;
            let block_h = lh_t + (1.0 * scale).max(1.0) + lh_a;
            let top = inner.center().y - block_h / 2.0;

            let title_txt = elide(&p, &tr.title, ts, fsemi(), title_w);
            draw_text(&p, Pos2::new(tx, top + lh_t / 2.0), Align2::LEFT_CENTER, &title_txt, ts, fsemi(), if active { t.text } else { t.text }.c());
            let artist_txt = elide(&p, &tr.display_artist(), ss, freg(), title_w);
            draw_text(&p, Pos2::new(tx, top + lh_t + ss * 0.32 + lh_a / 2.0), Align2::LEFT_CENTER, &artist_txt, ss, freg(), t.text3.c());

            if show_album {
                let alb_w = avail * 0.45;
                let alb_src = if tr.album.is_empty() { "—".to_string() } else { tr.album.clone() };
                let alb_txt = elide(&p, &alb_src, ss, freg(), alb_w);
                draw_text(&p, Pos2::new(album_x, inner.center().y), Align2::LEFT_CENTER, &alb_txt, ss, freg(), t.text3.c());
            }

            if tr.duration > 0.0 {
                let d = tr.duration.round() as i64;
                let ds = format!("{}:{:02}", d / 60, d % 60);
                draw_text(&p, Pos2::new(right_edge, inner.center().y), Align2::RIGHT_CENTER, &ds, ss, freg(), t.text3.c());
            }

            if resp.clicked() {
                clicked_play = Some(tr.path.clone());
            }
            if resp.secondary_clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    open_ctx = Some((tr.path.clone(), pos));
                }
            }
        }

        // custom scrollbar
        crate::ui::paint_scrollbar(&p, list, off, list.height(), content_h, t, ui.rect_contains_pointer(list));

        if let Some(path) = clicked_play {
            self.menu = None;
            self.play_track(&ctx, &path, true, true);
        }
        if let Some((path, pos)) = open_ctx {
            self.menu = Some(Menu::Context { path, pos, add_open: false });
        }
        // clamp stored scroll after possible changes
        off = off.clamp(0.0, max_scroll);
        crate::ui::scroll_set(&ctx, sid, off);
        let _ = &mut self.sidebar_drag;
        let _ = busy;
        let _: Option<Rgba> = None;
    }

    /// Returns true while the handle is being dragged.
    pub fn draw_sidebar_handle(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let t = self.theme.clone();
        let hit = Rect::from_min_max(Pos2::new(rect.left() - 2.0, rect.top()), Pos2::new(rect.right() + 2.0, rect.bottom()));
        let resp = ui.interact(hit, Id::new("sidebar_handle"), Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resp.dragged() {
            let d = resp.drag_delta().x;
            if d.abs() > 0.0 {
                self.sidebar_width = self.clamp_sidebar(self.sidebar_width + d);
                self.schedule_save();
            }
        }
        if resp.hovered() || resp.dragged() {
            let p = ui.painter();
            let col = if resp.dragged() { t.accent_hi.with_a(210) } else { t.border_strong.with_a(150) };
            let h = 68.0f32.min(rect.height() * 0.25);
            let bar = Rect::from_center_size(rect.center(), egui::vec2(3.0, h));
            p.rect_filled(bar, CornerRadius::same(2), col.c());
        }
        resp.dragged()
    }
}

pub fn clip_painter(ui: &Ui, rect: Rect) -> egui::Painter {
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()))
}

#[allow(dead_code)]
fn unused(_: &library::Track) {}
