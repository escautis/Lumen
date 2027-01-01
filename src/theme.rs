//! Fedra Music palette (v3): near-black graphite glass with a violet accent
//! by default, following the reference design. The monochrome option stays
//! available from the accent presets.

use eframe::egui::Color32;

pub const DEFAULT_ACCENT: &str = "#A78BFA";
pub const ACCENT_STRONG: &str = "#B59AFF";
/// Neutral accent used by older monochrome states (and legacy migration).
pub const NEUTRAL_ACCENT: &str = "#F2F2F3";
/// Accent used by Lumen's old default, migrated to the neutral monochrome tone.
pub const LEGACY_VIOLET: &str = "#8E72F2";

pub const ACCENT_PRESETS: [(&str, &str); 9] = [
    ("Violeta", DEFAULT_ACCENT),
    ("Preto e branco", NEUTRAL_ACCENT),
    ("Lavanda", "#B197FC"),
    ("Azul", "#5B9DF8"),
    ("Ciano", "#38BDF8"),
    ("Verde", "#3DD598"),
    ("Rosa", "#F472B6"),
    ("Coral", "#FB7185"),
    ("Âmbar", "#F5B14C"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    /// straight-alpha RGBA -> egui Color32 (premultiplied in gamma space,
    /// matching classic sRGB compositing as laid out in the reference CSS).
    pub fn c(self) -> Color32 {
        let a = self.a as u32;
        Color32::from_rgba_premultiplied(
            (self.r as u32 * a / 255) as u8,
            (self.g as u32 * a / 255) as u8,
            (self.b as u32 * a / 255) as u8,
            self.a,
        )
    }
    pub fn opaque(self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }
    pub fn with_a(self, a: u8) -> Self {
        Self { a, ..self }
    }
    pub fn mix(self, other: Rgba, k: f32) -> Rgba {
        let k = k.clamp(0.0, 1.0);
        let f = |a: u8, b: u8| -> u8 { (a as f32 + (b as f32 - a as f32) * k).round().clamp(0.0, 255.0) as u8 };
        Rgba { r: f(self.r, other.r), g: f(self.g, other.g), b: f(self.b, other.b), a: f(self.a, other.a) }
    }
    pub fn luma(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }
    /// WCAG relative luminance (sRGB linearised, 0 = black, 1 = white).
    pub fn rel_luminance(self) -> f32 {
        fn lin(c: u8) -> f32 {
            let v = c as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
    /// WCAG contrast ratio between two opaque colours (1..21).
    pub fn contrast_ratio(self, other: Rgba) -> f32 {
        let a = self.rel_luminance();
        let b = other.rel_luminance();
        let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
    pub fn parse(s: &str) -> Option<Rgba> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some(Rgba::rgb(r, g, b))
    }
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

pub fn white(a: u8) -> Rgba {
    Rgba::new(255, 255, 255, a)
}
pub fn black(a: u8) -> Rgba {
    Rgba::new(0, 0, 0, a)
}

pub fn normalize_accent(value: &str) -> String {
    let s = value.trim();
    if s.is_empty() {
        return DEFAULT_ACCENT.to_string();
    }
    match Rgba::parse(s) {
        // legacy Lumen violet keeps collapsing to the neutral monochrome tone
        Some(c) if c.to_hex().eq_ignore_ascii_case(LEGACY_VIOLET) => NEUTRAL_ACCENT.to_string(),
        Some(c) => c.to_hex(),
        None => DEFAULT_ACCENT.to_string(),
    }
}

pub fn is_neutral_accent(value: &str) -> bool {
    match Rgba::parse(&normalize_accent(value)) {
        Some(c) => {
            let max = c.r.max(c.g).max(c.b) as i32;
            let min = c.r.min(c.g).min(c.b) as i32;
            (max - min) <= 20
        }
        None => true,
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub window_bg: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub surface_hover: Rgba,
    pub surface_active: Rgba,
    pub bar_bg: Rgba,
    pub input_bg: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text2: Rgba,
    pub text3: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    pub accent_strong: Rgba,
    pub accent_hi: Rgba,
    pub accent_soft: Rgba,
    pub on_accent: Rgba,
    pub play_bg: Rgba,
    pub play_fg: Rgba,
    pub track_idle: Rgba,
    pub scroll_thumb: Rgba,
    pub scroll_hover: Rgba,
    pub danger: Rgba,
}

fn dark_base() -> Theme {
    Theme {
        name: "dark",
        dark: true,
        window_bg: Rgba::rgb(9, 9, 11),
        surface: Rgba::rgb(17, 17, 20),
        surface_alt: Rgba::rgb(24, 24, 28),
        surface_hover: Rgba::rgb(30, 30, 35),
        surface_active: Rgba::rgb(36, 36, 42),
        bar_bg: Rgba::rgb(11, 11, 13),
        input_bg: Rgba::rgb(25, 25, 29),
        border: Rgba::rgb(40, 40, 45),
        border_strong: Rgba::rgb(62, 62, 69),
        text: Rgba::rgb(245, 244, 246),
        text2: Rgba::rgb(199, 198, 204),
        text3: Rgba::rgb(146, 145, 152),
        // >= 4.5:1 against surface and surface_alt (small captions/timestamps)
        text_dim: Rgba::rgb(133, 132, 140),
        accent: Rgba::parse(DEFAULT_ACCENT).unwrap(),
        accent_strong: Rgba::parse(ACCENT_STRONG).unwrap(),
        accent_hi: Rgba::parse("#C4B5FD").unwrap(),
        accent_soft: Rgba::new(167, 139, 250, 36),
        on_accent: Rgba::rgb(255, 255, 255),
        play_bg: Rgba::rgb(25, 24, 29),
        play_fg: Rgba::rgb(244, 242, 247),
        track_idle: Rgba::rgb(51, 50, 57),
        scroll_thumb: Rgba::rgb(53, 52, 59),
        scroll_hover: Rgba::rgb(92, 90, 102),
        danger: Rgba::rgb(240, 100, 104),
    }
}

fn light_base() -> Theme {
    Theme {
        name: "light",
        dark: false,
        window_bg: Rgba::rgb(242, 242, 244),
        surface: Rgba::rgb(255, 255, 255),
        surface_alt: Rgba::rgb(246, 246, 248),
        surface_hover: Rgba::rgb(236, 236, 240),
        surface_active: Rgba::rgb(226, 226, 231),
        bar_bg: Rgba::rgb(250, 250, 251),
        input_bg: Rgba::rgb(238, 238, 242),
        border: Rgba::rgb(221, 221, 226),
        border_strong: Rgba::rgb(198, 198, 204),
        text: Rgba::rgb(22, 22, 26),
        text2: Rgba::rgb(70, 70, 78),
        // darker secondary tokens so small text keeps >= 4.5:1 on the light glass
        text3: Rgba::rgb(88, 88, 96),
        text_dim: Rgba::rgb(108, 108, 116),
        accent: Rgba::parse(DEFAULT_ACCENT).unwrap(),
        accent_strong: Rgba::parse("#8B6CE8").unwrap(),
        accent_hi: Rgba::parse("#7C5CE0").unwrap(),
        accent_soft: Rgba::new(167, 139, 250, 30),
        on_accent: Rgba::rgb(255, 255, 255),
        play_bg: Rgba::rgb(22, 22, 24),
        play_fg: Rgba::rgb(250, 250, 250),
        track_idle: Rgba::rgb(216, 216, 221),
        scroll_thumb: Rgba::rgb(196, 196, 202),
        scroll_hover: Rgba::rgb(152, 152, 160),
        danger: Rgba::rgb(208, 58, 62),
    }
}

pub fn derive(dark: bool, accent_hex: &str) -> Theme {
    let mut base = if dark { dark_base() } else { light_base() };
    let norm = normalize_accent(accent_hex);
    if is_neutral_accent(&norm) {
        if dark {
            base.accent = Rgba::parse(NEUTRAL_ACCENT).unwrap();
            base.accent_strong = Rgba::parse("#FFFFFF").unwrap();
            base.accent_hi = Rgba::parse("#FFFFFF").unwrap();
            base.accent_soft = Rgba::new(255, 255, 255, 38);
            base.on_accent = Rgba::rgb(17, 17, 19);
        } else {
            base.accent = Rgba::parse("#17171A").unwrap();
            base.accent_strong = Rgba::parse("#17171A").unwrap();
            base.accent_hi = Rgba::parse("#303034").unwrap();
            base.accent_soft = Rgba::new(0, 0, 0, 24);
            base.on_accent = Rgba::rgb(255, 255, 255);
        }
        return base;
    }
    let mut acc = Rgba::parse(&norm).unwrap();
    let near_black = Rgba::rgb(22, 22, 26);
    if !dark && acc.luma() > 0.62 {
        acc = acc.mix(near_black, 0.34);
    }
    let accent_strong = if dark {
        if norm.eq_ignore_ascii_case(DEFAULT_ACCENT) {
            Rgba::parse(ACCENT_STRONG).unwrap()
        } else {
            acc.mix(white(255), 0.15)
        }
    } else {
        acc.mix(near_black, 0.16)
    };
    let accent_hi = if dark { acc.mix(white(255), 0.24) } else { acc.mix(near_black, 0.26) };
    let accent_soft = Rgba::new(acc.r, acc.g, acc.b, if dark { 34 } else { 28 });
    let on_acc = if acc.luma() > 0.66 { Rgba::rgb(18, 18, 20) } else { Rgba::rgb(255, 255, 255) };
    base.accent = acc;
    base.accent_strong = accent_strong;
    base.accent_hi = accent_hi;
    base.accent_soft = accent_soft;
    base.on_accent = on_acc;
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_tokens_meet_aa_contrast() {
        let dark = derive(true, DEFAULT_ACCENT);
        let light = derive(false, DEFAULT_ACCENT);
        for (name, theme) in [("dark", &dark), ("light", &light)] {
            for bg in [theme.surface, theme.surface_alt, theme.window_bg] {
                for (tok, col) in [
                    ("text", theme.text),
                    ("text2", theme.text2),
                    ("text3", theme.text3),
                    ("text_dim", theme.text_dim),
                ] {
                    let ratio = col.contrast_ratio(bg);
                    assert!(ratio >= 4.5, "{name} {tok} on bg {:?}: {ratio:.2}", bg);
                }
            }
        }
    }

    #[test]
    fn contrast_is_symmetric_and_bounded() {
        let white = Rgba::rgb(255, 255, 255);
        let black = Rgba::rgb(0, 0, 0);
        assert!((white.contrast_ratio(black) - 21.0).abs() < 0.01);
        assert!((black.contrast_ratio(white) - 21.0).abs() < 0.01);
        assert!((white.contrast_ratio(white) - 1.0).abs() < 0.001);
    }
}
