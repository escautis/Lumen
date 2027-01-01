//! Mini player pop-up da bandeja: um cartão compacto com a capa da faixa atual,
//! "tocando agora", título, artista, anterior / tocar-pausar / próxima e a
//! minutagem. É uma janela própria, sem decoração, sempre no topo, transparente
//! (cantos arredondados) e posicionada perto do ícone da bandeja. Quando o
//! backend não tem janela nativa (harness de testes), o mesmo cartão é pintado
//! como sobreposição no contexto atual.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, Context, CornerRadius, Frame, Id, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, ViewportBuilder, ViewportCommand, ViewportId};

use crate::audio::PlayState;
use crate::icons::paint_icon;
use crate::theme::{black, white, Rgba, Theme};
use crate::widgets::{draw_text, elide, freg, fsemi, fmt_time, paint_cover};
use crate::App;

/// Tamanho da janela do pop-up (inclui a margem transparente para a sombra).
pub const MINI_W: f32 = 356.0;
pub const MINI_H: f32 = 128.0;
/// Margem transparente ao redor do cartão (espaço para a sombra).
const INSET: f32 = 8.0;
/// Tempo que o pop-up espera antes de fechar ao perder o foco. Um clique no
/// ícone da bandeja tira o foco e chega como mensagem logo em seguida; a
/// pequena carência permite tratar esse caso como alternância (fechar) em vez
/// de "fechou por foco e reabriu".
const BLUR_GRACE: Duration = Duration::from_millis(300);

/// Estado do mini player controlado pelo `App` (também exposto no harness).
#[derive(Default)]
pub struct MiniState {
    pub open: bool,
    /// Retângulo físico do ícone da bandeja no último clique (l, t, r, b).
    pub anchor: Option<[f32; 4]>,
    /// Posição externa da janela do pop-up, em pontos lógicos.
    pub pos: Option<Pos2>,
    /// Clique esquerdo na bandeja aguardando para distinguir de duplo clique.
    pub pending: Option<(Instant, Option<[f32; 4]>)>,
    /// Instante em que o pop-up perdeu o foco (fecha depois da carência).
    pub blur_at: Option<Instant>,
    pub was_focused: bool,
    pub focused: bool,
    /// Último fechamento (para não reabrir no mesmo clique que fechou).
    pub closed_at: Option<Instant>,
    pub closed_blur: bool,
    /// Instante do último duplo clique (ignora o clique que vem depois).
    pub last_double: Option<Instant>,
    /// Janela do pop-up já criada (oculta) e liberada para aparecer no frame
    /// seguinte, já com tamanho e posição corretos (sem piscar no lugar errado).
    pub revealed: bool,
    /// Pedido de foco para o viewport do pop-up já foi enviado.
    pub focus_sent: bool,
    /// Transparência DWM já reaplicada com a janela visível.
    pub transparent_fixed: bool,
}

/// Fecha o pop-up registrando se foi por perda de foco.
pub fn close_mini(app: &mut App, by_blur: bool) {
    if !app.mini.open {
        return;
    }
    let now = Instant::now();
    app.mini.open = false;
    app.mini.blur_at = None;
    app.mini.was_focused = false;
    app.mini.focused = false;
    app.mini.revealed = false;
    app.mini.focus_sent = false;
    app.mini.transparent_fixed = false;
    app.mini.closed_at = Some(now);
    app.mini.closed_blur = by_blur;
}

/// Calcula a posição (em pontos lógicos) do pop-up a partir do retângulo físico
/// do ícone da bandeja. Fica acima do ícone quando a barra de tarefas está
/// embaixo (ou abaixo, se estiver em cima), centralizado e preso à área útil.
pub fn mini_position(rect: Option<[f32; 4]>, ppp: f32, monitor: Option<egui::Vec2>, work_phys: Option<[f32; 4]>) -> Pos2 {
    let ppp = ppp.max(0.5);
    let (left, top, right, bottom) = if let Some(w) = work_phys {
        (w[0] / ppp, w[1] / ppp, w[2] / ppp, w[3] / ppp)
    } else {
        let m = monitor.unwrap_or(egui::vec2(1920.0, 1080.0));
        (0.0, 0.0, m.x, m.y)
    };
    let margin = 6.0f32;
    let gap = 10.0f32;
    let (x, y) = if let Some(r) = rect {
        let cx = (r[0] + r[2]) * 0.5 / ppp;
        let icon_top = r[1] / ppp;
        let icon_bottom = r[3] / ppp;
        let x = (cx - MINI_W * 0.5).clamp(left + margin, (right - MINI_W - margin).max(left + margin));
        let icon_mid = (icon_top + icon_bottom) * 0.5;
        let y = if icon_mid > (top + bottom) * 0.5 {
            icon_top - MINI_H - gap
        } else {
            icon_bottom + gap
        };
        let y = y.clamp(top + margin, (bottom - MINI_H - margin).max(top + margin));
        (x, y)
    } else {
        let x = (right - MINI_W - 14.0).max(left + margin);
        let y = (bottom - MINI_H - 10.0).max(top + margin);
        (x, y)
    };
    Pos2::new(x, y)
}

/// Desenha o pop-up quando aberto. Em uma janela real usa um viewport imediato
/// próprio (janela separada, sem decoração e transparente); no harness pinta o
/// mesmo cartão como sobreposição centralizada.
pub fn draw_mini_window(app: &mut App, ctx: &Context) {
    if !app.mini.open {
        return;
    }
    if crate::app::has_real_window() && !app.mini_overlay {
        let vid = ViewportId::from_hash_of("fedra_mini_player");
        let pos = app.mini.pos.unwrap_or_else(|| Pos2::new(80.0, 80.0));
        // Cria a janela oculta no primeiro frame (já com tamanho e posição
        // pedidos) e só a mostra no frame seguinte, depois de desenhar o
        // conteúdo: criar visível faz o Windows exibir por um instante o
        // tamanho/posição padrão antes de aplicar o nosso.
        let builder = ViewportBuilder::default()
            .with_title("Fedra Mini")
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(app.mini.revealed)
            .with_transparent(true)
            .with_taskbar(false)
            .with_always_on_top()
            .with_active(true)
            .with_inner_size([MINI_W, MINI_H])
            .with_min_inner_size([MINI_W, MINI_H])
            .with_max_inner_size([MINI_W, MINI_H])
            .with_position(pos);
        ctx.show_viewport_immediate(vid, builder, |cctx, _class| {
            draw_mini_in_viewport(app, cctx);
        });
        if app.mini.open && !app.mini.revealed {
            // Antes de aparecer, marca a janela como ferramenta: além de
            // ficar fora da barra de tarefas/Alt+Tab, evita que animações de
            // abertura de janela (inclusive mods de terceiros) a cubram com
            // uma cortina escura por alguns instantes.
            crate::app::mark_mini_toolwindow();
            app.mini.revealed = true;
            ctx.request_repaint();
        }
        if !app.mini.open {
            // remova a janela já no próximo frame do root
            ctx.request_repaint();
        }
    } else {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close_mini(app, false);
            return;
        }
        let screen = ctx.screen_rect();
        let win = Rect::from_center_size(screen.center(), egui::vec2(MINI_W, MINI_H));
        egui::Area::new(Id::new("fedra_mini_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::hover());
                draw_mini_card(app, ui, win);
            });
    }
}

/// Um frame do viewport próprio do pop-up: foco, Esc, fechar e desenho.
fn draw_mini_in_viewport(app: &mut App, ctx: &Context) {
    let now = Instant::now();
    if ctx.input(|i| i.key_pressed(Key::Escape)) || ctx.input(|i| i.viewport().close_requested()) {
        close_mini(app, false);
        return;
    }
    // No primeiro frame visível pede o foco (o comando é aplicado no fim do
    // frame, depois que a janela já está na tela e posicionada).
    if app.mini.revealed && !app.mini.focus_sent {
        app.mini.focus_sent = true;
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }
    // Reaplica a transparência real (cantos e sombra) que o winit não mantém
    // quando a janela nasce oculta — só depois que ela está de fato visível
    // para o DWM.
    if app.mini.revealed && !app.mini.transparent_fixed && crate::app::mini_window_shown() {
        app.mini.transparent_fixed = true;
        crate::app::fix_mini_transparency();
    }
    let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
    app.mini.focused = focused;
    if focused {
        app.mini.was_focused = true;
        app.mini.blur_at = None;
    } else if app.mini.was_focused {
        let blur = *app.mini.blur_at.get_or_insert(now);
        if now.duration_since(blur) >= BLUR_GRACE {
            close_mini(app, true);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(70));
    }
    egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
        let area = ui.max_rect();
        ui.allocate_rect(area, Sense::hover());
        let win = Rect::from_center_size(area.center(), egui::vec2(MINI_W, MINI_H));
        draw_mini_card(app, ui, win);
    });
}

/// Pinta o cartão do mini player dentro de `win` (janela de MINI_W x MINI_H).
fn draw_mini_card(app: &mut App, ui: &mut Ui, win: Rect) {
    let t: Theme = app.theme.clone();
    let p = ui.painter().clone();
    let card = Rect::from_min_max(win.min + egui::vec2(INSET, INSET), win.max - egui::vec2(INSET, INSET));
    if card.width() < 120.0 || card.height() < 70.0 {
        return;
    }

    // ---- sombra suave + cartão arredondado (fundo do app, como o player aberto)
    for (grow, a) in [(6.0f32, 10u8), (4.0, 18), (2.0, 28)] {
        p.rect_filled(card.expand(grow), CornerRadius::same((16.0 + grow) as u8), Color32::from_black_alpha(if t.dark { a + 10 } else { a + 4 }));
    }
    let bg = if t.dark { Rgba::new(19, 19, 23, 250) } else { Rgba::new(252, 252, 253, 250) };
    let border = if t.dark { white(34) } else { black(26) };
    p.rect_filled(card, CornerRadius::same(16), bg.c());
    p.rect_stroke(card.shrink(0.5), CornerRadius::same(16), Stroke::new(1.0, border.c()), StrokeKind::Inside);

    let current = app.index.get(&app.current_key).copied();
    let tr = current.map(|i| app.tracks[i].clone());
    let has_tracks = !app.tracks.is_empty();
    let (title, artist) = match &tr {
        Some(tr) => (tr.title.clone(), tr.display_artist()),
        None => ("Nada tocando".to_string(), "Fedra Music".to_string()),
    };

    // ---- capa da faixa atual
    let cover_s = 78.0f32;
    let cov = Rect::from_min_size(Pos2::new(card.left() + 12.0, card.center().y - cover_s * 0.5), egui::vec2(cover_s, cover_s));
    let tex = tr.as_ref().and_then(|tr| app.covers.get(&tr.path, 128));
    paint_cover(&p, cov, 12.0, tex.as_ref(), app.default_cover.as_ref(), &t);
    let cov_border = if t.dark { white(28) } else { black(28) };
    p.rect_stroke(cov.shrink(0.5), CornerRadius::same(12), Stroke::new(1.0, cov_border.c()), StrokeKind::Inside);

    let tx = cov.right() + 12.0;
    let rx = card.right() - 12.0;
    let text_w = (rx - tx).max(40.0);

    // ---- "tocando agora" + botão fechar
    let label_col = if t.dark { t.accent_hi } else { t.accent_strong };
    let label_y = card.top() + 16.0;
    draw_text(&p, Pos2::new(tx, label_y), Align2::LEFT_CENTER, "TOCANDO AGORA", 8.5, fsemi(), label_col.c());

    let close_r = Rect::from_center_size(Pos2::new(card.right() - 18.0, label_y), egui::vec2(22.0, 22.0));
    let close_resp = ui.interact(close_r, Id::new("mini_close"), Sense::click());
    if close_resp.hovered() {
        p.circle_filled(close_r.center(), 11.0, if t.dark { white(20).c() } else { black(14).c() });
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let close_col = if close_resp.hovered() { t.text } else { t.text3 };
    paint_icon(&p, "close", Rect::from_center_size(close_r.center(), egui::vec2(10.0, 10.0)), close_col.c(), 1.6);
    if close_resp.clicked() {
        close_mini(app, false);
        return;
    }

    // ---- título e artista
    let title_y = card.top() + 36.0;
    let art_y = card.top() + 55.5;
    let title_s = 14.5;
    let art_s = 11.5;
    let art_col = if t.dark { Rgba::rgb(140, 139, 147) } else { t.text3 };
    let title_txt = elide(&p, &title, title_s, fsemi(), text_w);
    let art_txt = elide(&p, &artist, art_s, freg(), text_w);
    draw_text(&p, Pos2::new(tx, title_y), Align2::LEFT_CENTER, &title_txt, title_s, fsemi(), t.text.c());
    draw_text(&p, Pos2::new(tx, art_y), Align2::LEFT_CENTER, &art_txt, art_s, freg(), art_col.c());

    // ---- controles: anterior, tocar/pausar, próxima + minutagem
    let ctl_cy = card.top() + 85.0;
    let prev_c = Pos2::new(tx + 13.0, ctl_cy);
    let play_c = Pos2::new(tx + 48.0, ctl_cy);
    let next_c = Pos2::new(tx + 83.0, ctl_cy);
    let prev_r = Rect::from_center_size(prev_c, egui::vec2(26.0, 26.0));
    let play_r = Rect::from_center_size(play_c, egui::vec2(32.0, 32.0));
    let next_r = Rect::from_center_size(next_c, egui::vec2(26.0, 26.0));

    // prev / next
    let side_btn = |ui: &mut Ui, rect: Rect, id: &'static str, icon: &str| -> bool {
        let resp = ui.interact(rect, Id::new(id), if has_tracks { Sense::click() } else { Sense::hover() });
        let hovered = has_tracks && resp.hovered();
        if hovered {
            p.circle_filled(rect.center(), rect.width() * 0.5, if t.dark { white(22).c() } else { black(14).c() });
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let col = if !has_tracks {
            t.text3.with_a(110)
        } else if hovered {
            t.text
        } else {
            t.text2
        };
        paint_icon(&p, icon, Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)), col.c(), 1.8);
        has_tracks && resp.clicked()
    };
    let prev_clicked = side_btn(ui, prev_r, "mini_prev", "prev");
    let next_clicked = side_btn(ui, next_r, "mini_next", "next");

    // play / pause: mesma linguagem do botão central do player aberto
    let st = app.audio.state();
    let playing = st == PlayState::Playing;
    {
        let resp = ui.interact(play_r, Id::new("mini_play"), if has_tracks { Sense::click() } else { Sense::hover() });
        let enabled = has_tracks;
        let hovered = enabled && resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let scale = if pressed { 0.94 } else if hovered { 1.05 } else { 1.0 };
        let r = Rect::from_center_size(play_r.center(), play_r.size() * scale);
        let center = r.center();
        let rad = r.width() * 0.5;
        p.circle_filled(center + egui::vec2(0.0, 2.0), rad + 0.5, Color32::from_black_alpha(if t.dark { 90 } else { 36 }));
        let mut fill = t.play_bg;
        if !enabled {
            fill = fill.with_a(120);
        } else if hovered {
            fill = if t.dark { Rgba::rgb(36, 33, 41) } else { t.surface_hover };
        }
        p.circle_filled(center, rad, fill.c());
        let ring = if !enabled {
            t.border_strong.with_a(120)
        } else if hovered {
            t.accent_strong
        } else if t.dark {
            white(166)
        } else {
            black(70)
        };
        p.circle_stroke(center, rad - 0.5, Stroke::new(1.0, ring.c()));
        let fg = if enabled { t.play_fg } else { t.play_fg.with_a(120) };
        let icon_off = if playing { 0.0 } else { 0.7 };
        paint_icon(&p, if playing { "pause" } else { "play" }, Rect::from_center_size(center + egui::vec2(icon_off, 0.0), egui::vec2(14.0, 14.0)), fg.c(), 1.9);
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if enabled && resp.clicked() {
            let c = ui.ctx().clone();
            app.toggle_play(&c);
        }
    }

    // minutagem
    let dur_ms = app.audio.duration_ms();
    let pos_ms = app.audio.position_ms();
    let pos_s = pos_ms as f64 / 1000.0;
    let dur_s = if dur_ms > 0 {
        dur_ms as f64 / 1000.0
    } else {
        tr.as_ref().map(|tr| tr.duration).unwrap_or(0.0)
    };
    let time_txt = format!("{} / {}", fmt_time(pos_s), fmt_time(dur_s));
    let time_x = tx + 108.0;
    let time_col = if t.dark { Rgba::rgb(148, 147, 155) } else { t.text3 };
    if time_x + 10.0 < rx {
        draw_text(&p, Pos2::new(time_x, ctl_cy), Align2::LEFT_CENTER, &time_txt, 10.5, freg(), time_col.c());
    }

    if prev_clicked {
        let c = ui.ctx().clone();
        app.prev_track(&c);
    }
    if next_clicked {
        let c = ui.ctx().clone();
        app.next_track(&c, false);
    }
}
