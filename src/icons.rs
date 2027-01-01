//! Hand-drawn vector icons (no icon font needed). Every icon is drawn inside
//! a square `rect`. The icon set follows the Fedra reference SVG symbols
//! (24x24 viewBox, rounded strokes) and is flattened into polylines on first
//! use, so no SVG runtime is needed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::epaint::PathShape;
use eframe::egui::{pos2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};

// --------------------------------------------------------------------------
// SVG path flattening (M L H V C S Q T A Z, absolute and relative)
// --------------------------------------------------------------------------

#[derive(Clone)]
struct SubPath {
    pts: Vec<(f32, f32)>,
    closed: bool,
}

#[derive(Clone, Copy)]
struct IconDef {
    paths: &'static [&'static str],
    fill: bool,
}

fn icon_def(name: &str) -> Option<IconDef> {
    let def = match name {
        "home" => IconDef { paths: &["m3.5 10 8.5-7 8.5 7v10.5H14v-6h-4v6H3.5z", "M2 11.2 12 3l10 8.2"], fill: false },
        "playlist" | "list_music" => IconDef {
            paths: &["M4 6h10M4 11h8M4 16h5", "M18 3v12.5a2.5 2.5 0 1 1-2-2.45V6l6-1.5v9a2.5 2.5 0 1 1-2-2.45V3z"],
            fill: false,
        },
        "history" => IconDef { paths: &["M3 11a9 9 0 1 1 2 6.1", "M3 4v7h7M12 7v5l3.5 2"], fill: false },
        "settings" => IconDef {
            paths: &[
                "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z",
                "m19.4 13.5 1.2.9-1.8 3.1-1.4-.5a7.9 7.9 0 0 1-1.5.9l-.2 1.5h-3.6l-.2-1.5a7.9 7.9 0 0 1-1.5-.9l-1.4.5-1.8-3.1 1.2-.9a7.6 7.6 0 0 1 0-1.8l-1.2-.9 1.8-3.1 1.4.5a7.9 7.9 0 0 1 1.5-.9l.2-1.5h3.6l.2 1.5a7.9 7.9 0 0 1 1.5.9l1.4-.5 1.8 3.1-1.2.9a7.6 7.6 0 0 1 0 1.8Z",
            ],
            fill: false,
        },
        "search" => IconDef { paths: &["M4 10.8a6.8 6.8 0 1 0 13.6 0a6.8 6.8 0 1 0-13.6 0", "m16 16 4.5 4.5"], fill: false },
        "help" => IconDef {
            paths: &[
                "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18",
                "M9.1 9a3 3 0 0 1 5.8 1c0 2-2.9 2.3-2.9 4",
                "M12 17h.01",
            ],
            fill: false,
        },
        "back" => IconDef { paths: &["m15 18-6-6 6-6"], fill: false },
        "fwd" => IconDef { paths: &["m9 18 6-6-6-6"], fill: false },
        "close" => IconDef { paths: &["m18 6-12 12M6 6l12 12"], fill: false },
        "heart" => IconDef { paths: &["M20.4 8.7c0 4.4-8.4 10-8.4 10s-8.4-5.6-8.4-10a4.3 4.3 0 0 1 8.4-1.2 4.3 4.3 0 0 1 8.4 1.2Z"], fill: false },
        "heart_fill" => IconDef { paths: &["M20.4 8.7c0 4.4-8.4 10-8.4 10s-8.4-5.6-8.4-10a4.3 4.3 0 0 1 8.4-1.2 4.3 4.3 0 0 1 8.4 1.2Z"], fill: true },
        "shuffle" => IconDef {
            paths: &["m18 14 3 3-3 3M18 4l3 3-3 3M3 7h2.5c4.5 0 7.5 10 12 10H21M3 17h2.5c1.8 0 3.2-1.5 4.5-3.4M14 7c1.1-.1 2.3 0 3.5 0H21"],
            fill: false,
        },
        "prev" => IconDef { paths: &["M6 5v14", "M19 5 8 12l11 7z"], fill: true },
        "next" | "next_track" => IconDef { paths: &["M18 5v14", "M5 5l11 7-11 7z"], fill: true },
        "repeat" => IconDef { paths: &["m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3"], fill: false },
        "play" => IconDef { paths: &["m8 5 11 7-11 7z"], fill: true },
        "pause" => IconDef { paths: &["M8 5v14M16 5v14"], fill: true },
        "clock" => IconDef { paths: &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0", "M12 7v5l3 2"], fill: false },
        "offline" => IconDef { paths: &["M4 10a13 13 0 0 1 16 0M7 13a8.5 8.5 0 0 1 10 0M10 16a4 4 0 0 1 4 0M12 20h.01", "m3 3 18 18"], fill: false },
        "lyrics" | "note" => IconDef {
            paths: &[
                "M9 18V5l12-2v13",
                "M3 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
                "M15 16a3 3 0 1 0 6 0a3 3 0 1 0-6 0",
            ],
            fill: false,
        },
        "eq" | "sliders" => IconDef { paths: &["M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"], fill: false },
        "vol" | "volume" | "vol_low" => IconDef {
            paths: &["M11 5 6 9H3v6h3l5 4z", "M15.5 8.5a5 5 0 0 1 0 7M18 5a9 9 0 0 1 0 14"],
            fill: false,
        },
        "vol_mute" | "volume_off" => IconDef { paths: &["M11 5 6 9H3v6h3l5 4zM16 9l5 6M21 9l-5 6"], fill: false },
        "queue" => IconDef { paths: &["M4 6h13M4 11h13M4 16h8", "M17 16l4 3-4 3z"], fill: true },
        "popout" => IconDef { paths: &["M14 4h6v6M20 4l-9 9", "M18 13v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h6"], fill: false },
        "expand" => IconDef { paths: &["M8 3H3v5M16 3h5v5M3 16v5h5M21 16v5h-5M3 8l6-5M21 8l-6-5M3 16l6 5M21 16l-6 5"], fill: false },
        "min" | "minimize" => IconDef { paths: &["M5 12h14"], fill: false },
        "max" => IconDef { paths: &["M6 6h12v12H6z"], fill: false },
        "plus" => IconDef { paths: &["M12 5v14M5 12h14"], fill: false },
        "minus" => IconDef { paths: &["M5 12h14"], fill: false },
        "folder" => IconDef { paths: &["M3 8a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"], fill: false },
        "image" => IconDef {
            paths: &["M4 5h16v14H4z", "M10 8.8a1.2 1.2 0 1 0-2.4 0a1.2 1.2 0 1 0 2.4 0", "m5 17 5-5 3 3 3-3 4 4"],
            fill: false,
        },
        "trash" => IconDef { paths: &["M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"], fill: false },
        "edit" => IconDef { paths: &["M4 20l1-4L16 5l3 3L8 19z", "M14 7l3 3"], fill: false },
        "check" => IconDef { paths: &["M5 12.5l4.5 4.5L19 7"], fill: false },
        "sort" => IconDef { paths: &["M4 6h16M4 12h10M4 18h6", "M17 10v10M14 17l3 3 3-3"], fill: false },
        "scale" => IconDef { paths: &["M5 19 19 5", "M5 12v7h7M12 5h7v7"], fill: false },
        _ => return None,
    };
    Some(def)
}

fn is_number_start(c: char) -> bool {
    c.is_ascii_digit() || c == '-' || c == '+' || c == '.'
}

struct Lex<'a> {
    cs: &'a [char],
    i: usize,
}

impl<'a> Lex<'a> {
    fn skip(&mut self) {
        while self.i < self.cs.len() && (self.cs[self.i].is_whitespace() || self.cs[self.i] == ',') {
            self.i += 1;
        }
    }
    fn peek_number(&self) -> bool {
        let mut j = self.i;
        while j < self.cs.len() && (self.cs[j].is_whitespace() || self.cs[j] == ',') {
            j += 1;
        }
        j < self.cs.len() && is_number_start(self.cs[j])
    }
    fn num(&mut self) -> f32 {
        self.skip();
        let st = self.i;
        if self.i < self.cs.len() && (self.cs[self.i] == '-' || self.cs[self.i] == '+') {
            self.i += 1;
        }
        let mut seen_dot = false;
        while self.i < self.cs.len() {
            let c = self.cs[self.i];
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == '.' && !seen_dot {
                seen_dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i < self.cs.len() && (self.cs[self.i] == 'e' || self.cs[self.i] == 'E') {
            let save = self.i;
            self.i += 1;
            if self.i < self.cs.len() && (self.cs[self.i] == '-' || self.cs[self.i] == '+') {
                self.i += 1;
            }
            let ds = self.i;
            while self.i < self.cs.len() && self.cs[self.i].is_ascii_digit() {
                self.i += 1;
            }
            if self.i == ds {
                self.i = save;
            }
        }
        self.cs[st..self.i].iter().collect::<String>().parse::<f32>().unwrap_or(0.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn arc_points(x1: f32, y1: f32, rx: f32, ry: f32, phi_deg: f32, fa: f32, fs: f32, x2: f32, y2: f32) -> Vec<(f32, f32)> {
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    if rx < 1e-5 || ry < 1e-5 {
        return vec![(x2, y2)];
    }
    let phi = phi_deg.to_radians();
    let (sp, cp) = phi.sin_cos();
    let dx = (x1 - x2) / 2.0;
    let dy = (y1 - y2) / 2.0;
    let x1p = cp * dx + sp * dy;
    let y1p = -sp * dx + cp * dy;
    let lam = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let coef = if den > 1e-12 { (num / den).sqrt() * if fa != fs { 1.0 } else { -1.0 } } else { 0.0 };
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cp * cxp - sp * cyp + (x1 + x2) / 2.0;
    let cy = sp * cxp + cp * cyp + (y1 + y2) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 { (ux * vy - uy * vx).atan2(ux * vx + uy * vy) };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = ang(1.0, 0.0, ux, uy);
    let mut dtheta = ang(ux, uy, vx, vy);
    if fs == 0.0 && dtheta > 0.0 {
        dtheta -= std::f32::consts::TAU;
    }
    if fs != 0.0 && dtheta < 0.0 {
        dtheta += std::f32::consts::TAU;
    }
    let n = ((dtheta.abs() / (std::f32::consts::PI / 14.0)).ceil() as usize).max(2);
    let mut out = Vec::with_capacity(n);
    for k in 1..=n {
        let th = theta1 + dtheta * k as f32 / n as f32;
        let (s, c) = th.sin_cos();
        out.push((cx + cp * rx * c - sp * ry * s, cy + sp * rx * c + cp * ry * s));
    }
    out
}

fn flatten_path(d: &str) -> Vec<SubPath> {
    let cs: Vec<char> = d.chars().collect();
    let mut lx = Lex { cs: &cs, i: 0 };
    let mut out: Vec<SubPath> = Vec::new();
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);
    let mut prev_cmd = ' ';
    let mut prev_ctrl = (0.0f32, 0.0f32);
    let curve_n = 14usize;
    let mut cmd = ' ';
    loop {
        lx.skip();
        if lx.i >= cs.len() {
            break;
        }
        let ch = cs[lx.i];
        if ch.is_ascii_alphabetic() {
            cmd = ch;
            lx.i += 1;
        } else if cmd == ' ' || cmd == 'z' || cmd == 'Z' {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        match up {
            'M' => {
                if !lx.peek_number() {
                    break;
                }
                let x = lx.num() + if rel { cur.0 } else { 0.0 };
                let y = lx.num() + if rel { cur.1 } else { 0.0 };
                if !pts.is_empty() {
                    out.push(SubPath { pts: std::mem::take(&mut pts), closed: false });
                }
                pts.push((x, y));
                cur = (x, y);
                start = cur;
                // subsequent pairs behave like L/l, relative to the running point
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                while lx.peek_number() {
                    let x = lx.num() + if rel { cur.0 } else { 0.0 };
                    let y = lx.num() + if rel { cur.1 } else { 0.0 };
                    pts.push((x, y));
                    cur = (x, y);
                }
            }
            'H' => {
                while lx.peek_number() {
                    let x = lx.num() + if rel { cur.0 } else { 0.0 };
                    pts.push((x, cur.1));
                    cur = (x, cur.1);
                }
            }
            'V' => {
                while lx.peek_number() {
                    let y = lx.num() + if rel { cur.1 } else { 0.0 };
                    pts.push((cur.0, y));
                    cur = (cur.0, y);
                }
            }
            'C' | 'S' => {
                while lx.peek_number() {
                    let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                    let (c1, c2, p1);
                    if up == 'C' {
                        let a = (lx.num() + ox, lx.num() + oy);
                        let b = (lx.num() + ox, lx.num() + oy);
                        let e = (lx.num() + ox, lx.num() + oy);
                        c1 = a;
                        c2 = b;
                        p1 = e;
                    } else {
                        c1 = if matches!(prev_cmd, 'C' | 'c' | 'S' | 's') {
                            (2.0 * cur.0 - prev_ctrl.0, 2.0 * cur.1 - prev_ctrl.1)
                        } else {
                            cur
                        };
                        let b = (lx.num() + ox, lx.num() + oy);
                        let e = (lx.num() + ox, lx.num() + oy);
                        c2 = b;
                        p1 = e;
                    }
                    let p0 = cur;
                    for k in 1..=curve_n {
                        let t = k as f32 / curve_n as f32;
                        let mt = 1.0 - t;
                        let x = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * c1.0 + 3.0 * mt * t * t * c2.0 + t * t * t * p1.0;
                        let y = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * c1.1 + 3.0 * mt * t * t * c2.1 + t * t * t * p1.1;
                        pts.push((x, y));
                    }
                    prev_ctrl = c2;
                    cur = p1;
                    prev_cmd = if up == 'C' { if rel { 'c' } else { 'C' } } else if rel { 's' } else { 'S' };
                }
            }
            'Q' | 'T' => {
                while lx.peek_number() {
                    let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
                    let (c, p1);
                    if up == 'Q' {
                        c = (lx.num() + ox, lx.num() + oy);
                        p1 = (lx.num() + ox, lx.num() + oy);
                    } else {
                        c = if matches!(prev_cmd, 'Q' | 'q' | 'T' | 't') {
                            (2.0 * cur.0 - prev_ctrl.0, 2.0 * cur.1 - prev_ctrl.1)
                        } else {
                            cur
                        };
                        p1 = (lx.num() + ox, lx.num() + oy);
                    }
                    let p0 = cur;
                    for k in 1..=curve_n {
                        let t = k as f32 / curve_n as f32;
                        let mt = 1.0 - t;
                        let x = mt * mt * p0.0 + 2.0 * mt * t * c.0 + t * t * p1.0;
                        let y = mt * mt * p0.1 + 2.0 * mt * t * c.1 + t * t * p1.1;
                        pts.push((x, y));
                    }
                    prev_ctrl = c;
                    cur = p1;
                    prev_cmd = if up == 'Q' { if rel { 'q' } else { 'Q' } } else if rel { 't' } else { 'T' };
                }
            }
            'A' => {
                while lx.peek_number() {
                    let rx = lx.num();
                    let ry = lx.num();
                    let rot = lx.num();
                    let fa = lx.num();
                    let fs = lx.num();
                    let x = lx.num() + if rel { cur.0 } else { 0.0 };
                    let y = lx.num() + if rel { cur.1 } else { 0.0 };
                    for p in arc_points(cur.0, cur.1, rx, ry, rot, fa, fs, x, y) {
                        pts.push(p);
                    }
                    cur = (x, y);
                }
            }
            'Z' => {
                if !pts.is_empty() {
                    out.push(SubPath { pts: std::mem::take(&mut pts), closed: true });
                }
                cur = start;
                cmd = ' ';
            }
            _ => break,
        }
        prev_cmd = cmd;
    }
    if !pts.is_empty() {
        out.push(SubPath { pts, closed: false });
    }
    out
}

thread_local! {
    static CACHE: RefCell<HashMap<&'static str, Arc<Vec<SubPath>>>> = RefCell::new(HashMap::new());
}

fn cached_path(d: &'static str) -> Arc<Vec<SubPath>> {
    CACHE.with(|c| {
        if let Some(v) = c.borrow().get(d) {
            return v.clone();
        }
        let parsed = Arc::new(flatten_path(d));
        c.borrow_mut().insert(d, parsed.clone());
        parsed
    })
}

// --------------------------------------------------------------------------
// painting
// --------------------------------------------------------------------------

fn stroke_subpath(p: &Painter, sp: &SubPath, o: Pos2, m: f32, sw: Stroke) {
    let pts: Vec<Pos2> = sp.pts.iter().map(|&(x, y)| pos2(o.x + x / 24.0 * m, o.y + y / 24.0 * m)).collect();
    if pts.len() < 2 {
        if let Some(&q) = pts.first() {
            p.circle_filled(q, (sw.width * 0.5).max(0.5), sw.color);
        }
        return;
    }
    // a tiny segment (like "h.01") renders as a dot with round caps
    let (a, b) = (pts[0], *pts.last().unwrap());
    if pts.len() == 2 && (a - b).length() < m * 0.04 {
        p.circle_filled(a, (sw.width * 0.5).max(0.5), sw.color);
        return;
    }
    if sp.closed {
        p.add(Shape::closed_line(pts, sw));
    } else {
        p.add(Shape::line(pts, sw));
    }
}

fn draw_svg(p: &Painter, def: &IconDef, name: &str, o: Pos2, m: f32, color: Color32, w: f32) {
    let sw = Stroke::new(w, color);
    let mut all: Vec<Arc<Vec<SubPath>>> = Vec::with_capacity(def.paths.len());
    for d in def.paths {
        all.push(cached_path(d));
    }
    if def.fill && name == "heart_fill" {
        // fan-fill the concave heart outline from its centre
        let center = pos2(o.x + 12.0 / 24.0 * m, o.y + 11.2 / 24.0 * m);
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, color);
        let mut ring: Vec<Pos2> = Vec::new();
        for v in all.iter() {
            for sp in v.iter() {
                for &(x, y) in &sp.pts {
                    ring.push(pos2(o.x + x / 24.0 * m, o.y + y / 24.0 * m));
                }
            }
        }
        for q in &ring {
            mesh.colored_vertex(*q, color);
        }
        let n = ring.len() as u32;
        for i in 0..n {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        p.add(Shape::mesh(mesh));
        return;
    }
    for subs in &all {
        for sp in subs.iter() {
            if sp.closed {
                if def.fill {
                    let pts: Vec<Pos2> =
                        sp.pts.iter().map(|&(x, y)| pos2(o.x + x / 24.0 * m, o.y + y / 24.0 * m)).collect();
                    p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
                } else {
                    stroke_subpath(p, sp, o, m, sw);
                }
            } else {
                stroke_subpath(p, sp, o, m, sw);
            }
        }
    }
}

/// Paint an icon centered in `rect`. `w` is the stroke width in pixels.
pub fn paint_icon(p: &Painter, name: &str, rect: Rect, color: Color32, w: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let m = rect.width().min(rect.height());
    let o = pos2(rect.center().x - m / 2.0, rect.center().y - m / 2.0);
    let names = if name == "repeat_one" { "repeat" } else { name };
    if names == "pause" {
        // two solid rounded bars
        let bar_w = m * 0.17;
        let h = m * 0.58;
        let gap = m * 0.14;
        for sx in [-1.0f32, 1.0] {
            let cx = o.x + m * 0.5 + sx * (gap * 0.5 + bar_w * 0.5);
            let r = Rect::from_center_size(pos2(cx, o.y + m * 0.5), eframe::egui::vec2(bar_w, h));
            p.rect_filled(r, eframe::egui::CornerRadius::same((bar_w * 0.38).round() as u8), color);
        }
        return;
    }
    if let Some(def) = icon_def(names) {
        draw_svg(p, &def, names, o, m, color, w);
        if name == "repeat_one" {
            p.text(
                pos2(o.x + 12.0 / 24.0 * m, o.y + 12.4 / 24.0 * m),
                eframe::egui::Align2::CENTER_CENTER,
                "1",
                eframe::egui::FontId::proportional(m * 0.34),
                color,
            );
        }
        return;
    }
    // fallback: small ring
    p.circle_stroke(rect.center(), m * 0.3, Stroke::new(w, color));
}
