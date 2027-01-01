//! Hero visualizer: soft radial halo + reactive "waves" painted around the
//! artwork disc. The waves read the live analyzer (FFT band levels for the
//! outer/inner rings, oscilloscope waveform for the middle ring) and take
//! their colours from the cover art of the playing track.

use eframe::egui::{self, Pos2};

use crate::library::Track;
use crate::spectrum::{Analyzer, BANDS, WAVE_N};
use crate::theme::{Rgba, Theme};
use crate::App;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

pub struct WaveColors {
    pub primary: Rgba,
    pub secondary: Rgba,
}

/// Resolve the wave palette: cover art colours of the current track when the
/// artwork is colourful, otherwise the UI accent.
pub fn wave_colors(app: &App, tr: Option<&Track>, t: &Theme) -> WaveColors {
    let accent = Rgba::parse(&app.accent_color).unwrap_or(t.accent);
    let pal = tr.and_then(|tr| app.covers.palette(&tr.path));
    let (mut primary, mut secondary) = match pal {
        Some(p) => (p.primary, p.secondary),
        None => (accent, accent.mix(Rgba::rgb(255, 255, 255), 0.45)),
    };
    if !t.dark {
        // darker / deeper tones so the waves read on the light glass
        primary = primary.mix(Rgba::rgb(30, 24, 52), 0.24);
        secondary = secondary.mix(Rgba::rgb(30, 24, 52), 0.30);
    }
    WaveColors { primary, secondary }
}

/// Soft radial halo behind the artwork: elliptical vertex-coloured fan whose
/// alpha follows the reference radial-gradient, breathing while playing and
/// tinted with the current artwork colour.
pub fn paint_halo(p: &egui::Painter, c: Pos2, w: f32, h: f32, playing: bool, time: f32, light: bool, tint: Rgba) {
    let k = (w / 590.0).max(0.35);
    let breathe = 0.5 + 0.5 * (time * TAU / 2.1).sin();
    let scale = if playing { 1.01 + 0.09 * breathe } else { 1.0 };
    let op = (if playing { 0.53 + 0.41 * breathe } else { 0.76 }) * if light { 0.55 } else { 1.0 };
    // CSS radial-gradient(circle farthest-corner): gradient radius reaches the
    // stage corner, scaled 1.06 by the halo's inset transform.
    let base_r = (w * 0.5).hypot(h * 0.5) * 1.06 * scale;
    let hi = tint.mix(Rgba::rgb(255, 255, 255), 0.20);
    let lo = tint.mix(Rgba::rgb(0, 0, 0), 0.10);
    // (radius fraction of base_r, colour, alpha before opacity)
    let stops: [(f32, Rgba, f32); 5] = [
        (0.0, tint, 0.035),
        (0.22, tint, 0.035),
        (0.39, hi, 0.16),
        (0.50, lo, 0.12),
        (0.70, lo, 0.0),
    ];
    let seg = 64usize;
    let mut mesh = egui::Mesh::default();
    let col_of = |s: &(f32, Rgba, f32)| -> egui::Color32 {
        let a = (s.2 * op * 255.0).clamp(0.0, 255.0) as u8;
        s.1.with_a(a).c()
    };
    mesh.colored_vertex(c, col_of(&stops[0]));
    for s in stops.iter().skip(1) {
        let r = base_r * s.0;
        let col = col_of(s);
        for i in 0..seg {
            let a = i as f32 / seg as f32 * TAU;
            mesh.colored_vertex(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r), col);
        }
    }
    // soft outer skirt (blur tail, filter: blur(17px)): transparent ring beyond the last stop
    let skirt_r = base_r * 0.70 + 17.0 * k;
    let skirt = egui::Color32::from_rgba_premultiplied(0, 0, 0, 0);
    for i in 0..seg {
        let a = i as f32 / seg as f32 * TAU;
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

/// Paint the three reactive waves around the artwork disc.
pub fn paint_waves(
    p: &egui::Painter,
    a: &Analyzer,
    c: Pos2,
    disc_r: f32,
    stage_w: f32,
    stage_h: f32,
    playing: bool,
    time: f32,
    light: bool,
    col: &WaveColors,
) {
    let k = (stage_w / 590.0).clamp(0.42, 1.25);
    let space = (stage_h * 0.5 - disc_r - 5.0).max(16.0);
    if space < 8.0 {
        return;
    }
    let level = a.level.clamp(0.0, 1.0);
    let bass = a.bass.clamp(0.0, 1.0);
    let mid = a.mid.clamp(0.0, 1.0);
    let treble = a.treble.clamp(0.0, 1.0);
    let breathe = if playing { 0.5 + 0.5 * (time * TAU / 2.6).sin() } else { 0.0 };
    let shift = space * (0.028 * level + 0.012 * breathe * level);
    let glow_scale = if light { 0.55 } else { 1.0 };
    let main_a = if light { 224.0 } else { 240.0 };

    let n = 200usize;
    let ang0 = -PI * 0.5; // first point at 12 o'clock, going clockwise

    // ---------------- inner wave: treble ripple hugging the disc
    {
        let base = disc_r + space * 0.13 + shift;
        let amp = space * 0.062 * (0.40 + 0.60 * treble.max(mid * 0.8));
        let mut pts: Vec<Pos2> = Vec::with_capacity(n);
        let mut radii: Vec<f32> = Vec::with_capacity(n);
        let mut uvs: Vec<f32> = Vec::with_capacity(n);
        let mut lives: Vec<f32> = Vec::with_capacity(n);
        for i in 0..n {
            let ang = ang0 + i as f32 * TAU / n as f32;
            let rel = wrap_pi(ang - PI * 0.5); // 0 at the bottom (bass side)
            let u = (rel.abs() / PI).clamp(0.0, 1.0); // 0 bottom -> 1 top
            let live = band_frac(&a.bands, 28.0, (BANDS - 1) as f32, u);
            let rest = 0.5 - 0.5 * (u * TAU * 2.0).cos();
            let disp = (0.30 * rest + 1.10 * live).min(1.6);
            let r = base + amp * disp;
            radii.push(r);
            pts.push(c + egui::vec2(ang.cos(), ang.sin()) * r);
            uvs.push(u);
            lives.push(live);
        }
        paint_fill(p, c, &radii, base, ang0, &|i| {
            col.secondary.mix(col.primary, 0.25 + 0.55 * uvs[i]).mix(Rgba::rgb(255, 255, 255), 0.10 * lives[i])
        }, ((12.0 + 24.0 * level) * glow_scale) as u8);
        paint_wave_strip(
            p,
            &pts,
            1.7 * k,
            &|i| col.secondary.mix(col.primary, 0.20 + 0.65 * uvs[i]).mix(Rgba::rgb(255, 255, 255), 0.08 + 0.20 * lives[i]),
            ((9.0 + 20.0 * level) * glow_scale) as u8,
            ((26.0 + 30.0 * level) * glow_scale) as u8,
            (main_a - 18.0) as u8,
        );
    }

    // ---------------- middle wave: live oscilloscope waveform (mirrored)
    {
        let base = disc_r + space * 0.40 + shift;
        let amp = space * 0.18 * (0.50 + 0.50 * level);
        let mut pts: Vec<Pos2> = Vec::with_capacity(n);
        let mut radii: Vec<f32> = Vec::with_capacity(n);
        let mut amps_v: Vec<f32> = Vec::with_capacity(n);
        let mut ms: Vec<f32> = Vec::with_capacity(n);
        for i in 0..n {
            let ang = ang0 + i as f32 * TAU / n as f32;
            let t = i as f32 / n as f32;
            let m = 1.0 - (2.0 * t - 1.0).abs(); // 0 at top/bottom, 1 at the sides
            let x = m * (WAVE_N - 1) as f32;
            let wv = sample_wave(&a.wave, x);
            let rest = 0.5 - 0.5 * (m * TAU).cos(); // 0 top/bottom, 1 at sides
            let disp = 0.92 * wv + 0.12 * rest;
            let r = base + amp * disp;
            radii.push(r);
            pts.push(c + egui::vec2(ang.cos(), ang.sin()) * r);
            amps_v.push(wv.abs());
            ms.push(m);
        }
        paint_fill(p, c, &radii, base, ang0, &|i| {
            col.primary.mix(col.secondary, 0.30 + 0.40 * ms[i]).mix(Rgba::rgb(255, 255, 255), 0.22 * amps_v[i])
        }, ((10.0 + 22.0 * level) * glow_scale) as u8);
        paint_wave_strip(
            p,
            &pts,
            2.2 * k,
            &|i| col.secondary.mix(col.primary, 0.25 + 0.55 * ms[i]).mix(Rgba::rgb(255, 255, 255), 0.10 + 0.28 * amps_v[i]),
            ((11.0 + 24.0 * level) * glow_scale) as u8,
            ((30.0 + 34.0 * level) * glow_scale) as u8,
            main_a as u8,
        );
    }

    // ---------------- outer wave: FFT band curve (bass at bottom, treble at top)
    {
        let base = disc_r + space * 0.62 + shift;
        let live_scale = space * 0.24 * (0.35 + 0.65 * (0.55 * bass + 0.45 * mid).clamp(0.0, 1.0));
        let mut pts: Vec<Pos2> = Vec::with_capacity(n);
        let mut radii: Vec<f32> = Vec::with_capacity(n);
        let mut uvs: Vec<f32> = Vec::with_capacity(n);
        let mut lives: Vec<f32> = Vec::with_capacity(n);
        for i in 0..n {
            let ang = ang0 + i as f32 * TAU / n as f32;
            let rel = wrap_pi(ang - PI * 0.5); // 0 at the bottom (bass side)
            let u = (rel.abs() / PI).clamp(0.0, 1.0); // 0 bottom -> 1 top
            let live = band_frac(&a.bands, 0.0, (BANDS - 1) as f32, u);
            let rest = 0.5 - 0.5 * (u * TAU).cos(); // gentle lobes at the sides
            let ripple = 0.06 * treble * (u * TAU * 3.0 + time * 1.6).sin() * (u * PI).sin();
            let disp = (0.40 * rest + 0.96 * live + ripple).max(0.0);
            let r = base + live_scale * disp;
            radii.push(r);
            pts.push(c + egui::vec2(ang.cos(), ang.sin()) * r);
            uvs.push(u);
            lives.push(live);
        }
        paint_fill(p, c, &radii, base - space * 0.02, ang0, &|i| {
            col.primary.mix(col.secondary, 0.20 + 0.60 * uvs[i]).mix(Rgba::rgb(255, 255, 255), 0.08 * lives[i])
        }, ((14.0 + 32.0 * level) * glow_scale) as u8);
        paint_wave_strip(
            p,
            &pts,
            2.8 * k,
            &|i| col.primary.mix(col.secondary, 0.12 + 0.78 * uvs[i]).mix(Rgba::rgb(255, 255, 255), 0.06 + 0.16 * lives[i]),
            ((12.0 + 26.0 * level) * glow_scale) as u8,
            ((34.0 + 38.0 * level) * glow_scale) as u8,
            main_a as u8,
        );
    }
}

fn wrap_pi(mut a: f32) -> f32 {
    a = a - (a / TAU).round() * TAU;
    a
}

/// Smoothstep-interpolated band value in `[lo..hi]` at fraction `u`.
fn band_frac(bands: &[f32; BANDS], lo: f32, hi: f32, u: f32) -> f32 {
    let x = lo + (hi - lo) * u.clamp(0.0, 1.0);
    let i = (x.floor() as usize).min(BANDS - 1);
    let f = (x - i as f32).clamp(0.0, 1.0);
    let a = bands[i];
    let b = bands[(i + 1).min(BANDS - 1)];
    let sm = f * f * (3.0 - 2.0 * f);
    (a + (b - a) * sm).clamp(0.0, 1.0)
}

fn sample_wave(wave: &[f32; WAVE_N], x: f32) -> f32 {
    let x = x.clamp(0.0, (WAVE_N - 1) as f32);
    let i = x.floor() as usize;
    let f = x - i as f32;
    let a = wave[i.min(WAVE_N - 1)];
    let b = wave[(i + 1).min(WAVE_N - 1)];
    a + (b - a) * f
}

/// Closed strip along `pts` with per-vertex colours and constant width.
fn paint_closed_strip(p: &egui::Painter, pts: &[Pos2], width: f32, color_of: &dyn Fn(usize) -> Rgba) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    let half = width.max(0.8) * 0.5;
    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let next = pts[(i + 1) % n];
        let d = next - prev;
        let len = d.length();
        let nrm = if len > 1e-4 { egui::vec2(-d.y, d.x) / len } else { egui::vec2(0.0, 0.0) };
        let col = color_of(i).c();
        mesh.colored_vertex(pts[i] + nrm * half, col);
        mesh.colored_vertex(pts[i] - nrm * half, col);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let a = (i * 2) as u32;
        let b = a + 1;
        let c2 = (j * 2) as u32;
        let d2 = c2 + 1;
        mesh.add_triangle(a, b, c2);
        mesh.add_triangle(b, d2, c2);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Glow (two wide translucent passes) + crisp line for a closed wave.
fn paint_wave_strip(
    p: &egui::Painter,
    pts: &[Pos2],
    width: f32,
    color_of: &dyn Fn(usize) -> Rgba,
    glow_a: u8,
    mid_a: u8,
    main_a: u8,
) {
    paint_closed_strip(p, pts, width * 3.8, &|i| color_of(i).with_a(glow_a));
    paint_closed_strip(p, pts, width * 2.05, &|i| color_of(i).with_a(mid_a));
    paint_closed_strip(p, pts, width, &|i| color_of(i).with_a(main_a));
}

/// Filled ribbon between a baseline circle (`base_r`) and the wave radii,
/// fading from transparent at the baseline to the wave colour at the crest.
fn paint_fill(
    p: &egui::Painter,
    c: Pos2,
    radii: &[f32],
    base_r: f32,
    ang0: f32,
    color_of: &dyn Fn(usize) -> Rgba,
    alpha: u8,
) {
    let n = radii.len();
    if n < 3 || alpha == 0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for i in 0..n {
        let ang = ang0 + i as f32 * TAU / n as f32;
        let dir = egui::vec2(ang.cos(), ang.sin());
        let col = color_of(i);
        mesh.colored_vertex(c + dir * base_r, col.with_a(0).c());
        mesh.colored_vertex(c + dir * radii[i], col.with_a(alpha).c());
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let a = (i * 2) as u32;
        let b = a + 1;
        let c2 = (j * 2) as u32;
        let d2 = c2 + 1;
        mesh.add_triangle(a, c2, b);
        mesh.add_triangle(b, c2, d2);
    }
    p.add(egui::Shape::mesh(mesh));
}
