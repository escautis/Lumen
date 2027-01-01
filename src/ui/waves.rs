//! Hero visualizer: soft radial halo + a liquid, Trap Nation-style spectrum
//! painted around the artwork disc.
//!
//! The spectrum is a set of filled, smoothly blended radial waves that hug the
//! circular cover art. Every crest is driven by the live analyzer (mirrored
//! FFT bands for the low-end bulge / high-end shimmer plus the fixed-gain
//! oscilloscope waveform for the liquid relief), with no idle offset and no
//! breathing: when the music gets quiet or pauses, the wave retracts all the
//! way back to the rim of the disc. Colours come from the cover art and are
//! tuned per theme so bright artwork (yellow, for instance) still reads on the
//! light glass, where the waves also get a subtle dark contour.

use eframe::egui::{self, Pos2};

use crate::library::Track;
use crate::spectrum::{Analyzer, BANDS, WAVE_N};
use crate::theme::{Rgba, Theme};
use crate::App;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;
/// Ink used to deepen cover colours on the light theme (near-black with a
/// slight violet tint, so bright covers darken without losing their hue).
const LIGHT_INK: Rgba = Rgba::rgb(14, 12, 26);
/// Subtle contour colour drawn under the wave crests on the light theme.
const LIGHT_CONTOUR: Rgba = Rgba::new(20, 18, 34, 72);

pub struct WaveColors {
    pub primary: Rgba,
    pub secondary: Rgba,
}

/// Deepen a cover colour for the light theme according to its luminance so
/// bright artwork (e.g. yellow #F2C833) keeps contrast against the white glass.
/// Dark artwork and the dark theme are left untouched.
pub fn tune_wave_color(c: Rgba, dark: bool) -> Rgba {
    if dark {
        return c;
    }
    let l = c.luma().clamp(0.0, 1.0);
    let k = (0.14 + 0.42 * l).clamp(0.0, 0.56);
    c.mix(LIGHT_INK, k)
}

/// Resolve the wave palette: cover art colours of the current track when the
/// artwork is colourful, otherwise the UI accent.
pub fn wave_colors(app: &App, tr: Option<&Track>, t: &Theme) -> WaveColors {
    let accent = Rgba::parse(&app.accent_color).unwrap_or(t.accent);
    let pal = tr.and_then(|tr| app.covers.palette(&tr.path));
    let (primary, secondary) = match pal {
        Some(p) => (p.primary, p.secondary),
        None => (accent, accent.mix(Rgba::rgb(255, 255, 255), 0.45)),
    };
    WaveColors {
        primary: tune_wave_color(primary, t.dark),
        secondary: tune_wave_color(secondary, t.dark),
    }
}

/// Soft radial halo behind the artwork: elliptical vertex-coloured fan whose
/// alpha follows the reference radial-gradient, breathing while playing and
/// tinted with the current artwork colour. `animate = false` (reduce motion or
/// paused) keeps it completely still.
#[allow(clippy::too_many_arguments)]
pub fn paint_halo(p: &egui::Painter, c: Pos2, w: f32, h: f32, playing: bool, time: f32, light: bool, tint: Rgba, animate: bool) {
    let k = (w / 590.0).max(0.35);
    let pulse = playing && animate;
    let breathe = if pulse { 0.5 + 0.5 * (time * TAU / 2.1).sin() } else { 0.0 };
    let scale = if pulse { 1.01 + 0.09 * breathe } else { 1.0 };
    let op = (if pulse { 0.53 + 0.41 * breathe } else { 0.72 }) * if light { 0.55 } else { 1.0 };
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

/// Sample the mirrored spectrum + oscilloscope into a smooth radial profile.
/// `band_gain` and `wave_gain` scale the two contributions; `max_amp` is the
/// largest displacement above `rest_r` (so the crests can never outgrow the
/// stage). `wave_flip` mirrors the waveform top-to-bottom for the inner layer.
#[allow(clippy::too_many_arguments)]
fn liquid_profile(
    a: &Analyzer,
    n: usize,
    rest_r: f32,
    max_amp: f32,
    floor_r: f32,
    band_gain: f32,
    wave_gain: f32,
    u_span: (f32, f32),
    wave_flip: bool,
    time: f32,
    animate: bool,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let ang0 = -PI * 0.5;
    let level = a.level.clamp(0.0, 1.0);
    let mut raw = vec![0.0f32; n];
    let mut tones = vec![0.0f32; n];
    let mut bands_v = vec![0.0f32; n];
    for i in 0..n {
        let ang = ang0 + i as f32 * TAU / n as f32;
        let rel = wrap_pi(ang - PI * 0.5); // 0 at the bottom (bass side)
        let u = (rel.abs() / PI).clamp(0.0, 1.0); // 0 bottom -> 1 top
        let uu = (u_span.0 + (u_span.1 - u_span.0) * u).clamp(0.0, 1.0);
        let band = band_frac(&a.bands, 0.0, (BANDS - 1) as f32, uu);
        let t = i as f32 / n as f32;
        let m = 1.0 - (2.0 * t - 1.0).abs(); // 0 at top/bottom -> 1 at the sides
        let x = (if wave_flip { 1.0 - m } else { m }) * (WAVE_N - 1) as f32;
        let wv = sample_wave(&a.wave, x);
        // Liquid blend: FFT band body + live waveform relief. The mild curve
        // keeps moderate listening levels readable while staying strictly
        // proportional to the live signal (silence = zero displacement).
        let mut d = band_gain * band.powf(0.72) + wave_gain * wv;
        if animate {
            // faint travelling swell, proportional to the signal (silence = still)
            d += 0.03 * level * (u * TAU * 2.0 - time * 1.7).sin();
        }
        raw[i] = d.clamp(-0.02, 1.0);
        tones[i] = u;
        bands_v[i] = band;
    }
    let smooth = smooth_ring(&raw, 2);
    let radii = smooth
        .iter()
        .map(|&d| (rest_r + max_amp * d).clamp(floor_r, rest_r + max_amp))
        .collect();
    (radii, tones, bands_v)
}

/// Paint the liquid spectrum waves around the artwork disc.
#[allow(clippy::too_many_arguments)]
pub fn paint_waves(
    p: &egui::Painter,
    a: &Analyzer,
    c: Pos2,
    disc_r: f32,
    stage_w: f32,
    stage_h: f32,
    time: f32,
    light: bool,
    col: &WaveColors,
    animate: bool,
) {
    let k = (stage_w / 590.0).clamp(0.42, 1.25);
    let space = (stage_h * 0.5 - disc_r - 4.0).max(0.0);
    if space < 9.0 {
        return;
    }
    let level = a.level.clamp(0.0, 1.0);
    // start just outside the disc ring painted by the hero (disc_r + 7k)
    let gap = (7.4 * k + 1.2 + space * 0.025).clamp(4.6, 13.0);
    let rest_r = disc_r + gap;
    let max_amp = ((space - gap) * 0.94).max(8.0);
    let floor_r = disc_r + 1.5;
    let n = 240usize;
    let ang0 = -PI * 0.5;
    let t_anim = if animate { time } else { 0.0 };

    // Outer wave: full mirrored spectrum (bass at the bottom, treble at the top)
    // with the oscilloscope relief on top.
    let (r_outer, tone, band_v) = liquid_profile(a, n, rest_r, max_amp, floor_r, 0.95, 0.52, (0.0, 1.0), false, t_anim, animate);
    // Inner wave: treble-weighted secondary layer moving against the outer one.
    let (r_inner, tone_in, _) = liquid_profile(a, n, rest_r, max_amp * 0.80, floor_r, 0.62, 0.34, (0.06, 0.98), true, t_anim + 0.45, animate);

    let pts_of = |radii: &[f32]| -> Vec<Pos2> {
        radii
            .iter()
            .enumerate()
            .map(|(i, &r)| {
                let ang = ang0 + i as f32 * TAU / n as f32;
                c + egui::vec2(ang.cos(), ang.sin()) * r
            })
            .collect()
    };
    let pts_outer = pts_of(&r_outer);
    let pts_inner = pts_of(&r_inner);
    let base_r = (rest_r - 2.0).max(floor_r);

    let white = Rgba::rgb(255, 255, 255);

    // ---- 0. anchored rim at the rest radius (visible when the wave collapses)
    p.circle_stroke(
        c,
        rest_r,
        egui::Stroke::new(1.0, col.primary.mix(col.secondary, 0.4).with_a(if light { 92 } else { 60 }).c()),
    );

    // ---- 1. soft outer aura hugging the crests
    let aura_r: Vec<f32> = r_outer.iter().map(|&r| r + 8.0 * k).collect();
    let aura_a = ((26.0 + 78.0 * level) * if light { 0.72 } else { 1.0}).round() as u8;
    paint_fill(p, c, &aura_r, base_r, ang0, &|i| {
        col.primary.mix(col.secondary, 0.22 + 0.60 * tone[i])
    }, aura_a);

    // ---- 2. outer liquid body
    paint_fill(p, c, &r_outer, base_r, ang0, &|i| {
        let shade = if light { 0.05 } else { 0.13 };
        col.primary
            .mix(col.secondary, 0.18 + 0.68 * tone[i])
            .mix(white, shade * band_v[i])
    }, if light { 176 } else { 214 });

    // ---- 3. inner liquid body (secondary colour, lighter and brighter)
    paint_fill(p, c, &r_inner, base_r, ang0, &|i| {
        let shade = if light { 0.04 } else { 0.10 };
        col.secondary
            .mix(col.primary, 0.22 + 0.48 * tone_in[i])
            .mix(white, shade + 0.16 * level)
    }, if light { 142 } else { 196 });

    // ---- 4. crest lines (glow + contour on light + crisp core)
    let travel = |tone_u: f32| -> f32 {
        if animate {
            (0.5 + 0.5 * (tone_u * TAU * 2.0 - t_anim * 1.9).sin()) * level
        } else {
            0.0
        }
    };
    let outline_w = 2.0 * k;
    let inner_w = 1.25 * k;

    // inner crest: softer
    paint_wave_strip(
        p,
        &pts_inner,
        inner_w,
        &|i| {
            let hi = if light { 0.05 } else { 0.14 };
            col.secondary
                .mix(col.primary, 0.20 + 0.45 * tone_in[i])
                .mix(white, hi + 0.10 * travel(tone_in[i]))
        },
        if light { 26 } else { 40 },
        if light { 56 } else { 80 },
        if light { 196 } else { 212 },
        if light { Some(LIGHT_CONTOUR) } else { None },
        outline_w * 0.55,
    );

    // outer crest: main
    paint_wave_strip(
        p,
        &pts_outer,
        2.55 * k,
        &|i| {
            let hi = if light { 0.035 } else { 0.06 };
            col.primary
                .mix(col.secondary, 0.12 + 0.78 * tone[i])
                .mix(white, hi + 0.18 * band_v[i] + 0.12 * travel(tone[i]))
        },
        if light { 44 } else { 72 },
        if light { 92 } else { 116 },
        if light { 236 } else { 244 },
        if light { Some(LIGHT_CONTOUR) } else { None },
        outline_w * 0.55,
    );
}

fn wrap_pi(mut a: f32) -> f32 {
    a = a - (a / TAU).round() * TAU;
    a
}

/// Smooth a circular array with a small binomial kernel (keeps the wave liquid
/// without lagging behind the audio envelope).
fn smooth_ring(src: &[f32], passes: usize) -> Vec<f32> {
    let n = src.len();
    let mut cur = src.to_vec();
    if n < 5 {
        return cur;
    }
    let mut next = vec![0.0f32; n];
    for _ in 0..passes {
        for i in 0..n {
            let a = cur[(i + n - 2) % n];
            let b = cur[(i + n - 1) % n];
            let cc = cur[i];
            let d = cur[(i + 1) % n];
            let e = cur[(i + 2) % n];
            next[i] = (a + 4.0 * b + 6.0 * cc + 4.0 * d + e) / 16.0;
        }
        std::mem::swap(&mut cur, &mut next);
    }
    cur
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

/// Glow (two wide translucent passes) + optional dark contour + crisp line.
#[allow(clippy::too_many_arguments)]
fn paint_wave_strip(
    p: &egui::Painter,
    pts: &[Pos2],
    width: f32,
    color_of: &dyn Fn(usize) -> Rgba,
    glow_a: u8,
    mid_a: u8,
    main_a: u8,
    outline: Option<Rgba>,
    outline_pad: f32,
) {
    paint_closed_strip(p, pts, width * 3.8, &|i| color_of(i).with_a(glow_a));
    paint_closed_strip(p, pts, width * 2.05, &|i| color_of(i).with_a(mid_a));
    if let Some(o) = outline {
        paint_closed_strip(p, pts, width + outline_pad * 2.0, &|_| o);
    }
    paint_closed_strip(p, pts, width, &|i| color_of(i).with_a(main_a));
}

/// Filled ribbon between a baseline circle (`base_r`) and the wave radii,
/// fading from transparent at the baseline to the wave colour at the crest.
#[allow(clippy::too_many_arguments)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::derive;

    #[test]
    fn light_theme_deepens_yellow_wave_colour() {
        let yellow = Rgba::parse("#F2C833").unwrap();
        let tuned = tune_wave_color(yellow, false);
        let light_surface = derive(false, "#A78BFA").surface;
        let dark_surface = derive(true, "#A78BFA").surface;
        assert!(tuned.luma() < yellow.luma() - 0.15, "yellow should darken: {:?} -> {:?}", yellow, tuned);
        let ratio_light = tuned.contrast_ratio(light_surface);
        assert!(ratio_light >= 3.0, "waves on light glass need >= 3:1, got {ratio_light:.2}");
        assert!(ratio_light > yellow.contrast_ratio(light_surface) + 1.5, "contrast must improve");
        // dark theme keeps the original cover colour untouched
        assert_eq!(tune_wave_color(yellow, true), yellow);
        // dark artwork on the light theme stays close to its hue instead of blackening
        let navy = Rgba::rgb(28, 44, 96);
        let navy_tuned = tune_wave_color(navy, false);
        assert!(navy_tuned.luma() <= navy.luma() && navy_tuned.luma() > 0.05, "navy kept hue: {:?}", navy_tuned);
        // the contour colour is dark enough to outline bright waves on white
        assert!(LIGHT_CONTOUR.contrast_ratio(dark_surface) < 1.5);
        assert!(LIGHT_CONTOUR.luma() < 0.2);
        assert!(LIGHT_CONTOUR.a <= 96, "contour must stay subtle, got alpha {}", LIGHT_CONTOUR.a);
    }

    #[test]
    fn liquid_wave_is_zero_at_rest_and_reacts_to_bass_and_treble() {
        let mut a = Analyzer::new();
        let n = 64;
        let rest_r = 100.0;
        let max_amp = 60.0;
        let floor_r = 98.0;
        // silence: every point hugs the rest radius (nothing left of the wave)
        let (radii, _, _) = liquid_profile(&a, n, rest_r, max_amp, floor_r, 0.95, 0.52, (0.0, 1.0), false, 0.0, true);
        assert!(radii.iter().all(|&r| (r - rest_r).abs() < 1e-4), "silent wave must collapse to the disc: {radii:?}");
        assert_eq!(a.level, 0.0);

        // bass-only energy: bottom of the circle moves, top stays near rest
        let (bass_idx, _, _) = a.band_ranges_test();
        let mut bass_bands = [0.0f32; BANDS];
        for b in &mut bass_bands[..bass_idx.1.min(BANDS - 1)] {
            *b = 0.9;
        }
        a.set_bands_test(bass_bands);
        let (radii, _, _) = liquid_profile(&a, n, rest_r, max_amp, floor_r, 0.95, 0.52, (0.0, 1.0), false, 0.0, true);
        let bottom = radii[n / 2];
        let top = radii[0];
        assert!(bottom > rest_r + 20.0, "bass must push the bottom out: bottom={bottom}");
        assert!(top < rest_r + 6.0, "bass must not push the top (treble side): top={top}");
        assert!(bottom - top > 20.0, "bass and treble must be spatially separated");

        // treble-only energy: mirrored top moves
        let mut t = Analyzer::new();
        let (_, _, treble_idx) = t.band_ranges_test();
        let mut treble_bands = [0.0f32; BANDS];
        for b in &mut treble_bands[treble_idx.0..BANDS] {
            *b = 0.9;
        }
        t.set_bands_test(treble_bands);
        let (radii, _, _) = liquid_profile(&t, n, rest_r, max_amp, floor_r, 0.95, 0.52, (0.0, 1.0), false, 0.0, true);
        assert!(radii[0] > rest_r + 8.0, "treble must push the top out: {}", radii[0]);
        assert!(radii[0] > radii[n / 2] + 8.0, "treble top must exceed the bottom");

        // after silence decay the wave retracts back to the disc
        for _ in 0..4 {
            a.decay_idle(0.5);
        }
        let (radii, _, _) = liquid_profile(&a, n, rest_r, max_amp, floor_r, 0.95, 0.52, (0.0, 1.0), false, 0.0, true);
        assert!(radii.iter().all(|&r| r - rest_r < 0.5), "wave must retract when sound drops: {radii:?}");
    }

    #[test]
    fn liquid_wave_is_time_independent_when_motion_is_reduced() {
        let mut a = Analyzer::new();
        a.set_bands_test([0.6; BANDS]);
        let n = 64;
        let with_anim = liquid_profile(&a, n, 100.0, 60.0, 98.0, 0.95, 0.52, (0.0, 1.0), false, 1.7, true).0;
        let later = liquid_profile(&a, n, 100.0, 60.0, 98.0, 0.95, 0.52, (0.0, 1.0), false, 9.3, true).0;
        let reduced_a = liquid_profile(&a, n, 100.0, 60.0, 98.0, 0.95, 0.52, (0.0, 1.0), false, 0.0, false).0;
        let reduced_b = liquid_profile(&a, n, 100.0, 60.0, 98.0, 0.95, 0.52, (0.0, 1.0), false, 4.2, false).0;
        assert!(with_anim.iter().zip(&later).any(|(a, b)| (a - b).abs() > 1e-4), "normal mode may animate");
        assert!(reduced_a.iter().zip(&reduced_b).all(|(a, b)| (a - b).abs() < 1e-6), "reduced motion must be still");
        assert!(reduced_a.iter().any(|&r| r > 100.5), "reduced motion still shows the live amplitude");
    }
}
