//! Floating layers: EQ popup, menus, settings popup, modal dialogs, custom
//! accent picker and the toast.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::audio;
use crate::icons::paint_icon;
use crate::library;
use crate::theme::Rgba;
use crate::widgets::{
    draw_text, elide, fbold, freg, fsemi, hex_of, icon_button, pill_button, rgb_of, rounded_fill, slider_h, text_width,
    PillStyle,
};
use crate::{App, Menu, Modal, View, FAVORITES_ID};

const ITEM_H: f32 = 30.0;
const SEP_H: f32 = 9.0;
const MENU_PAD: f32 = 6.0;

fn panel_fill(t: &crate::theme::Theme) -> Rgba {
    if t.dark {
        Rgba::rgb(26, 26, 29)
    } else {
        Rgba::rgb(252, 252, 253)
    }
}

fn menu_panel(p: &egui::Painter, rect: Rect, t: &crate::theme::Theme) {
    for (spread, av) in [(12.0f32, 26u8), (5.0, 36)] {
        let r2 = Rect::from_min_max(
            Pos2::new(rect.left() - spread * 0.35, rect.top() - spread * 0.12 + 3.0),
            Pos2::new(rect.right() + spread * 0.35, rect.bottom() + spread * 0.6 + 3.0),
        );
        p.rect_filled(r2, CornerRadius::same(14), Color32::from_black_alpha(av));
    }
    rounded_fill(p, rect, 12.0, panel_fill(t), Some(t.border_strong.with_a(190)));
}

/// Larger floating dialog surface (EQ popup, modals, accent picker).
fn dialog_panel(p: &egui::Painter, rect: Rect, radius: f32, t: &crate::theme::Theme) {
    for (spread, av) in [(24.0f32, 44u8), (12.0, 58), (4.0, 66)] {
        let r2 = Rect::from_min_max(
            Pos2::new(rect.left() - spread * 0.3, rect.top() + 5.0),
            Pos2::new(rect.right() + spread * 0.3, rect.bottom() + spread * 0.55),
        );
        p.rect_filled(r2, CornerRadius::same((radius + 6.0).round() as u8), Color32::from_black_alpha(av));
    }
    rounded_fill(p, rect, radius, panel_fill(t), Some(t.border.with_a(220)));
}

#[allow(clippy::too_many_arguments)]
fn menu_item(ui: &mut Ui, p: &egui::Painter, id: Id, r: Rect, label: &str, checked: bool, danger: bool, t: &crate::theme::Theme) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        p.rect_filled(r.shrink2(egui::vec2(4.0, 1.0)), CornerRadius::same(8), t.surface_hover.with_a(if t.dark { 200 } else { 170 }).c());
    }
    if checked {
        paint_icon(p, "check", Rect::from_center_size(Pos2::new(r.left() + 17.0, r.center().y), egui::vec2(12.0, 12.0)), t.accent.c(), 1.7);
    }
    let col = if danger { t.danger } else if checked { t.accent } else if hovered { t.text } else { t.text2 };
    let lbl = elide(p, label, 12.5, if checked { fsemi() } else { freg() }, r.width() - 44.0);
    draw_text(p, Pos2::new(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, &lbl, 12.5, if checked { fsemi() } else { freg() }, col.c());
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// True when the full-screen blocker was clicked somewhere outside the floating panel.
fn blocker_clicked_outside(ui: &Ui, blocker: &egui::Response, rects: &[Rect]) -> bool {
    if !blocker.clicked() {
        return false;
    }
    match ui.input(|i| i.pointer.interact_pos()) {
        Some(pos) => !rects.iter().any(|r| r.contains(pos)),
        None => true,
    }
}

fn sep_line(p: &egui::Painter, x: f32, y: f32, w: f32, t: &crate::theme::Theme) {
    p.rect_filled(Rect::from_min_size(Pos2::new(x + 8.0, y + SEP_H / 2.0), egui::vec2(w - 16.0, 1.0)), 0.0, t.border.with_a(190).c());
}

impl App {
    pub fn draw_overlays(&mut self, ui: &mut Ui, dock: Rect) {
        let full = self.window_rect;
        self.draw_eq_popup_layer(ui, full, dock);
        self.draw_menu_layer(ui, full);
        self.draw_settings_popup(ui, full);
        self.draw_modal_layer(ui, full);
        self.draw_accent_picker_layer(ui, full);
        self.draw_shortcuts_overlay(ui, full);
        self.draw_toast(ui, full, dock);
    }

    // ------------------------------------------------------------ EQ popup
    fn draw_eq_popup_layer(&mut self, ui: &mut Ui, full: Rect, _dock: Rect) {
        if !self.eq_popup {
            return;
        }
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let blocker = ui.interact(full, Id::new("block_eq"), Sense::click());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(if t.dark { 110 } else { 70 }));

        let w = 472.0f32.min(full.width() - 28.0).max(260.0);
        let h = 22.0 + 30.0 + 12.0 + crate::ui::dock::EQ_BANK_H + 22.0;
        let rect = Rect::from_center_size(full.center(), egui::vec2(w, h));
        dialog_panel(&p, rect, 18.0, &t);

        let ix = rect.left() + 22.0;
        let iy = rect.top() + 22.0;
        draw_text(&p, Pos2::new(ix, iy + 15.0), Align2::LEFT_CENTER, "Equalizador", 16.0, fbold(), t.text.c());
        draw_text(&p, Pos2::new(ix + 108.0, iy + 16.0), Align2::LEFT_CENTER, "5 bandas", 11.5, freg(), t.text_dim.c());
        let close_r = Rect::from_min_size(Pos2::new(rect.right() - 22.0 - 28.0, iy + 1.0), egui::vec2(28.0, 28.0));
        let zero_r = Rect::from_min_size(Pos2::new(close_r.left() - 6.0 - 64.0, iy + 1.0), egui::vec2(64.0, 28.0));
        if pill_button(ui, "eqpop_zero", zero_r, "Zerar", None, PillStyle::Normal, true, &t) {
            self.on_eq_changed("flat", audio::preset_gains("flat"));
        }
        if icon_button(ui, "eqpop_close", close_r, "close", 14.0, "Fechar (Esc)", false, false, true, &t) {
            self.eq_popup = false;
            return;
        }
        let bank = Rect::from_min_size(Pos2::new(ix, iy + 30.0 + 12.0), egui::vec2(rect.width() - 44.0, crate::ui::dock::EQ_BANK_H));
        if let Some((preset, gains)) = self.draw_eq_bank(ui, bank, &t) {
            self.on_eq_changed(preset, gains);
        }
        if blocker_clicked_outside(ui, &blocker, &[rect]) {
            self.eq_popup = false;
        }
    }

    // ------------------------------------------------------------ menus
    fn draw_menu_layer(&mut self, ui: &mut Ui, full: Rect) {
        let Some(menu) = self.menu.clone() else { return };
        let t = self.theme.clone();
        let p = ui.painter().clone();
        match menu {
            Menu::Sort => {
                let blocker = ui.interact(full, Id::new("block_sort"), Sense::click());
                let anchor: Rect = ui.ctx().memory(|m| m.data.get_temp::<Rect>(Id::new("anchor_sort"))).unwrap_or(Rect::from_min_size(Pos2::new(full.left() + 30.0, full.top() + 70.0), egui::vec2(28.0, 28.0)));
                let entries: [Option<(&str, &str)>; 14] = [
                    Some(("added", "Ordem adicionada")),
                    None,
                    Some(("title_asc", "Título (A-Z)")),
                    Some(("title_desc", "Título (Z-A)")),
                    Some(("artist_asc", "Artista (A-Z)")),
                    Some(("artist_desc", "Artista (Z-A)")),
                    Some(("album_asc", "Álbum (A-Z)")),
                    Some(("album_desc", "Álbum (Z-A)")),
                    None,
                    Some(("duration_asc", "Duração (menor → maior)")),
                    Some(("duration_desc", "Duração (maior → menor)")),
                    None,
                    Some(("plays_desc", "Mais tocadas")),
                    Some(("plays_asc", "Menos tocadas")),
                ];
                let w = 250.0;
                let h: f32 = entries.iter().map(|e| if e.is_some() { ITEM_H } else { SEP_H }).sum::<f32>() + 2.0 * MENU_PAD;
                let x = anchor.left().clamp(full.left() + 8.0, (full.right() - w - 8.0).max(full.left() + 8.0));
                let y = (anchor.bottom() + 4.0).min(full.bottom() - h - 8.0).max(full.top() + 8.0);
                let rect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h));
                menu_panel(&p, rect, &t);
                let mut cy = rect.top() + MENU_PAD;
                let mut picked: Option<&str> = None;
                for (i, e) in entries.iter().enumerate() {
                    match e {
                        None => {
                            sep_line(&p, rect.left(), cy, w, &t);
                            cy += SEP_H;
                        }
                        Some((key, label)) => {
                            let r = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                            let checked = self.sort_mode == *key;
                            if menu_item(ui, &p, Id::new(("sort_item", i)), r, label, checked, false, &t) {
                                picked = Some(key);
                            }
                            cy += ITEM_H;
                        }
                    }
                }
                if let Some(key) = picked {
                    self.set_sort_mode(key);
                    self.menu = None;
                } else if blocker_clicked_outside(ui, &blocker, &[rect]) {
                    self.menu = None;
                }
            }
            Menu::Scale => {
                let blocker = ui.interact(full, Id::new("block_scale"), Sense::click());
                let anchor: Rect = ui.ctx().memory(|m| m.data.get_temp::<Rect>(Id::new("anchor_scale"))).unwrap_or(Rect::from_min_size(Pos2::new(full.left() + 60.0, full.top() + 70.0), egui::vec2(28.0, 28.0)));
                let from_dock: bool = ui.ctx().memory(|m| m.data.get_temp::<bool>(Id::new("scale_from_dock"))).unwrap_or(false);
                let scales: [f32; 5] = [0.85, 1.0, 1.15, 1.30, 1.50];
                let scale_labels = ["Escala: Compacto (85%)", "Escala: Padrão (100%)", "Escala: Confortável (115%)", "Escala: Grande (130%)", "Escala: Extra grande (150%)"];
                let widths: [(f32, &str); 4] = [
                    (238.0, "Coluna compacta (238 px)"),
                    (272.0, "Coluna padrão (272 px)"),
                    (312.0, "Coluna larga (312 px)"),
                    (348.0, "Coluna extra larga (348 px)"),
                ];
                let w = 272.0;
                let n_items = 5 + 2 + 4;
                let h = n_items as f32 * ITEM_H + SEP_H + 2.0 * MENU_PAD;
                let x = if from_dock {
                    (anchor.right() - w + 130.0).clamp(full.left() + 8.0, (full.right() - w - 8.0).max(full.left() + 8.0))
                } else {
                    anchor.left().clamp(full.left() + 8.0, (full.right() - w - 8.0).max(full.left() + 8.0))
                };
                let y = if from_dock { anchor.top() - h - 8.0 } else { anchor.bottom() + 4.0 };
                let y = y.clamp(full.top() + 8.0, (full.bottom() - h - 8.0).max(full.top() + 8.0));
                let rect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h));
                menu_panel(&p, rect, &t);
                let mut cy = rect.top() + MENU_PAD;
                let mut pick_scale: Option<f32> = None;
                let mut pick_width: Option<f32> = None;
                for (i, val) in scales.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                    let checked = (self.list_scale - val).abs() < 0.04;
                    if menu_item(ui, &p, Id::new(("scale_item", i)), r, scale_labels[i], checked, false, &t) {
                        pick_scale = Some(*val);
                    }
                    cy += ITEM_H;
                }
                for (i, (label, delta)) in [("Aumentar escala (+10%)", 0.10f32), ("Diminuir escala (-10%)", -0.10f32)].iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                    if menu_item(ui, &p, Id::new(("scale_delta", i)), r, label, false, false, &t) {
                        pick_scale = Some(self.list_scale + delta);
                    }
                    cy += ITEM_H;
                }
                sep_line(&p, rect.left(), cy, w, &t);
                cy += SEP_H;
                for (i, (wval, label)) in widths.iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                    let checked = (self.sidebar_width - wval).abs() <= 15.0;
                    if menu_item(ui, &p, Id::new(("width_item", i)), r, label, checked, false, &t) {
                        pick_width = Some(*wval);
                    }
                    cy += ITEM_H;
                }
                if let Some(s) = pick_scale {
                    self.set_list_scale(s);
                    self.menu = None;
                } else if let Some(wd) = pick_width {
                    self.set_sidebar_width(wd);
                    self.menu = None;
                } else if blocker_clicked_outside(ui, &blocker, &[rect]) {
                    self.menu = None;
                }
            }
            Menu::Context { path, pos, add_open } => {
                let blocker = ui.interact(full, Id::new("block_ctx"), Sense::click());
                let nk = library::norm_key(&path);
                let is_fav = self.fav_keys.contains(&nk);
                let remove_label = match &self.view {
                    View::Playlist(pid) if pid == FAVORITES_ID => "Remover das favoritas".to_string(),
                    View::Playlist(_) => "Remover da playlist".to_string(),
                    _ => "Remover da biblioteca".to_string(),
                };
                let w = 232.0;
                let h = 4.0 * ITEM_H + SEP_H + 2.0 * MENU_PAD;
                let x = pos.x.clamp(full.left() + 8.0, (full.right() - w - 8.0).max(full.left() + 8.0));
                let y = pos.y.clamp(full.top() + 8.0, (full.bottom() - h - 8.0).max(full.top() + 8.0));
                let rect = Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h));
                menu_panel(&p, rect, &t);

                let mut cy = rect.top() + MENU_PAD;
                let r_play = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                cy += ITEM_H;
                let r_fav = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                cy += ITEM_H;
                let r_add = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));
                cy += ITEM_H;
                let sep_y = cy;
                cy += SEP_H;
                let r_rem = Rect::from_min_size(Pos2::new(rect.left(), cy), egui::vec2(w, ITEM_H));

                let mut act_play = false;
                let mut act_fav = false;
                let mut act_add_hover = false;
                let mut act_remove = false;
                if menu_item(ui, &p, Id::new("ctx_play"), r_play, "Tocar agora", false, false, &t) {
                    act_play = true;
                }
                if menu_item(ui, &p, Id::new("ctx_fav"), r_fav, if is_fav { "Remover das favoritas" } else { "Favoritar" }, is_fav, false, &t) {
                    act_fav = true;
                }
                {
                    let resp = ui.interact(r_add, Id::new("ctx_add"), Sense::click());
                    let hovered = resp.hovered();
                    if hovered || add_open {
                        p.rect_filled(r_add.shrink2(egui::vec2(4.0, 1.0)), CornerRadius::same(8), t.surface_hover.with_a(if t.dark { 200 } else { 170 }).c());
                    }
                    draw_text(&p, Pos2::new(r_add.left() + 28.0, r_add.center().y), Align2::LEFT_CENTER, "Adicionar à playlist", 12.5, freg(), if hovered || add_open { t.text } else { t.text2 }.c());
                    paint_icon(&p, "fwd", Rect::from_center_size(Pos2::new(r_add.right() - 16.0, r_add.center().y), egui::vec2(11.0, 11.0)), t.text3.c(), 1.5);
                    if hovered {
                        act_add_hover = true;
                    }
                }
                sep_line(&p, rect.left(), sep_y, w, &t);
                if menu_item(ui, &p, Id::new("ctx_remove"), r_rem, &remove_label, false, true, &t) {
                    act_remove = true;
                }

                let mut sub_rect = Rect::NOTHING;
                let mut act_add: Option<String> = None;
                let mut act_new = false;
                let open_sub = add_open || act_add_hover;
                if open_sub {
                    let n = self.playlists.len();
                    let sw = 220.0;
                    let sh = (n + 1) as f32 * ITEM_H + if n > 0 { SEP_H } else { 0.0 } + 2.0 * MENU_PAD;
                    let sx = (rect.right() - 2.0).min(full.right() - sw - 8.0).max(full.left() + 8.0);
                    let sy = (r_add.top() - MENU_PAD).clamp(full.top() + 8.0, (full.bottom() - sh - 8.0).max(full.top() + 8.0));
                    sub_rect = Rect::from_min_size(Pos2::new(sx, sy), egui::vec2(sw, sh));
                    menu_panel(&p, sub_rect, &t);
                    let mut sy2 = sub_rect.top() + MENU_PAD;
                    if n == 0 {
                        draw_text(&p, Pos2::new(sub_rect.left() + 14.0, sy2 + ITEM_H / 2.0), Align2::LEFT_CENTER, "Nenhuma playlist ainda", 12.0, freg(), t.text3.c());
                        sy2 += ITEM_H;
                    } else {
                        for (i, pl) in self.playlists.iter().enumerate() {
                            let r = Rect::from_min_size(Pos2::new(sub_rect.left(), sy2), egui::vec2(sw, ITEM_H));
                            if menu_item(ui, &p, Id::new(("ctx_add_pl", i)), r, &pl.name, false, false, &t) {
                                act_add = Some(pl.id.clone());
                            }
                            sy2 += ITEM_H;
                        }
                        sep_line(&p, sub_rect.left(), sy2, sw, &t);
                        sy2 += SEP_H;
                    }
                    let r_new = Rect::from_min_size(Pos2::new(sub_rect.left(), sy2), egui::vec2(sw, ITEM_H));
                    if menu_item(ui, &p, Id::new("ctx_new_pl"), r_new, "Nova playlist...", false, false, &t) {
                        act_new = true;
                    }
                }

                if act_play {
                    self.menu = None;
                    let ctx = ui.ctx().clone();
                    self.play_track(&ctx, &path, true, true);
                } else if act_fav {
                    self.toggle_favorite(&path);
                    self.menu = None;
                } else if let Some(pid) = act_add {
                    self.add_to_playlist(&path, &pid);
                    self.menu = None;
                } else if act_new {
                    self.menu = None;
                    self.modal = Some(Modal::NewPlaylist { initial: Some(path.clone()), name: String::new() });
                    self.modal_focus = false;
                } else if act_remove {
                    self.menu = None;
                    let ctx = ui.ctx().clone();
                    self.remove_track(&ctx, &path);
                } else if act_add_hover {
                    self.menu = Some(Menu::Context { path: path.clone(), pos, add_open: true });
                } else if blocker_clicked_outside(ui, &blocker, &[rect, sub_rect]) {
                    self.menu = None;
                }
                let _ = sub_rect;
            }
        }
    }

    // ------------------------------------------------------------ accent picker
    fn draw_accent_picker_layer(&mut self, ui: &mut Ui, full: Rect) {
        if !self.accent_picker {
            return;
        }
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let blocker = ui.interact(full, Id::new("block_accent"), Sense::click());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(if t.dark { 120 } else { 80 }));
        let key = Id::new("accent_picker_tmp");
        let mut rgb = ui.ctx().memory(|m| m.data.get_temp::<[u8; 3]>(key)).unwrap_or_else(|| rgb_of(&self.accent_color));
        let w = 360.0f32.min(full.width() - 32.0);
        let h = 272.0;
        let rect = Rect::from_center_size(full.center(), egui::vec2(w, h));
        dialog_panel(&p, rect, 14.0, &t);
        let x = rect.left() + 18.0;
        let mut y = rect.top() + 16.0;
        draw_text(&p, Pos2::new(x, y + 10.0), Align2::LEFT_CENTER, "Cor personalizada", 15.0, fbold(), t.text.c());
        y += 34.0;
        // preview swatch + hex code
        let prev = Rect::from_min_size(Pos2::new(x, y), egui::vec2(74.0, 38.0));
        p.rect_filled(prev, CornerRadius::same(10), Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        p.rect_stroke(prev.shrink(0.5), CornerRadius::same(10), Stroke::new(1.0, t.border_strong.with_a(180).c()), StrokeKind::Inside);
        let hex = hex_of(rgb);
        draw_text(&p, Pos2::new(prev.right() + 14.0, prev.center().y - 8.0), Align2::LEFT_CENTER, &hex, 16.0, fsemi(), t.text.c());
        draw_text(&p, Pos2::new(prev.right() + 14.0, prev.center().y + 10.0), Align2::LEFT_CENTER, "Ajuste os canais RGB abaixo", 11.0, freg(), t.text3.c());
        // RGB sliders, one row each
        y = prev.bottom() + 18.0;
        let labels = ["R", "G", "B"];
        let row_h = 24.0;
        for c in 0..3 {
            let rrow = Rect::from_min_size(Pos2::new(x, y + c as f32 * row_h), egui::vec2(rect.width() - 36.0, row_h));
            draw_text(&p, Pos2::new(rrow.left() + 2.0, rrow.center().y), Align2::LEFT_CENTER, labels[c], 11.0, fsemi(), t.text2.c());
            let sr = Rect::from_min_max(Pos2::new(rrow.left() + 20.0, rrow.center().y - 8.0), Pos2::new(rrow.right() - 34.0, rrow.center().y + 8.0));
            let v = rgb[c] as f32 / 255.0;
            if let Some(nv) = slider_h(ui, ("accent_ch", c), sr, v, &t, true, true) {
                rgb[c] = (nv * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            draw_text(&p, Pos2::new(rrow.right(), rrow.center().y), Align2::RIGHT_CENTER, &format!("{}", rgb[c]), 11.0, fsemi(), t.text2.c());
        }
        y += 3.0 * row_h + 8.0;
        draw_text(&p, Pos2::new(x, y + 8.0), Align2::LEFT_CENTER, "Aplicada a botões, seleção e realces.", 11.0, freg(), t.text3.c());
        let apply_r = Rect::from_min_size(Pos2::new(rect.right() - 18.0 - 96.0, rect.bottom() - 16.0 - 32.0), egui::vec2(96.0, 32.0));
        let cancel_r = Rect::from_min_size(Pos2::new(apply_r.left() - 8.0 - 96.0, apply_r.top()), egui::vec2(96.0, 32.0));
        let reset_r = Rect::from_min_size(Pos2::new(x, apply_r.top()), egui::vec2(120.0, 32.0));
        if pill_button(ui, "accent_reset", reset_r, "Preto e branco", None, PillStyle::Normal, true, &t) {
            rgb = [242, 242, 243];
        }
        if pill_button(ui, "accent_cancel", cancel_r, "Cancelar", None, PillStyle::Normal, true, &t) {
            self.accent_picker = false;
            return;
        }
        if pill_button(ui, "accent_apply", apply_r, "Aplicar", Some("check"), PillStyle::Primary, true, &t) {
            let hx = hex_of(rgb);
            self.set_accent_color(&hx);
            self.accent_picker = false;
            return;
        }
        ui.ctx().memory_mut(|m| m.data.insert_temp(key, rgb));
        if blocker_clicked_outside(ui, &blocker, &[rect]) {
            self.accent_picker = false;
        }
    }

    // ------------------------------------------------------------ shortcuts overlay
    fn draw_shortcuts_overlay(&mut self, ui: &mut Ui, full: Rect) {
        if !self.shortcuts_open {
            return;
        }
        const PLAY: [(&str, &str); 8] = [
            ("Espaço", "Tocar ou pausar"),
            ("← / →", "Voltar ou avançar 5 segundos"),
            ("↑ / ↓", "Aumentar ou diminuir o volume"),
            ("S", "Ativar ou desativar o aleatório"),
            ("M", "Silenciar ou reativar o som"),
            ("E", "Abrir o equalizador"),
            ("L", "Mostrar ou ocultar a letra"),
            ("?", "Abrir ou fechar os atalhos"),
        ];
        const APP: [(&str, &str); 6] = [
            ("Ctrl+F", "Buscar na biblioteca"),
            ("Ctrl+O", "Adicionar arquivos"),
            ("Ctrl+Shift+O", "Adicionar uma pasta"),
            ("Esc", "Fechar menus, diálogos e painéis"),
            ("Duplo clique", "Maximizar ou restaurar a janela"),
            ("Clique na linha", "Pular a letra para aquele trecho"),
        ];
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let blocker = ui.interact(full, Id::new("block_shortcuts"), Sense::click());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(if t.dark { 120 } else { 80 }));

        let panel_w = 640.0f32.min(full.width() - 28.0).max(280.0);
        let two_cols = panel_w >= 560.0;
        let pad = 22.0f32;
        let row_h = 27.0f32;
        let col_gap = 26.0f32;
        let header_h = 28.0f32;
        let title_h = 34.0f32;
        let col_w = if two_cols { (panel_w - 2.0 * pad - col_gap) / 2.0 } else { panel_w - 2.0 * pad };
        let body_rows = if two_cols {
            PLAY.len().max(APP.len()) as f32
        } else {
            (PLAY.len() + APP.len()) as f32 + 0.8
        };
        let panel_h = (pad + title_h + header_h + body_rows * row_h + pad - 2.0).min(full.height() - 20.0);
        let rect = Rect::from_center_size(full.center(), egui::vec2(panel_w, panel_h));
        for (spread, av) in [(26.0f32, 46u8), (12.0, 60), (4.0, 70)] {
            let r2 = Rect::from_min_max(
                Pos2::new(rect.left() - spread * 0.3, rect.top() + 6.0),
                Pos2::new(rect.right() + spread * 0.3, rect.bottom() + spread * 0.55),
            );
            p.rect_filled(r2, CornerRadius::same(23), Color32::from_black_alpha(av));
        }
        rounded_fill(&p, rect, 18.0, panel_fill(&t), Some(t.border.with_a(220)));

        // header: title + hint + close
        let head_y = rect.top() + pad + title_h * 0.5;
        draw_text(&p, Pos2::new(rect.left() + pad, head_y), Align2::LEFT_CENTER, "Atalhos de teclado", 17.0, fbold(), t.text.c());
        let close_r = Rect::from_center_size(Pos2::new(rect.right() - pad - 14.0, head_y), egui::vec2(28.0, 28.0));
        let hint_w = (close_r.left() - 16.0) - (rect.left() + pad + 190.0);
        if hint_w > 80.0 {
            let hint = elide(&p, "Pressione ? ou F1 para fechar", 11.0, freg(), hint_w);
            draw_text(&p, Pos2::new(close_r.left() - 12.0, head_y), Align2::RIGHT_CENTER, &hint, 11.0, freg(), t.text3.c());
        }
        if icon_button(ui, "shortcuts_close", close_r, "close", 14.0, "Fechar (Esc)", false, false, true, &t) {
            self.shortcuts_open = false;
            return;
        }

        let key_w = |k: &str| (text_width(&p, k, 10.5, fsemi()) + 16.0).max(28.0);
        let key_col = PLAY
            .iter()
            .chain(APP.iter())
            .map(|(k, _)| key_w(k))
            .fold(0.0f32, f32::max)
            .min(col_w * 0.46)
            .max(28.0);
        let draw_col = |p: &egui::Painter, x: f32, y: f32, w: f32, title: &str, rows: &[(&str, &str)]| {
            draw_text(p, Pos2::new(x, y + header_h * 0.5 - 2.0), Align2::LEFT_CENTER, title, 12.0, fsemi(), t.text2.c());
            let mut ry = y + header_h;
            for (key, label) in rows {
                let kr = Rect::from_min_size(Pos2::new(x, ry + (row_h - 21.0) * 0.5), egui::vec2(key_w(key).min(key_col), 21.0));
                rounded_fill(p, kr, 6.0, t.input_bg.with_a(230), Some(t.border_strong.with_a(170)));
                let kt = elide(p, key, 10.5, fsemi(), kr.width() - 8.0);
                draw_text(p, kr.center(), Align2::CENTER_CENTER, &kt, 10.5, fsemi(), t.text.c());
                let desc = elide(p, label, 12.0, freg(), (w - key_col - 10.0).max(30.0));
                draw_text(p, Pos2::new(x + key_col + 10.0, ry + row_h * 0.5), Align2::LEFT_CENTER, &desc, 12.0, freg(), t.text2.c());
                ry += row_h;
            }
        };
        let top = rect.top() + pad + title_h;
        if two_cols {
            draw_col(&p, rect.left() + pad, top, col_w, "Reprodução", &PLAY);
            draw_col(&p, rect.left() + pad + col_w + col_gap, top, col_w, "Aplicativo", &APP);
        } else {
            draw_col(&p, rect.left() + pad, top, col_w, "Reprodução", &PLAY);
            let y2 = top + header_h + PLAY.len() as f32 * row_h + 8.0;
            draw_col(&p, rect.left() + pad, y2, col_w, "Aplicativo", &APP);
        }

        if blocker_clicked_outside(ui, &blocker, &[rect]) {
            self.shortcuts_open = false;
        }
    }

    // ------------------------------------------------------------ modals
    fn draw_modal_layer(&mut self, ui: &mut Ui, full: Rect) {
        let Some(modal) = self.modal.clone() else { return };
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let blocker = ui.interact(full, Id::new("block_modal"), Sense::click());
        p.rect_filled(full, 0.0, Color32::from_black_alpha(if t.dark { 125 } else { 85 }));
        let input_id = Id::new("modal_input");

        let (w, h, title): (f32, f32, &str) = match &modal {
            Modal::NewPlaylist { .. } => (400.0, 196.0, "Nova playlist"),
            Modal::RenamePlaylist { .. } => (400.0, 196.0, "Renomear playlist"),
            Modal::ClearLibrary => (430.0, 190.0, "Limpar biblioteca"),
        };
        let w = w.min(full.width() - 24.0);
        let rect = Rect::from_center_size(full.center(), egui::vec2(w, h));
        dialog_panel(&p, rect, 14.0, &t);
        let x = rect.left() + 20.0;
        let mut y = rect.top() + 20.0;
        draw_text(&p, Pos2::new(x, y + 11.0), Align2::LEFT_CENTER, title, 16.0, fbold(), t.text.c());
        y += 36.0;

        let mut confirm = false;
        let mut cancel = false;
        let mut close_now = false;

        match &modal {
            Modal::NewPlaylist { .. } | Modal::RenamePlaylist { .. } => {
                let mut name = match &modal {
                    Modal::NewPlaylist { name, .. } => name.clone(),
                    Modal::RenamePlaylist { name, .. } => name.clone(),
                    _ => String::new(),
                };
                draw_text(&p, Pos2::new(x, y), Align2::LEFT_CENTER, "Nome", 12.0, freg(), t.text2.c());
                y += 16.0;
                let field = Rect::from_min_size(Pos2::new(x, y), egui::vec2(rect.width() - 40.0, 36.0));
                let focused = ui.memory(|m| m.has_focus(input_id));
                rounded_fill(&p, field, 10.0, t.input_bg.with_a(230), Some(if focused { t.accent.with_a(150) } else { t.border_strong.with_a(170) }));
                if !self.modal_focus {
                    ui.memory_mut(|m| m.request_focus(input_id));
                    self.modal_focus = true;
                }
                let edit_rect = field.shrink2(egui::vec2(10.0, 2.0));
                let edit = egui::TextEdit::singleline(&mut name)
                    .id(input_id)
                    .frame(false)
                    .desired_width(edit_rect.width())
                    .font(FontId::new(13.5, freg()))
                    .text_color(t.text.c())
                    .hint_text(egui::RichText::new("Nome da playlist").color(t.text3.c()));
                let resp = ui.put(edit_rect, edit);
                if resp.changed() {
                    match &mut self.modal {
                        Some(Modal::NewPlaylist { name: n, .. }) => *n = name.clone(),
                        Some(Modal::RenamePlaylist { name: n, .. }) => *n = name.clone(),
                        _ => {}
                    }
                }
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter {
                    confirm = true;
                }
                let _ = y;
            }
            Modal::ClearLibrary => {
                let msg = "Remover todas as músicas da biblioteca do Fedra Music? (Seus arquivos no PC não serão apagados.)";
                let mut job = egui::text::LayoutJob::simple(msg.to_string(), FontId::new(13.0, freg()), t.text2.c(), rect.width() - 40.0);
                job.wrap.max_width = rect.width() - 40.0;
                let gal = p.layout_job(job);
                p.galley(Pos2::new(x, y - 4.0), gal, t.text2.c());
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter {
                    confirm = true;
                }
            }
        }

        // buttons
        let btn_y = rect.bottom() - 20.0 - 34.0;
        let is_danger = matches!(self.modal, Some(Modal::ClearLibrary));
        let ok_label = match &self.modal {
            Some(Modal::NewPlaylist { .. }) => "Criar",
            Some(Modal::RenamePlaylist { .. }) => "Salvar",
            _ => "Limpar",
        };
        let ok_icon: Option<&str> = if is_danger { Some("trash") } else { None };
        let ok_w = 108.0;
        let ok_r = Rect::from_min_size(Pos2::new(rect.right() - 20.0 - ok_w, btn_y), egui::vec2(ok_w, 34.0));
        let cancel_r = Rect::from_min_size(Pos2::new(ok_r.left() - 8.0 - 100.0, btn_y), egui::vec2(100.0, 34.0));
        let can_ok = match &self.modal {
            Some(Modal::NewPlaylist { name, .. }) | Some(Modal::RenamePlaylist { name, .. }) => !name.trim().is_empty(),
            _ => !self.tracks.is_empty(),
        };
        if pill_button(ui, "modal_cancel", cancel_r, "Cancelar", None, PillStyle::Normal, true, &t) {
            cancel = true;
        }
        let ok_style = if is_danger { PillStyle::Danger } else { PillStyle::Primary };
        if pill_button(ui, "modal_ok", ok_r, ok_label, ok_icon, ok_style, can_ok, &t) {
            confirm = true;
        }
        if blocker_clicked_outside(ui, &blocker, &[rect]) {
            close_now = true;
        }
        if cancel || close_now {
            self.modal = None;
            return;
        }
        if confirm && can_ok {
            match self.modal.clone() {
                Some(Modal::NewPlaylist { initial, name }) => {
                    self.create_playlist(&name, initial);
                    self.modal = None;
                }
                Some(Modal::RenamePlaylist { id, name }) => {
                    self.rename_playlist(&id, &name);
                    self.modal = None;
                }
                Some(Modal::ClearLibrary) => {
                    let ctx = ui.ctx().clone();
                    self.clear_library(&ctx);
                    self.modal = None;
                }
                None => {}
            }
        }
    }

    // ------------------------------------------------------------ toast
    fn draw_toast(&mut self, ui: &mut Ui, full: Rect, dock: Rect) {
        let Some((msg, _)) = self.toast.clone() else { return };
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let max_w = (full.width() - 80.0).max(200.0);
        let gal = p.layout(msg.clone(), FontId::new(12.5, freg()), t.text.c(), max_w - 32.0);
        let w = (gal.size().x + 32.0).min(max_w);
        let h = gal.size().y + 18.0;
        let rect = Rect::from_center_size(Pos2::new(full.center().x, dock.top() - 14.0 - h / 2.0), egui::vec2(w, h));
        for (spread, av) in [(10.0f32, 24u8), (4.0, 34)] {
            let r2 = rect.expand(spread * 0.5).translate(egui::vec2(0.0, 3.0));
            p.rect_filled(r2, CornerRadius::same(16), Color32::from_black_alpha(av));
        }
        rounded_fill(&p, rect, 14.0, panel_fill(&t).with_a(246), Some(t.border_strong.with_a(200)));
        p.galley(Pos2::new(rect.center().x - gal.size().x / 2.0, rect.center().y - gal.size().y / 2.0), gal, t.text.c());
    }
}
