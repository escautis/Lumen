//! Top bar: brand, history navigation, search box, window controls and
//! frameless-window dragging.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, ViewportCommand};

use crate::backdrop::gradient_rect;
use crate::icons::paint_icon;
use crate::theme::{black, white};
use crate::widgets::{draw_text, fbold, freg, text_width};
use crate::App;

impl App {
    pub fn draw_topbar(&mut self, ui: &mut Ui, rect: Rect) {
        let t = self.theme.clone();
        let p = ui.painter().clone();
        let compact = self.window_rect.width() <= crate::ui::COMPACT_W;
        let cy = rect.center().y;

        // ---- drag / double click on empty areas
        let drag = ui.interact(rect, Id::new("topbar_drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // ---- bottom hairline
        let line = if t.dark { white(14) } else { black(16) };
        p.rect_filled(
            Rect::from_min_size(Pos2::new(rect.left(), rect.bottom() - 1.0), egui::vec2(rect.width(), 1.0)),
            0.0,
            line.c(),
        );

        // ---- brand (image mark + wordmark)
        let pad = if compact { 13.0 } else { 24.0 };
        let mark_s = if compact { 32.0 } else { 35.0 };
        let mut x = rect.left() + pad;
        let mark = Rect::from_center_size(Pos2::new(x + mark_s / 2.0, cy), egui::vec2(mark_s, mark_s));
        // soft drop shadow under the mark
        p.rect_filled(mark.translate(egui::vec2(0.0, 4.0)).expand(1.5), CornerRadius::same(12), Color32::from_black_alpha(if t.dark { 95 } else { 45 }));
        if let Some(tex) = &self.brand {
            p.image(
                tex.id(),
                mark,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            p.rect_filled(mark, CornerRadius::same(11), black(255).c());
            paint_icon(&p, "note", mark.shrink(mark_s * 0.28), t.text.c(), 1.6);
        }
        p.rect_stroke(
            mark.shrink(0.5),
            CornerRadius::same(11),
            Stroke::new(1.0, white(if t.dark { 38 } else { 28 }).c()),
            StrokeKind::Inside,
        );
        x = mark.right() + 10.0;
        let title = "Fedra";
        let title_s = if compact { 16.0 } else { 18.0 };
        draw_text(&p, Pos2::new(x, cy), Align2::LEFT_CENTER, title, title_s, fbold(), t.text.c());
        let title_w = text_width(&p, title, title_s, fbold());
        let brand_w = (mark_s + 10.0 + title_w).max(if compact { 0.0 } else { 124.0 });
        x = rect.left() + pad + brand_w + if compact { 11.0 } else { 23.0 };

        // ---- back / forward
        if !compact {
            let can_back = self.nav_idx > 0;
            let can_fwd = self.nav_idx + 1 < self.nav_hist.len();
            let back_r = Rect::from_center_size(Pos2::new(x + 18.0, cy), egui::vec2(36.0, 36.0));
            if crate::widgets::icon_button(ui, "nav_back", back_r, "back", 18.0, "Voltar", false, false, can_back, &t) {
                self.nav_back();
            }
            let fwd_r = Rect::from_center_size(Pos2::new(back_r.right() + 4.0 + 18.0, cy), egui::vec2(36.0, 36.0));
            if crate::widgets::icon_button(ui, "nav_fwd", fwd_r, "fwd", 18.0, "Avançar", false, false, can_fwd, &t) {
                self.nav_forward();
            }
            x = fwd_r.right() + 23.0;
        }

        // ---- window controls (right)
        let right_pad = rect.right() - pad;
        let close_r = Rect::from_center_size(Pos2::new(right_pad - 15.0, cy), egui::vec2(30.0, 30.0));
        let max_r = Rect::from_center_size(Pos2::new(close_r.left() - 5.0 - 15.0, cy), egui::vec2(30.0, 30.0));
        let min_r = Rect::from_center_size(Pos2::new(max_r.left() - 5.0 - 15.0, cy), egui::vec2(30.0, 30.0));
        let help_r = Rect::from_center_size(Pos2::new(min_r.left() - 5.0 - 15.0, cy), egui::vec2(30.0, 30.0));
        if crate::widgets::icon_button(
            ui,
            "win_help",
            help_r,
            "help",
            17.0,
            "Atalhos de teclado (?)",
            self.shortcuts_open,
            false,
            true,
            &t,
        ) {
            self.shortcuts_open = !self.shortcuts_open;
        }
        {
            let resp = ui.interact(close_r, Id::new("win_close"), Sense::click());
            if resp.hovered() {
                p.rect_filled(close_r, CornerRadius::same(11), t.danger.with_a(215).c());
            }
            let col = if resp.hovered() { Color32::WHITE } else { t.text3.c() };
            paint_icon(&p, "close", Rect::from_center_size(close_r.center(), egui::vec2(17.0, 17.0)), col, 1.5);
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        {
            if crate::widgets::icon_button(ui, "win_min", min_r, "minimize", 17.0, "Minimizar", false, false, true, &t) {
                ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            let maxed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            if crate::widgets::icon_button(ui, "win_max", max_r, "expand", 16.0, if maxed { "Restaurar" } else { "Maximizar" }, false, false, true, &t) {
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maxed));
            }
        }

        // ---- search box
        let avail = (help_r.left() - 12.0 - (x + 4.0)).max(0.0);
        let want = if compact { avail } else { (rect.width() * 0.35).min(340.0).min(avail) };
        if want > 90.0 {
            let search = Rect::from_min_size(Pos2::new(x + 4.0, cy - 19.5), egui::vec2(want, 39.0));
            self.draw_search(ui, search, &t);
        }
    }

    fn draw_search(&mut self, ui: &mut Ui, rect: Rect, t: &crate::theme::Theme) {
        let p = ui.painter().clone();
        let edit_id = Id::new("search_edit");
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let cr = CornerRadius::same(12);
        let fill = if t.dark {
            if focused { white(14) } else { white(12) }
        } else if focused {
            black(16)
        } else {
            black(11)
        };
        p.rect_filled(rect, cr, fill.c());
        let bc = if focused { t.accent.with_a(140) } else { t.border.with_a(if t.dark { 150 } else { 200 }) };
        p.rect_stroke(rect.shrink(0.5), cr, Stroke::new(1.0, bc.c()), StrokeKind::Inside);
        let _ = gradient_rect;

        let sc = t.text3;
        paint_icon(&p, "search", Rect::from_center_size(Pos2::new(rect.left() + 20.5, rect.center().y), egui::vec2(17.0, 17.0)), sc.c(), 1.45);

        let has_text = !self.search.is_empty();
        let text_right = rect.right() - if has_text { 32.0 } else { 12.0 };
        let text_rect = Rect::from_min_max(Pos2::new(rect.left() + 39.0, rect.top() + 1.0), Pos2::new(text_right, rect.bottom() - 1.0));
        let hint = "Buscar músicas, artistas...";
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(edit_id)
            .frame(false)
            .desired_width(text_rect.width())
            .font(FontId::new(13.0, freg()))
            .text_color(t.text.c())
            .hint_text(egui::RichText::new(hint).color(t.text_dim.c()).font(FontId::new(13.0, freg())));
        let resp = ui.put(text_rect, edit);
        if resp.has_focus() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if has_text {
            let cr_r = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), egui::vec2(22.0, 22.0));
            let resp = ui.interact(cr_r, Id::new("search_clear"), Sense::click());
            let col = if resp.hovered() { t.text } else { t.text3 };
            paint_icon(&p, "close", Rect::from_center_size(cr_r.center(), egui::vec2(12.0, 12.0)), col.c(), 1.4);
            if resp.clicked() {
                self.search.clear();
            }
        }
    }
}
