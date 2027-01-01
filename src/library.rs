//! Track metadata, embedded/folder cover art, lyrics, and persistent state.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use eframe::egui::{Context, TextureHandle, TextureOptions};
use image::RgbaImage;
use lofty::prelude::*;
use lofty::probe::Probe;
use regex::Regex;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::theme::Rgba;

pub const AUDIO_EXTS: [&str; 9] = [".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".aiff", ".aif"];
pub const IMAGE_EXTS: [&str; 6] = [".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"];
pub const COVER_NAMES: [&str; 6] = ["cover", "folder", "front", "album", "albumart", "artwork"];

pub const SORT_MODES: [&str; 11] = [
    "added",
    "title_asc",
    "title_desc",
    "artist_asc",
    "artist_desc",
    "album_asc",
    "album_desc",
    "duration_asc",
    "duration_desc",
    "plays_desc",
    "plays_asc",
];

#[derive(Clone, Debug)]
pub struct Track {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

impl Track {
    pub fn display_artist(&self) -> String {
        if self.artist.trim().is_empty() {
            "Artista desconhecido".to_string()
        } else {
            self.artist.clone()
        }
    }
    pub fn kind(&self) -> String {
        let ext = Path::new(&self.path)
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        if ext.is_empty() {
            "AUDIO".to_string()
        } else {
            ext
        }
    }
}

pub fn norm_key(path: &str) -> String {
    let p = Path::new(path);
    let abs = std::path::absolute(p).unwrap_or_else(|_| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(p)
        }
    });
    let s = abs.to_string_lossy().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    s.replace('/', "\\").to_lowercase()
}

pub fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub fn ext_lower(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

pub fn is_audio_path(path: &str) -> bool {
    AUDIO_EXTS.contains(&ext_lower(path).as_str())
}

pub fn is_image_path(path: &str) -> bool {
    IMAGE_EXTS.contains(&ext_lower(path).as_str())
}

/// Read metadata with lofty; falls back to the file stem.
pub fn read_track(path: &str) -> Track {
    let p = Path::new(path);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name_of(path));
    let mut title = String::new();
    let mut artist = String::new();
    let mut album = String::new();
    let mut duration = 0.0_f64;
    if let Some(tagged) = Probe::open(p).ok().and_then(|pr| pr.guess_file_type().ok()).and_then(|pr| pr.read().ok()) {
        duration = tagged.properties().duration().as_secs_f64();
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            title = tag.title().map(|s| s.trim().to_string()).unwrap_or_default();
            artist = tag.artist().map(|s| s.trim().to_string()).unwrap_or_default();
            album = tag.album().map(|s| s.trim().to_string()).unwrap_or_default();
        }
    }
    if title.is_empty() {
        title = stem.clone();
    }
    Track { path: path.to_string(), title, artist, album, duration }
}

// --------------------------------------------------------------------------
// covers
// --------------------------------------------------------------------------

pub fn decode_image_bytes(data: &[u8]) -> Option<RgbaImage> {
    image::load_from_memory(data).ok().map(|im| im.to_rgba8())
}

/// Decode embedded/folder cover art.
pub fn decode_cover(path: &str) -> Option<RgbaImage> {
    if let Some(tagged) = Probe::open(path).ok().and_then(|pr| pr.guess_file_type().ok()).and_then(|pr| pr.read().ok()) {
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(pic) = tag.pictures().first() {
                if let Some(img) = decode_image_bytes(pic.data()) {
                    return Some(img);
                }
            }
        }
    }
    let folder = Path::new(path).parent()?;
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    for name in names {
        let ext = ext_lower(&name);
        if !IMAGE_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase().replace(' ', ""))
            .unwrap_or_default();
        if COVER_NAMES.contains(&stem.as_str()) {
            let full = folder.join(&name);
            if let Some(img) = image::ImageReader::open(&full)
                .ok()
                .and_then(|r| r.with_guessed_format().ok())
                .and_then(|r| r.decode().ok())
            {
                return Some(img.to_rgba8());
            }
        }
    }
    None
}

/// Center-cropped square thumbnail.
pub fn square_thumb(img: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return RgbaImage::new(size.max(1), size.max(1));
    }
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = image::imageops::crop_imm(img, x, y, side, side).to_image();
    if side == size {
        cropped
    } else {
        image::imageops::resize(&cropped, size, size, image::imageops::FilterType::Triangle)
    }
}

/// Two-colour palette extracted from cover art (used by the hero waves).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Main vivid colour taken from the artwork.
    pub primary: Rgba,
    /// Lighter analogous tint for gradients.
    pub secondary: Rgba,
}

fn hue_deg(r: f32, g: f32, b: f32, mx: f32, mn: f32) -> f32 {
    let d = mx - mn;
    if d <= 1e-6 {
        return 0.0;
    }
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0).rem_euclid(360.0)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32 % 6;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Extract a vivid two-colour palette from cover art. Returns None for
/// monochrome, very dark or blank images; the caller then falls back to the
/// UI accent colour.
pub fn extract_palette(img: &RgbaImage) -> Option<Palette> {
    const HB: usize = 24;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let step = (w.max(h) / 96).max(1);
    let mut weight = [0.0f64; HB];
    let mut sum = [[0.0f64; 3]; HB];
    let mut sampled = 0usize;
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.get_pixel(x, y).0;
            sampled += 1;
            if p[3] >= 128 {
                let r = p[0] as f32 / 255.0;
                let g = p[1] as f32 / 255.0;
                let b = p[2] as f32 / 255.0;
                let mx = r.max(g).max(b);
                let mn = r.min(g).min(b);
                let v = mx;
                let s = if mx > 1e-4 { (mx - mn) / mx } else { 0.0 };
                // skip near-black, near-grey and washed-out whites
                if v >= 0.10 && s >= 0.10 && !(v > 0.96 && s < 0.18) {
                    let hue = hue_deg(r, g, b, mx, mn) / 360.0;
                    let wgt = (s * (0.25 + 0.75 * v)) as f64;
                    let bin = ((hue * HB as f32).floor() as usize).min(HB - 1);
                    weight[bin] += wgt;
                    sum[bin][0] += r as f64 * wgt;
                    sum[bin][1] += g as f64 * wgt;
                    sum[bin][2] += b as f64 * wgt;
                }
            }
            x += step;
        }
        y += step;
    }
    let best = weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)?;
    let bw = weight[best];
    // not enough colour to call the artwork colourful
    if bw < (sampled as f64 * 0.012).max(0.5) {
        return None;
    }
    let mr = (sum[best][0] / bw) as f32;
    let mg = (sum[best][1] / bw) as f32;
    let mb = (sum[best][2] / bw) as f32;
    let mx = mr.max(mg).max(mb);
    let mn = mr.min(mg).min(mb);
    let hue = hue_deg(mr, mg, mb, mx, mn) / 360.0;
    let sat = if mx > 1e-4 { (mx - mn) / mx } else { 0.0 };
    let val = mx;
    let (ps, pv) = ((sat * 1.30 + 0.10).clamp(0.40, 0.95), val.max(0.76).clamp(0.60, 0.95));
    let (ss, sv) = ((ps * 0.86).clamp(0.28, 0.90), (pv + 0.18).clamp(0.74, 1.0));
    let p = hsv_to_rgb(hue, ps, pv);
    let s = hsv_to_rgb(hue + 0.07, ss, sv);
    Some(Palette {
        primary: Rgba::rgb(p[0], p[1], p[2]),
        secondary: Rgba::rgb(s[0], s[1], s[2]),
    })
}

#[cfg(test)]
mod palette_tests {
    use super::*;

    #[test]
    fn palette_none_for_grey() {
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([120, 120, 120, 255]));
        assert!(extract_palette(&img).is_none());
        let black = RgbaImage::from_pixel(32, 32, image::Rgba([10, 10, 10, 255]));
        assert!(extract_palette(&black).is_none());
    }

    #[test]
    fn palette_picks_dominant_hue() {
        let mut img = RgbaImage::from_pixel(40, 40, image::Rgba([12, 12, 12, 255]));
        for y in 10..30 {
            for x in 10..30 {
                img.put_pixel(x, y, image::Rgba([230, 60, 40, 255]));
            }
        }
        let p = extract_palette(&img).expect("red palette");
        assert!(p.primary.r > 180 && p.primary.r > p.primary.g + 60, "{p:?}");
        assert!(p.secondary.luma() > p.primary.luma(), "{p:?}");
        let blue = RgbaImage::from_pixel(24, 24, image::Rgba([40, 90, 220, 255]));
        let pb = extract_palette(&blue).expect("blue palette");
        assert!(pb.primary.b > pb.primary.r && pb.primary.b > 150, "{pb:?}");
        let green = RgbaImage::from_pixel(24, 24, image::Rgba([40, 200, 90, 255]));
        let pg = extract_palette(&green).expect("green palette");
        assert!(pg.primary.g > pg.primary.r && pg.primary.g > 150, "{pg:?}");
    }
}

struct CoverReq {
    key: String,
    path: String,
    size: u32,
}

struct CoverDone {
    key: String,
    size: u32,
    image: Option<RgbaImage>,
    palette: Option<Palette>,
}

/// Asynchronous cover/thumbnail loader; keeps cover I/O off the UI thread.
pub struct CoverStore {
    tx: Sender<CoverReq>,
    rx: Receiver<CoverDone>,
    cache: HashMap<(String, u32), Option<TextureHandle>>,
    palettes: HashMap<String, Option<Palette>>,
    pending: HashSet<(String, u32)>,
}

impl CoverStore {
    pub fn new(ctx: &Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<CoverReq>();
        let (done_tx, done_rx) = mpsc::channel::<CoverDone>();
        let ctx2 = ctx.clone();
        let _ = std::thread::Builder::new().name("FedraCovers".into()).spawn(move || {
            while let Ok(req) = req_rx.recv() {
                let decoded = decode_cover(&req.path);
                let palette = decoded.as_ref().and_then(extract_palette);
                let image = decoded.map(|img| square_thumb(&img, req.size.max(1)));
                let _ = done_tx.send(CoverDone { key: req.key, size: req.size, image, palette });
                ctx2.request_repaint();
            }
        });
        Self { tx: req_tx, rx: done_rx, cache: HashMap::new(), palettes: HashMap::new(), pending: HashSet::new() }
    }

    /// Drain finished cover jobs and upload them as textures.
    pub fn poll(&mut self, ctx: &Context) -> bool {
        let mut any = false;
        while let Ok(done) = self.rx.try_recv() {
            any = true;
            let k = (done.key.clone(), done.size);
            self.pending.remove(&k);
            let tex = done.image.map(|img| {
                let ci = eframe::egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                let name = format!("cover:{}:{}:{}", k.0, k.1, self.cache.len());
                ctx.load_texture(name, ci, TextureOptions::LINEAR)
            });
            if self.cache.len() > 1600 {
                self.cache.retain(|_, v| v.is_none());
            }
            if self.palettes.len() > 4000 {
                self.palettes.clear();
            }
            self.palettes.insert(done.key, done.palette);
            self.cache.insert(k, tex);
        }
        any
    }

    /// Palette extracted from a track's cover art (None while loading, when
    /// the track has no cover, or when the artwork is monochrome).
    pub fn palette(&self, path: &str) -> Option<Palette> {
        self.palettes.get(&norm_key(path)).copied().flatten()
    }

    /// Returns a cached texture, queueing a background load on first request.
    pub fn get(&mut self, path: &str, size: u32) -> Option<TextureHandle> {
        let key = norm_key(path);
        if let Some(hit) = self.cache.get(&(key.clone(), size)) {
            return hit.clone();
        }
        if self.pending.insert((key.clone(), size)) {
            let _ = self.tx.send(CoverReq { key, path: path.to_string(), size });
        }
        None
    }
}

// --------------------------------------------------------------------------
// lyrics (.lrc next to the audio file)
// --------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Lyrics {
    pub synced: bool,
    pub lines: Vec<(f64, String)>,
    pub plain: String,
}

static RE_LRC_META: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[([A-Za-z#]+):([^\]]*)\]\s*$").unwrap());
static RE_LRC_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").unwrap());

fn lrc_time_re() -> &'static Regex {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").unwrap());
    &RE
}

const LRC_META_KEYS: [&str; 15] = [
    "ti", "ar", "al", "au", "by", "offset", "length", "re", "ve", "tool", "encoding", "id3", "la", "editedby",
    "language",
];

fn cp1252_char(b: u8) -> char {
    const TABLE: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
        '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
        '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&b) {
        TABLE[(b - 0x80) as usize]
    } else {
        b as char
    }
}

pub fn decode_text_bytes(raw: &[u8]) -> String {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&raw[3..]).to_string();
    }
    if raw.starts_with(&[0xFF, 0xFE]) || raw.starts_with(&[0xFE, 0xFF]) {
        let le = raw[0] == 0xFF;
        let body = &raw[2..];
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.trim_start_matches('\u{feff}').to_string();
    }
    raw.iter().map(|&b| cp1252_char(b)).collect()
}

/// Parse LRC content. Returns None when there is nothing to show.
pub fn parse_lrc(text: &str) -> Option<Lyrics> {
    let mut meta: HashMap<String, String> = HashMap::new();
    let mut timed: Vec<(f64, String)> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        let line = raw_line.replace('\u{feff}', "").replace('\r', "");
        let line = line.trim().to_string();
        if line.is_empty() {
            plain.push(String::new());
            continue;
        }
        if let Some(cap) = RE_LRC_META.captures(&line) {
            let key = cap[1].to_lowercase();
            if LRC_META_KEYS.contains(&key.as_str()) {
                if !meta.contains_key(&key) {
                    meta.insert(key, cap[2].trim().to_string());
                }
                continue;
            }
        }
        let stamps: Vec<_> = lrc_time_re().captures_iter(&line).collect();
        if !stamps.is_empty() {
            let mut body = lrc_time_re().replace_all(&line, "").to_string();
            body = RE_LRC_WORD.replace_all(&body, "").trim().to_string();
            for st in stamps {
                let minutes: i64 = st[1].parse().unwrap_or(0);
                let seconds: i64 = st[2].parse().unwrap_or(0);
                let frac = st.get(3).map(|m| m.as_str()).unwrap_or("");
                let sub = match frac.len() {
                    0 => 0.0,
                    1 => frac.parse::<f64>().unwrap_or(0.0) / 10.0,
                    2 => frac.parse::<f64>().unwrap_or(0.0) / 100.0,
                    _ => frac.parse::<f64>().unwrap_or(0.0) / 1000.0,
                };
                timed.push(((minutes * 60 + seconds) as f64 + sub, body.clone()));
            }
        } else {
            plain.push(line);
        }
    }
    let offset = meta
        .get("offset")
        .map(|s| s.replace('+', "").trim().parse::<f64>().unwrap_or(0.0) / 1000.0)
        .unwrap_or(0.0);
    if !timed.is_empty() {
        let mut lines: Vec<(f64, String)> = timed.into_iter().map(|(t, b)| ((t - offset).max(0.0), b)).collect();
        lines.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        return Some(Lyrics { synced: true, lines, plain: String::new() });
    }
    let plain_text = plain.join("\n").trim_matches('\n').trim_end().to_string();
    if plain_text.trim().is_empty() {
        return None;
    }
    Some(Lyrics { synced: false, lines: Vec::new(), plain: plain_text })
}

pub fn read_lrc(path: &str) -> Option<Lyrics> {
    let raw = std::fs::read(path).ok()?;
    parse_lrc(&decode_text_bytes(&raw))
}

const LRC_NOISE_TOKENS: [&str; 44] = [
    "official", "oficial", "video", "music", "lyrics", "lyric", "audio", "visualizer", "legendado", "legenda",
    "traducao", "traducoes", "portugues", "portuguesa", "portugueses", "clipe", "hd", "4k", "8k", "remaster",
    "remastered", "slowed", "reverb", "premiere", "estreia", "copyright", "gratis", "free", "mp3", "160k",
    "128k", "320k", "tiktok", "edit", "edicao", "shorts", "vertical", "full", "song", "em", "no", "na", "de",
    "do",
];
const LRC_BRACKET_FILLER: [&str; 22] = [
    "em", "no", "na", "de", "do", "da", "e", "en", "the", "a", "o", "with", "com", "official", "oficial", "video",
    "music", "lyrics", "lyric", "audio", "hd", "mp3",
];

fn is_noise(tok: &str) -> bool {
    LRC_NOISE_TOKENS.contains(&tok)
}

static RE_BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\(\[\{][^\)\]\}]*[\)\]\}]").unwrap());
static RE_TOKENS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-z0-9]+").unwrap());
static RE_MP3: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmp3[_\s-]*\d+k?\b").unwrap());
static RE_PREFIX_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d{1,2}\s*[-._)\]]\s+").unwrap());
static RE_FEAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:feat|ft|featuring)\b\.?\s+.*$").unwrap());
static RE_NO_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bno\.?\s*\d+\b").unwrap());
static RE_NON_ALNUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^0-9a-z]+").unwrap());

fn strip_noise_brackets(s: &str) -> String {
    let mut cur = s.to_string();
    loop {
        let prev = cur.clone();
        cur = RE_BRACKET
            .replace_all(&cur, |caps: &regex::Captures| {
                let m = &caps[0];
                let inner = &m[1..m.len() - 1];
                let toks: Vec<String> = RE_TOKENS.find_iter(inner).map(|x| x.as_str().to_lowercase()).collect();
                if toks.is_empty() {
                    return " ".to_string();
                }
                if toks.iter().any(|t| is_noise(t)) {
                    return " ".to_string();
                }
                if toks.iter().all(|t| LRC_BRACKET_FILLER.contains(&t.as_str())) {
                    return " ".to_string();
                }
                m.to_string()
            })
            .to_string();
        if cur == prev {
            break;
        }
    }
    cur
}

/// Normalize a track/lyrics file stem so equivalent names collide.
pub fn normalize_song_name(name: &str) -> String {
    let decomposed: String = name.nfkd().collect();
    let mut s: String = decomposed
        .chars()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase();
    s = s.replace("_private", " ").replace("_ign", " ");
    s = strip_noise_brackets(&s);
    s = RE_MP3.replace_all(&s, " ").to_string();
    s = RE_PREFIX_NUM.replace(&s, " ").to_string();
    s = RE_FEAT.replace(&s, " ").to_string();
    s = RE_NO_NUM.replace(&s, " ").to_string();
    s = RE_NON_ALNUM.replace_all(&s, " ").to_string();
    let toks: Vec<&str> = s.split_whitespace().filter(|t| !is_noise(t)).collect();
    let mut out: Vec<&str> = Vec::new();
    for t in toks {
        if out.last().map(|last| *last != t).unwrap_or(true) {
            out.push(t);
        }
    }
    out.join(" ")
}

fn token_containment(a: &str, b: &str) -> (f64, usize) {
    let ta: HashSet<&str> = a.split_whitespace().collect();
    let tb: HashSet<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return (0.0, 0);
    }
    let (small, big) = if ta.len() <= tb.len() { (&ta, &tb) } else { (&tb, &ta) };
    let inter = small.iter().filter(|t| big.contains(**t)).count();
    (inter as f64 / small.len() as f64, small.len())
}

/// difflib-like ratio via LCS.
fn sequence_ratio(a: &str, b: &str) -> f64 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (n, m) = (ac.len(), bc.len());
    if n == 0 && m == 0 {
        return 1.0;
    }
    if n == 0 || m == 0 {
        return 0.0;
    }
    let mut prev = vec![0u32; m + 1];
    let mut cur = vec![0u32; m + 1];
    for i in 1..=n {
        for j in 1..=m {
            cur[j] = if ac[i - 1] == bc[j - 1] {
                prev[j - 1] + 1
            } else {
                prev[j].max(cur[j - 1])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
        cur.iter_mut().for_each(|v| *v = 0);
    }
    let lcs = prev[m] as f64;
    2.0 * lcs / (n + m) as f64
}

#[derive(Default)]
struct LyricsFolder {
    mtime: Option<SystemTime>,
    by_key: HashMap<String, Vec<String>>,
    stem_map: HashMap<String, String>,
    fuzzy: HashMap<String, String>,
    built: bool,
}

impl LyricsFolder {
    fn refresh_if_needed(&mut self, folder: &Path) {
        let mtime = std::fs::metadata(folder).and_then(|m| m.modified()).ok();
        if !self.built || mtime != self.mtime {
            self.build(folder, mtime);
        }
    }

    fn build(&mut self, folder: &Path, mtime: Option<SystemTime>) {
        self.mtime = mtime;
        self.by_key.clear();
        self.stem_map.clear();
        self.fuzzy.clear();
        self.built = true;
        let Ok(rd) = std::fs::read_dir(folder) else { return };
        let mut names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        let mut audio_keys: HashSet<String> = HashSet::new();
        for name in &names {
            let ext = ext_lower(name);
            let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if ext == ".lrc" {
                let key = normalize_song_name(&stem);
                let path = folder.join(name).to_string_lossy().to_string();
                self.stem_map.insert(stem.to_lowercase(), path.clone());
                self.by_key.entry(key).or_default().push(path);
            } else if AUDIO_EXTS.contains(&ext.as_str()) {
                audio_keys.insert(normalize_song_name(&stem));
            }
        }
        let unmatched_audio: Vec<String> = audio_keys.iter().filter(|k| !k.is_empty() && !self.by_key.contains_key(*k)).cloned().collect();
        let unmatched_lrc: Vec<String> = self.by_key.keys().filter(|k| !k.is_empty() && !audio_keys.contains(*k)).cloned().collect();
        if unmatched_audio.is_empty() || unmatched_lrc.is_empty() || unmatched_audio.len() * unmatched_lrc.len() > 400_000 {
            return;
        }
        let mut pairs: Vec<(f64, f64, String, String)> = Vec::new();
        for mk in &unmatched_audio {
            for lk in &unmatched_lrc {
                let ratio = sequence_ratio(mk, lk);
                let (ct, nmin) = token_containment(mk, lk);
                if nmin < 2 {
                    continue;
                }
                let strong = nmin >= 3 && ratio >= 0.92;
                let near = nmin == 2 && ratio >= 0.95;
                if strong || near || (nmin >= 3 && ct >= 0.85 && ratio >= 0.72) {
                    pairs.push((ratio + ct, ratio, mk.clone(), lk.clone()));
                }
            }
        }
        pairs.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut used_audio: HashSet<String> = HashSet::new();
        let mut used_lrc: HashSet<String> = HashSet::new();
        for (_score, _ratio, mk, lk) in pairs {
            if used_audio.contains(&mk) || used_lrc.contains(&lk) {
                continue;
            }
            used_audio.insert(mk.clone());
            used_lrc.insert(lk.clone());
            if let Some(paths) = self.by_key.get(&lk) {
                if let Some(first) = paths.first() {
                    self.fuzzy.insert(mk, first.clone());
                }
            }
        }
    }

    fn find(&mut self, folder: &Path, audio_path: &str) -> Option<String> {
        self.refresh_if_needed(folder);
        let stem = Path::new(audio_path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(direct) = self.stem_map.get(&stem.to_lowercase()) {
            return Some(direct.clone());
        }
        let key = normalize_song_name(&stem);
        if key.is_empty() {
            return None;
        }
        if let Some(paths) = self.by_key.get(&key) {
            return paths.first().cloned();
        }
        self.fuzzy.get(&key).cloned()
    }
}

static LYRIC_FOLDERS: LazyLock<Mutex<HashMap<String, LyricsFolder>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static LYRICS_CACHE: LazyLock<Mutex<HashMap<(String, Option<SystemTime>, u64), Option<Lyrics>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn read_lrc_cached(path: &str) -> Option<Lyrics> {
    let st = std::fs::metadata(path).ok()?;
    let key = (path.to_string(), st.modified().ok(), st.len());
    if let Ok(cache) = LYRICS_CACHE.lock() {
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }
    let lyrics = read_lrc(path);
    if let Ok(mut cache) = LYRICS_CACHE.lock() {
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(key, lyrics.clone());
    }
    lyrics
}

/// Find the matching `.lrc` for an audio file in its folder (robust matching).
pub fn lyrics_for(audio_path: &str) -> Option<Lyrics> {
    let folder = Path::new(audio_path).parent()?.to_path_buf();
    if !folder.is_dir() {
        return None;
    }
    let folder_key = folder.to_string_lossy().to_string();
    let path = {
        let mut map = LYRIC_FOLDERS.lock().ok()?;
        if map.len() > 16 {
            map.clear();
        }
        let idx = map.entry(folder_key).or_default();
        idx.find(&folder, audio_path)?
    };
    read_lrc_cached(&path)
}

// --------------------------------------------------------------------------
// sorting
// --------------------------------------------------------------------------

pub fn sort_indices(tracks: &[Track], mode: &str, play_counts: &HashMap<String, u64>) -> Vec<usize> {
    let mut items: Vec<usize> = (0..tracks.len()).collect();
    if mode == "added" || !SORT_MODES.contains(&mode) {
        return items;
    }
    let keys: Vec<String> = tracks.iter().map(|t| norm_key(&t.path)).collect();
    let desc = mode.ends_with("_desc");
    let f = |i: usize| -> f64 { tracks[i].duration.max(0.0) };
    let title_l = |i: usize| tracks[i].title.to_lowercase();
    let artist_l = |i: usize| tracks[i].display_artist().to_lowercase();
    let album_l = |i: usize| {
        let a = tracks[i].album.to_lowercase();
        if a.is_empty() {
            "\u{ffff}".to_string()
        } else {
            a
        }
    };
    let mut cmp: Box<dyn FnMut(usize, usize) -> std::cmp::Ordering> = if mode.starts_with("title_") {
        Box::new(move |a, b| title_l(a).cmp(&title_l(b)).then_with(|| artist_l(a).cmp(&artist_l(b))))
    } else if mode.starts_with("artist_") {
        Box::new(move |a, b| {
            artist_l(a)
                .cmp(&artist_l(b))
                .then_with(|| tracks[a].album.to_lowercase().cmp(&tracks[b].album.to_lowercase()))
                .then_with(|| title_l(a).cmp(&title_l(b)))
        })
    } else if mode.starts_with("album_") {
        Box::new(move |a, b| album_l(a).cmp(&album_l(b)).then_with(|| title_l(a).cmp(&title_l(b))))
    } else if mode.starts_with("duration_") {
        Box::new(move |a, b| {
            f(a).partial_cmp(&f(b))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| title_l(a).cmp(&title_l(b)))
        })
    } else if mode.starts_with("plays_") {
        Box::new(move |a, b| {
            let ca = *play_counts.get(&keys[a]).unwrap_or(&0);
            let cb = *play_counts.get(&keys[b]).unwrap_or(&0);
            ca.cmp(&cb).then_with(|| title_l(a).cmp(&title_l(b))).then_with(|| artist_l(a).cmp(&artist_l(b)))
        })
    } else {
        Box::new(|a, b| a.cmp(&b))
    };
    if desc {
        items.sort_by(|&a, &b| cmp(b, a));
    } else {
        items.sort_by(|&a, &b| cmp(a, b));
    }
    items
}

// --------------------------------------------------------------------------
// persistent state
// --------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<String>,
}

pub struct Store {
    pub base: PathBuf,
    pub dir: PathBuf,
    pub backgrounds_dir: PathBuf,
    pub legacy_state_path: PathBuf,
    pub state_path: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
        let dir = base.join("FedraMusic");
        let backgrounds_dir = dir.join("backgrounds");
        let _ = std::fs::create_dir_all(&dir);
        let state_path = dir.join("state.json");
        let legacy_state_path = base.join("Lumen").join("state.json");
        Self { base, dir, backgrounds_dir, legacy_state_path, state_path }
    }

    pub fn background_path(&self, name: &str) -> String {
        let base = Path::new(name).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if base.is_empty() {
            return String::new();
        }
        let cand = self.backgrounds_dir.join(&base);
        if cand.is_file() {
            cand.to_string_lossy().to_string()
        } else {
            String::new()
        }
    }

    /// Copy an image into the app data folder and return its stored name.
    pub fn import_background(&self, src: &str) -> Result<String, String> {
        let _ = std::fs::create_dir_all(&self.backgrounds_dir);
        let mut ext = ext_lower(src);
        if !IMAGE_EXTS.contains(&ext.as_str()) {
            ext = ".png".into();
        }
        let name = format!("bg_{}{}", random_hex(12), ext);
        let dst = self.backgrounds_dir.join(&name);
        std::fs::copy(src, &dst).map_err(|e| e.to_string())?;
        Ok(name)
    }

    pub fn remove_background(&self, name: &str) {
        let base = Path::new(name).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if !base.is_empty() {
            let _ = std::fs::remove_file(self.backgrounds_dir.join(base));
        }
    }

    pub fn defaults(&self) -> Map<String, Value> {
        let v = json!({
            "tracks": [],
            "favorites": [],
            "playlists": [],
            "recent": [],
            "volume": 0.8,
            "muted": false,
            "shuffle": false,
            "repeat": "off",
            "theme": "dark",
            "last_track": null,
            "size": [1320, 780],
            "volume_v2": true,
            "eq_preset": "flat",
            "eq_gains": [0.0, 0.0, 0.0, 0.0, 0.0],
            "close_to_tray": true,
            "tray_hint_shown": false,
            // optional: absent/null follows the Windows "show animations" setting
            "reduce_motion": null,
            "accent_color": crate::theme::DEFAULT_ACCENT,
            "sort_mode": "added",
            "list_scale": 1.0,
            "sidebar_width": 272,
            "show_lyrics": true,
            "play_counts": {},
            "bg_photo": "",
            "bg_opacity": crate::backdrop::DEFAULT_BG_OPACITY,
            "surface_opacity": crate::backdrop::DEFAULT_SURFACE_OPACITY,
        });
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    /// Load, migrate (Lumen → Fedra Music) and sanitize the state.
    pub fn load(&self) -> Value {
        let mut data = self.defaults();
        let source = if self.state_path.exists() {
            Some(self.state_path.clone())
        } else if self.legacy_state_path.exists() {
            Some(self.legacy_state_path.clone())
        } else {
            None
        };
        let migrating = source.as_ref() == Some(&self.legacy_state_path) && self.legacy_state_path.exists();
        let mut raw = Map::new();
        if let Some(src) = &source {
            if let Ok(text) = std::fs::read_to_string(src) {
                if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&text) {
                    for (k, v) in &m {
                        if data.contains_key(k) {
                            data.insert(k.clone(), v.clone());
                        }
                    }
                    raw = m;
                }
            }
        }
        let g = |d: &Map<String, Value>, k: &str| d.get(k).cloned().unwrap_or(Value::Null);
        let as_str = |v: Option<&Value>| v.and_then(|x| x.as_str()).map(|s| s.to_string());
        let as_f64 = |v: Option<&Value>| v.and_then(|x| x.as_f64());
        let as_bool = |v: Option<&Value>| v.and_then(|x| x.as_bool());

        if migrating {
            data.insert("accent_color".into(), json!(crate::theme::NEUTRAL_ACCENT));
            data.insert("size".into(), json!([1320, 780]));
            let _ = raw.get("sidebar_width");
            data.insert("sidebar_width".into(), json!(272));
            data.insert("list_scale".into(), json!(1.0));
            let photos: Vec<String> = raw
                .get("photos")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let idx = raw.get("photo_index").and_then(|v| v.as_i64()).unwrap_or(0);
            if !photos.is_empty() && idx >= 0 && (idx as usize) < photos.len() {
                let mut src = photos[idx as usize].clone();
                if !Path::new(&src).is_absolute() {
                    src = self.base.join("Lumen").join("backgrounds").join(&src).to_string_lossy().to_string();
                }
                if Path::new(&src).is_file() {
                    if let Ok(name) = self.import_background(&src) {
                        data.insert("bg_photo".into(), json!(name));
                        let op = raw.get("opacity").and_then(|v| v.as_f64()).unwrap_or(0.55).clamp(0.0, 1.0);
                        data.insert("bg_opacity".into(), json!(op));
                    }
                }
            }
        }

        // tracks
        let mut seen: HashSet<String> = HashSet::new();
        let mut tracks: Vec<String> = Vec::new();
        for p in g(&data, "tracks").as_array().cloned().unwrap_or_default() {
            if let Some(p) = p.as_str() {
                if Path::new(p).is_file() {
                    let nk = norm_key(p);
                    if seen.insert(nk) {
                        tracks.push(p.to_string());
                    }
                }
            }
        }

        let mut favs: Vec<String> = Vec::new();
        let mut fav_seen: HashSet<String> = HashSet::new();
        for p in g(&data, "favorites").as_array().cloned().unwrap_or_default() {
            if let Some(p) = p.as_str() {
                let nk = norm_key(p);
                if seen.contains(&nk) && fav_seen.insert(nk) {
                    favs.push(p.to_string());
                }
            }
        }

        let mut playlists: Vec<Value> = Vec::new();
        for pl in g(&data, "playlists").as_array().cloned().unwrap_or_default() {
            let Some(pl) = pl.as_object() else { continue };
            let name = pl.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let pid = pl
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| random_hex(10));
            let mut pl_tracks: Vec<String> = Vec::new();
            let mut pl_seen: HashSet<String> = HashSet::new();
            for p in pl.get("tracks").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
                if let Some(p) = p.as_str() {
                    let nk = norm_key(p);
                    if seen.contains(&nk) && pl_seen.insert(nk) {
                        pl_tracks.push(p.to_string());
                    }
                }
            }
            playlists.push(json!({"id": pid, "name": name, "tracks": pl_tracks}));
        }

        let mut recent: Vec<String> = Vec::new();
        let mut rec_seen: HashSet<String> = HashSet::new();
        for p in g(&data, "recent").as_array().cloned().unwrap_or_default() {
            if let Some(p) = p.as_str() {
                let nk = norm_key(p);
                if seen.contains(&nk) && rec_seen.insert(nk) {
                    recent.push(p.to_string());
                }
            }
        }
        recent.truncate(100);

        let mut volume = as_f64(data.get("volume")).unwrap_or(0.8).clamp(0.0, 1.0);
        let theme = match as_str(data.get("theme")).as_deref() {
            Some("light") => "light",
            Some("auto") => "auto",
            _ => "dark",
        };
        let repeat = match as_str(data.get("repeat")).as_deref() {
            Some("all") => "all",
            Some("one") => "one",
            _ => "off",
        };
        let shuffle = as_bool(data.get("shuffle")).unwrap_or(false);
        let muted = as_bool(data.get("muted")).unwrap_or(false);
        let close_to_tray = as_bool(data.get("close_to_tray")).unwrap_or(true);
        let tray_hint_shown = as_bool(data.get("tray_hint_shown")).unwrap_or(false);
        let show_lyrics = as_bool(data.get("show_lyrics")).unwrap_or(true);
        let mut accent = crate::theme::normalize_accent(&as_str(data.get("accent_color")).unwrap_or_default());
        if accent.eq_ignore_ascii_case("#8E72F2") {
            accent = crate::theme::NEUTRAL_ACCENT.to_string();
        }
        let sort_mode = match as_str(data.get("sort_mode")) {
            Some(m) if SORT_MODES.contains(&m.as_str()) => m,
            _ => "added".to_string(),
        };
        let list_scale = as_f64(data.get("list_scale")).unwrap_or(1.0).clamp(0.85, 1.60);
        let sidebar_width = as_f64(data.get("sidebar_width")).unwrap_or(272.0) as i64;
        let sidebar_width = sidebar_width.clamp(220, 360);

        let mut counts = Map::new();
        if let Some(Value::Object(raw_counts)) = data.get("play_counts") {
            for (k, v) in raw_counts {
                if k.is_empty() {
                    continue;
                }
                let n = match v {
                    Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
                    Value::String(s) => s.parse::<i64>().ok(),
                    Value::Bool(b) => Some(*b as i64),
                    _ => None,
                };
                if let Some(n) = n {
                    if n > 0 {
                        counts.insert(k.clone(), json!(n.min(1_000_000_000)));
                        if counts.len() >= 10_000 {
                            break;
                        }
                    }
                }
            }
        }

        let mut photo_name = as_str(data.get("bg_photo")).unwrap_or_default().trim().to_string();
        if !photo_name.is_empty() {
            photo_name = Path::new(&photo_name)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if !self.backgrounds_dir.join(&photo_name).is_file() {
                photo_name.clear();
            }
        }
        let bg_opacity = as_f64(data.get("bg_opacity")).unwrap_or(0.55).clamp(0.0, 1.0);
        let surface_opacity = as_f64(data.get("surface_opacity")).unwrap_or(0.80).clamp(0.0, 1.0);

        if !raw.is_empty() && !as_bool(raw.get("volume_v2")).unwrap_or(false) {
            volume = legacy_volume_to_new(volume);
        }

        let eq_keys: Vec<&str> = crate::audio::EQ_PRESETS.iter().map(|p| p.0).collect();
        let mut preset = as_str(data.get("eq_preset")).unwrap_or_else(|| "flat".into());
        if !eq_keys.contains(&preset.as_str()) {
            preset = "flat".into();
        }
        let gains: Vec<f64> = if preset == "custom" {
            let raw_gains: Vec<f64> = data
                .get("eq_gains")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect())
                .unwrap_or_default();
            crate::audio::clamp_gains_f64(&raw_gains).to_vec()
        } else {
            crate::audio::preset_gains(&preset).iter().map(|g| *g as f64).collect()
        };

        data.insert("tracks".into(), json!(tracks));
        data.insert("favorites".into(), json!(favs));
        data.insert("playlists".into(), json!(playlists));
        data.insert("recent".into(), json!(recent));
        data.insert("volume".into(), json!(volume));
        data.insert("theme".into(), json!(theme));
        data.insert("repeat".into(), json!(repeat));
        data.insert("shuffle".into(), json!(shuffle));
        data.insert("muted".into(), json!(muted));
        data.insert("close_to_tray".into(), json!(close_to_tray));
        data.insert("tray_hint_shown".into(), json!(tray_hint_shown));
        data.insert("show_lyrics".into(), json!(show_lyrics));
        data.insert("accent_color".into(), json!(accent));
        data.insert("sort_mode".into(), json!(sort_mode));
        data.insert("list_scale".into(), json!(list_scale));
        data.insert("sidebar_width".into(), json!(sidebar_width));
        data.insert("play_counts".into(), Value::Object(counts));
        data.insert("bg_photo".into(), json!(photo_name));
        data.insert("bg_opacity".into(), json!(bg_opacity));
        data.insert("surface_opacity".into(), json!(surface_opacity));
        data.insert("volume_v2".into(), json!(true));
        data.insert("eq_preset".into(), json!(preset));
        data.insert("eq_gains".into(), json!(gains));
        // size stays as provided (clamped below)
        let size_raw = g(&data, "size");
        let mut w = size_raw.get(0).and_then(|v| v.as_f64()).unwrap_or(1320.0) as i64;
        let mut h = size_raw.get(1).and_then(|v| v.as_f64()).unwrap_or(780.0) as i64;
        w = w.clamp(1060, 4000);
        h = h.clamp(660, 3000);
        data.insert("size".into(), json!([w, h]));
        Value::Object(data)
    }

    pub fn save(&self, data: &Value) {
        let tmp = self.state_path.with_extension("tmp");
        match serde_json::to_string_pretty(data) {
            Ok(text) => {
                if std::fs::write(&tmp, text).is_ok() {
                    let _ = std::fs::rename(&tmp, &self.state_path);
                }
            }
            Err(_) => {}
        }
    }
}

pub fn legacy_volume_to_new(old: f64) -> f64 {
    let v = old.clamp(0.0, 1.0);
    if v <= 1e-6 {
        return 0.0;
    }
    1.0 + (v / 0.62).log10() / 2.0
}

pub fn random_hex(n: usize) -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..n).map(|_| format!("{:x}", rng.gen_range(0..16u8))).collect()
}

/// Recursively collect audio files under a folder (sorted names per directory).
pub fn collect_audio_in_folder(folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else if let Some(s) = p.to_str() {
                if is_audio_path(s) {
                    out.push(s.to_string());
                }
            }
        }
    }
    walk(folder, &mut out);
    out
}

pub fn expand_dropped_paths(paths: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            out.extend(collect_audio_in_folder(path));
        } else if is_audio_path(p) && path.is_file() {
            out.push(p.clone());
        }
    }
    out
}
