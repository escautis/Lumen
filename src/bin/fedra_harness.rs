//! Headless test driver for Fedra Music.
//!
//! Runs the real `App::tick` against a bare `egui::Context` (no window, no OS
//! input) and replays a JSON script of pointer / keyboard / wheel / tray
//! actions with synthetic egui events. Built only with `--features harness`:
//!
//!   cargo run --features harness --bin fedra_harness -- script.json result.json

#![recursion_limit = "1024"]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2, ViewportEvent, ViewportId};
use serde_json::{json, Value};

struct Driver {
    ctx: egui::Context,
    screen: (f32, f32),
    t: f64,
    modifiers: Modifiers,
    system_theme: Option<egui::Theme>,
    minimized: bool,
}

impl Driver {
    fn new(w: f32, h: f32) -> Self {
        Self {
            ctx: egui::Context::default(),
            screen: (w, h),
            t: 1.0,
            modifiers: Modifiers::default(),
            system_theme: None,
            minimized: false,
        }
    }

    fn frame(&mut self, app: &mut fedra::App, events: Vec<Event>) {
        self.t += 1.0 / 60.0;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(self.screen.0, self.screen.1))),
            time: Some(self.t),
            predicted_dt: 1.0 / 60.0,
            modifiers: self.modifiers,
            focused: true,
            events,
            system_theme: self.system_theme,
            ..Default::default()
        };
        {
            let vp = raw.viewports.entry(ViewportId::ROOT).or_default();
            if self.minimized {
                vp.minimized = Some(true);
            }
        }
        let ctx = self.ctx.clone();
        let _ = ctx.run(raw, |ctx| app.tick(ctx));
    }

    fn idle(&mut self, app: &mut fedra::App, n: usize) {
        for _ in 0..n {
            self.frame(app, Vec::new());
        }
    }

    fn wait_real(&mut self, app: &mut fedra::App, ms: u64) {
        let t0 = Instant::now();
        loop {
            self.frame(app, Vec::new());
            if t0.elapsed() >= Duration::from_millis(ms) {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        self.idle(app, 2);
    }
}

fn parse_mods(v: &Value) -> Modifiers {
    let mut m = Modifiers::default();
    if let Some(arr) = v.as_array() {
        for x in arr {
            match x.as_str().unwrap_or("") {
                "ctrl" | "control" => {
                    // egui-winit maps Ctrl to both `ctrl` and `command` on Windows.
                    m.ctrl = true;
                    m.command = true;
                }
                "shift" => m.shift = true,
                "alt" => m.alt = true,
                _ => {}
            }
        }
    }
    m
}

fn parse_key(name: &str) -> Option<Key> {
    use Key::*;
    let low = name.to_ascii_lowercase();
    let k = match low.as_str() {
        "space" => Space,
        "enter" | "return" => Enter,
        "tab" => Tab,
        "escape" | "esc" => Escape,
        "backspace" => Backspace,
        "delete" | "del" => Delete,
        "insert" | "ins" => Insert,
        "home" => Home,
        "end" => End,
        "pageup" | "page_up" => PageUp,
        "pagedown" | "page_down" => PageDown,
        "left" | "arrowleft" => ArrowLeft,
        "right" | "arrowright" => ArrowRight,
        "up" | "arrowup" => ArrowUp,
        "down" | "arrowdown" => ArrowDown,
        "," | "comma" => Comma,
        "." | "period" => Period,
        ";" | "semicolon" => Semicolon,
        ":" | "colon" => Colon,
        "!" | "exclamationmark" => Exclamationmark,
        "?" | "questionmark" => Questionmark,
        "/" | "slash" => Slash,
        "\\" | "backslash" => Backslash,
        "[" | "openbracket" => OpenBracket,
        "]" | "closebracket" => CloseBracket,
        "-" | "minus" => Minus,
        "+" | "plus" => Plus,
        "=" | "equals" => Equals,
        "`" | "backtick" => Backtick,
        "'" | "quote" => Quote,
        "|" | "pipe" => Pipe,
        "f1" => F1,
        "f2" => F2,
        "f3" => F3,
        "f4" => F4,
        "f5" => F5,
        "f6" => F6,
        "f7" => F7,
        "f8" => F8,
        "f9" => F9,
        "f10" => F10,
        "f11" => F11,
        "f12" => F12,
        s if s.len() == 1 => {
            let c = s.chars().next().unwrap();
            if c.is_ascii_alphabetic() {
                Key::from_name(&c.to_ascii_uppercase().to_string())?
            } else if let Some(d) = c.to_digit(10) {
                Key::from_name(&format!("Num{d}"))?
            } else {
                return None;
            }
        }
        _ => Key::from_name(name)?,
    };
    Some(k)
}

fn key_event(key: Key, pressed: bool, mods: Modifiers) -> Event {
    Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: mods }
}

fn btn(name: &str) -> PointerButton {
    match name {
        "secondary" | "right" => PointerButton::Secondary,
        "middle" => PointerButton::Middle,
        _ => PointerButton::Primary,
    }
}

fn key_name_basic(c: char) -> Option<Key> {
    if c.is_ascii_alphabetic() {
        Key::from_name(&c.to_ascii_uppercase().to_string())
    } else if c == ' ' {
        Some(Key::Space)
    } else {
        None
    }
}

fn probe(app: &mut fedra::App) -> Value {
    let menu = match &app.menu {
        None => Value::Null,
        Some(fedra::Menu::Sort) => json!("sort"),
        Some(fedra::Menu::Scale) => json!("scale"),
        Some(fedra::Menu::Context { path, add_open, .. }) => {
            json!({"kind": "context", "path": std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().to_string()), "add_open": add_open})
        }
    };
    let modal = match &app.modal {
        None => Value::Null,
        Some(fedra::Modal::NewPlaylist { initial, name }) => json!({"kind": "new_playlist", "initial": initial, "name": name}),
        Some(fedra::Modal::RenamePlaylist { id, name }) => json!({"kind": "rename_playlist", "id": id, "name": name}),
        Some(fedra::Modal::ClearLibrary) => json!({"kind": "clear_library"}),
    };
    let cur = app.index.get(&app.current_key).map(|&i| app.tracks[i].clone());
    let cur_dbg = match &app.view {
        fedra::View::Library => json!({"kind": "library"}),
        fedra::View::Playlists => json!({"kind": "playlists"}),
        fedra::View::Playlist(id) => json!({"kind": "playlist", "id": id}),
        fedra::View::Recent => json!({"kind": "recent"}),
        fedra::View::Settings => json!({"kind": "settings"}),
    };
    let sidebar_rows: Vec<String> = app.rows().iter().map(|&i| app.tracks[i].title.clone()).collect();
    let list_title = app.list_title();
    json!({
        "view": cur_dbg,
        "menu": menu,
        "modal": modal,
        "eq_popup": app.eq_popup,
        "settings_open": app.settings_open,
        "shortcuts_open": app.shortcuts_open,
        "lyrics_expanded": app.lyrics_expanded,
        "reduce_motion": app.reduce_motion,
        "reduce_motion_active": app.reduce_motion_active(),
        "windows_animations": app.windows_animations,
        "theme_dark": app.theme_dark,
        "system_dark": app.system_dark,
        "accent_picker": app.accent_picker,
        "zen": app.zen_mode,
        "hidden": app.hidden,
        "was_minimized": app.was_minimized,
        "quitting": app.quitting,
        "current": cur.as_ref().map(|t| t.title.clone()),
        "current_path": cur.as_ref().map(|t| t.path.clone()),
        "current_key": app.current_key.clone(),
        "state": format!("{:?}", app.audio.state()),
        "pos_ms": app.audio.position_ms(),
        "dur_ms": app.audio.duration_ms(),
        "search": app.search,
        "theme": app.theme_name,
        "accent": app.accent_color,
        "bg_photo": app.bg_photo,
        "bg_opacity": app.bg_opacity,
        "surface_opacity": app.surface_opacity,
        "sort_mode": app.sort_mode,
        "repeat": app.repeat,
        "shuffle": app.shuffle,
        "muted": app.muted,
        "volume": app.volume,
        "favorites": app.favorites.iter().map(|p| std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).collect::<Vec<_>>(),
        "playlists": app.playlists.iter().map(|p| json!({"id": p.id, "name": p.name, "n": p.tracks.len(), "tracks": p.tracks.iter().map(|t| std::path::Path::new(t).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "recent": app.recent.iter().map(|p| std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).collect::<Vec<_>>(),
        "play_counts": app.play_counts.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<BTreeMap<_, _>>(),
        "eq_preset": app.eq_preset,
        "eq_gains": app.eq_gains.to_vec(),
        "show_lyrics": app.show_lyrics,
        "sidebar_width": app.sidebar_width,
        "list_scale": app.list_scale,
        "close_to_tray": app.close_to_tray,
        "tray_hint_shown": app.tray_hint_shown,
        "toast": app.toast.as_ref().map(|(m, _)| m.clone()),
        "tracks_len": app.tracks.len(),
        "has_lyrics": app.lyrics.is_some(),
        "lyric_line": app.last_lyric_line,
        "saved_at": app.save_at.is_some(),
        "sidebar_rows": sidebar_rows,
        "list_title": list_title,
        "frame": app.frame_count,
        "spec_level": app.analyzer.level,
        "spec_bass": app.analyzer.bass,
        "spec_mid": app.analyzer.mid,
        "spec_treble": app.analyzer.treble,
        "spec_wave_max": app.analyzer.wave.iter().fold(0.0f32, |m, v| m.max(v.abs())),
        "palette": app.index.get(&app.current_key).and_then(|&i| app.covers.palette(&app.tracks[i].path)).map(|p| format!("#{:02X}{:02X}{:02X}", p.primary.r, p.primary.g, p.primary.b)),
        "mini_open": app.mini.open,
        "mini_pos": app.mini.pos.map(|p| json!([p.x, p.y])),
        "mini_focused": app.mini.focused,
        "mini_pending": app.mini.pending.is_some(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: fedra_harness <script.json> [result.json]");
        std::process::exit(2);
    }
    let script_path = &args[1];
    let result_path = if args.len() > 2 {
        args[2].clone()
    } else {
        let p = std::path::Path::new(script_path);
        p.with_file_name("harness_result.json").to_string_lossy().to_string()
    };
    let script: Value = serde_json::from_str(&std::fs::read_to_string(script_path).expect("script")).expect("script json");
    let ops = script
        .get("ops")
        .and_then(|v| v.as_array())
        .cloned()
        .or_else(|| script.as_array().cloned())
        .unwrap_or_default();

    let (mut w, mut h) = (1320.0f32, 780.0f32);
    if let Some(a) = script.get("screen") {
        let _ = a;
    }
    let mut d = Driver::new(w, h);
    let mut app = fedra::App::new_with_ctx(&d.ctx, false);
    if script.get("tray").and_then(|v| v.as_bool()).unwrap_or(false) {
        app.tray_present = true;
    }
    // Sem janela nativa no harness: o mini player é desenhado como sobreposição.
    app.mini_overlay = true;
    d.idle(&mut app, 3);

    let mut results: Vec<Value> = Vec::new();
    let flush = |results: &Vec<Value>| {
        let _ = std::fs::write(&result_path, serde_json::to_string_pretty(results).unwrap_or_default());
    };
    flush(&results);

    for op in ops {
        let kind = op.get("op").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "move" => {
                let x = op["x"].as_f64().unwrap_or(0.0) as f32;
                let y = op["y"].as_f64().unwrap_or(0.0) as f32;
                d.frame(&mut app, vec![Event::PointerMoved(Pos2::new(x, y))]);
                d.idle(&mut app, 1);
            }
            "click" => {
                let x = op["x"].as_f64().unwrap_or(0.0) as f32;
                let y = op["y"].as_f64().unwrap_or(0.0) as f32;
                let pos = Pos2::new(x, y);
                let button = btn(op.get("button").and_then(|v| v.as_str()).unwrap_or("primary"));
                let times = if op.get("double").and_then(|v| v.as_bool()).unwrap_or(false) { 2 } else { 1 };
                d.frame(&mut app, vec![Event::PointerMoved(pos)]);
                d.idle(&mut app, 1);
                for _ in 0..times {
                    d.frame(&mut app, vec![Event::PointerButton { pos, button, pressed: true, modifiers: d.modifiers }]);
                    d.frame(&mut app, vec![Event::PointerButton { pos, button, pressed: false, modifiers: d.modifiers }]);
                }
                d.idle(&mut app, 2);
            }
            "drag" => {
                let x0 = op["x0"].as_f64().unwrap_or(0.0) as f32;
                let y0 = op["y0"].as_f64().unwrap_or(0.0) as f32;
                let x1 = op["x1"].as_f64().unwrap_or(0.0) as f32;
                let y1 = op["y1"].as_f64().unwrap_or(0.0) as f32;
                let steps = op.get("steps").and_then(|v| v.as_u64()).unwrap_or(10);
                let button = btn(op.get("button").and_then(|v| v.as_str()).unwrap_or("primary"));
                let p0 = Pos2::new(x0, y0);
                d.frame(&mut app, vec![Event::PointerMoved(p0)]);
                d.frame(&mut app, vec![Event::PointerButton { pos: p0, button, pressed: true, modifiers: d.modifiers }]);
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let p = Pos2::new(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    d.frame(&mut app, vec![Event::PointerMoved(p)]);
                }
                let p1 = Pos2::new(x1, y1);
                d.frame(&mut app, vec![Event::PointerButton { pos: p1, button, pressed: false, modifiers: d.modifiers }]);
                d.idle(&mut app, 2);
            }
            "wheel" => {
                let x = op["x"].as_f64().unwrap_or(0.0) as f32;
                let y = op["y"].as_f64().unwrap_or(0.0) as f32;
                let dy = op["dy"].as_f64().unwrap_or(0.0) as f32;
                let pos = Pos2::new(x, y);
                d.frame(&mut app, vec![Event::PointerMoved(pos)]);
                d.idle(&mut app, 1);
                d.frame(&mut app, vec![Event::MouseWheel { unit: MouseWheelUnit::Line, delta: Vec2::new(0.0, dy), modifiers: d.modifiers }]);
                d.idle(&mut app, 2);
            }
            "key" => {
                let name = op.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let times = op.get("times").and_then(|v| v.as_u64()).unwrap_or(1);
                let mods = op.get("mods").map(parse_mods).unwrap_or_default();
                let Some(key) = parse_key(name) else {
                    results.push(json!({"op": "key", "error": format!("unknown key {name}")}));
                    continue;
                };
                for _ in 0..times {
                    let prev = d.modifiers;
                    d.modifiers = mods;
                    d.frame(&mut app, vec![key_event(key, true, mods)]);
                    d.frame(&mut app, vec![key_event(key, false, mods)]);
                    d.modifiers = prev;
                    d.idle(&mut app, 1);
                }
                d.idle(&mut app, 1);
            }
            "type" => {
                let text = op.get("text").and_then(|v| v.as_str()).unwrap_or("");
                for ch in text.chars() {
                    let s: String = ch.to_string();
                    if let Some(k) = key_name_basic(ch) {
                        d.frame(&mut app, vec![key_event(k, true, d.modifiers), Event::Text(s)]);
                        d.frame(&mut app, vec![key_event(k, false, d.modifiers)]);
                    } else {
                        d.frame(&mut app, vec![Event::Text(s)]);
                    }
                    d.idle(&mut app, 1);
                }
                d.idle(&mut app, 1);
            }
            "keydown" => {
                let name = op.get("key").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(key) = parse_key(name) {
                    d.frame(&mut app, vec![key_event(key, true, d.modifiers)]);
                    d.idle(&mut app, 1);
                }
            }
            "keyup" => {
                let name = op.get("key").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(key) = parse_key(name) {
                    d.frame(&mut app, vec![key_event(key, false, d.modifiers)]);
                    d.idle(&mut app, 1);
                }
            }
            "frames" => {
                let n = op.get("n").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
                d.idle(&mut app, n);
            }
            "sleep" => {
                let ms = op.get("ms").and_then(|v| v.as_u64()).unwrap_or(100);
                d.wait_real(&mut app, ms);
            }
            "probe" => {
                let name = op.get("name").and_then(|v| v.as_str()).unwrap_or("probe").to_string();
                let mut v = probe(&mut app);
                v["op"] = json!("probe");
                v["name"] = json!(name);
                results.push(v);
                flush(&results);
            }
            "tray" => {
                let msg = op.get("msg").and_then(|v| v.as_str()).unwrap_or("");
                let m = match msg {
                    "show" => Some(fedra::TrayMsg::Show),
                    "toggle" => Some(fedra::TrayMsg::Toggle),
                    "prev" => Some(fedra::TrayMsg::Prev),
                    "next" => Some(fedra::TrayMsg::Next),
                    "quit" => Some(fedra::TrayMsg::Quit),
                    "mini" => {
                        let rect = op.get("rect").and_then(|v| v.as_array()).and_then(|a| {
                            let v: Vec<f32> = a.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                            if v.len() == 4 { Some([v[0], v[1], v[2], v[3]]) } else { None }
                        });
                        Some(fedra::TrayMsg::Mini { rect })
                    }
                    "mini_open" => Some(fedra::TrayMsg::MiniOpen),
                    _ => None,
                };
                if let Some(m) = m {
                    let _ = app.tray_tx.send(m);
                }
                d.idle(&mut app, 3);
            }
            "close" => {
                d.t += 1.0 / 60.0;
                let mut raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(d.screen.0, d.screen.1))),
                    time: Some(d.t),
                    predicted_dt: 1.0 / 60.0,
                    modifiers: d.modifiers,
                    focused: true,
                    ..Default::default()
                };
                raw.viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
                let ctx = d.ctx.clone();
                let _ = ctx.run(raw, |ctx| app.tick(ctx));
                d.idle(&mut app, 2);
            }
            "resize" => {
                w = op["w"].as_f64().unwrap_or(1320.0) as f32;
                h = op["h"].as_f64().unwrap_or(780.0) as f32;
                d.screen = (w, h);
                d.idle(&mut app, 3);
            }
            "system_theme" => {
                let name = op.get("value").and_then(|v| v.as_str()).unwrap_or("none");
                d.system_theme = match name {
                    "dark" => Some(egui::Theme::Dark),
                    "light" => Some(egui::Theme::Light),
                    _ => None,
                };
                d.idle(&mut app, 2);
            }
            "drop" => {
                // simulate dropping files: enqueue through the public helper
                let paths: Vec<String> = op
                    .get("paths")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                app.enqueue_paths(&paths);
                d.wait_real(&mut app, 400);
            }
            "minimize" => {
                d.minimized = op.get("value").and_then(|v| v.as_bool()).unwrap_or(true);
                d.idle(&mut app, 2);
            }
            "shortcuts" => {
                app.shortcuts_open = op.get("value").and_then(|v| v.as_bool()).unwrap_or(true);
                d.idle(&mut app, 1);
            }
            "lyrics_expanded" => {
                app.lyrics_expanded = op.get("value").and_then(|v| v.as_bool()).unwrap_or(true);
                d.idle(&mut app, 1);
            }
            "reduce_motion" => {
                let v = match op.get("value").and_then(|v| v.as_str()).unwrap_or("auto") {
                    "on" => Some(true),
                    "off" => Some(false),
                    _ => None,
                };
                app.set_reduce_motion(v);
                d.idle(&mut app, 1);
            }
            "save" => {
                app.save();
                d.idle(&mut app, 1);
            }
            "state_dump" => {
                let mut v = probe(&mut app);
                v["op"] = json!("state_dump");
                results.push(v);
                flush(&results);
            }
            other => {
                results.push(json!({"op": "unknown", "kind": other}));
            }
        }
    }
    let mut v = probe(&mut app);
    v["op"] = json!("final");
    results.push(v);
    flush(&results);
    // exit without running audio stream destructors hanging
    std::process::exit(0);
}
