//! Application state, playback orchestration, persistence and the eframe entry point.
//! The UI itself lives in `ui/` and is driven by `App::tick`, which can also run
//! inside a bare `egui::Context` (see `src/bin/fedra_harness.rs`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, Context, Key, Modifiers, Pos2, TextureHandle, TextureOptions, ViewportCommand};
use serde_json::{json, Value};

use crate::audio::{AudioEngine, Evt, PlayState};
use crate::backdrop::Backdrop;
use crate::library::{CoverStore, Lyrics, Playlist, Store, Track};
use crate::spectrum::Analyzer;
use crate::theme::Theme;
use crate::{audio, backdrop, library, theme, widgets};

pub const APP_NAME: &str = "Fedra Music";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FAVORITES_ID: &str = "__favorites__";

/// OS theme reported by the windowing backend (real-time on Windows).
fn system_theme_from_ctx(ctx: &Context) -> Option<bool> {
    ctx.system_theme().map(|t| t == egui::Theme::Dark)
}

/// Registry fallback for the Windows "choose your default app mode" setting.
fn query_system_dark() -> Option<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).to_lowercase();
        let tok = s.split_whitespace().last()?;
        let hex = tok.strip_prefix("0x")?;
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(v == 0)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Windows "Show animations in Windows" preference (Settings > Accessibility >
/// Visual effects). `Some(true)` = animations enabled, `Some(false)` = reduce
/// motion requested by the OS, `None` = could not be read.
#[cfg(windows)]
fn query_windows_animations() -> Option<bool> {
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut core::ffi::c_void, win_ini: u32) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut core::ffi::c_void,
            0,
        )
    };
    if ok != 0 {
        Some(enabled != 0)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn query_windows_animations() -> Option<bool> {
    None
}

/// Win32 WINDOWPLACEMENT (POINT pairs flattened, RECT flattened).
#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct WinPlacement {
    length: u32,
    flags: u32,
    show_cmd: u32,
    pt_min_x: i32,
    pt_min_y: i32,
    pt_max_x: i32,
    pt_max_y: i32,
    rc_left: i32,
    rc_top: i32,
    rc_right: i32,
    rc_bottom: i32,
}

#[cfg(windows)]
impl WinPlacement {
    fn blank() -> Self {
        Self {
            length: std::mem::size_of::<WinPlacement>() as u32,
            flags: 0,
            show_cmd: 0,
            pt_min_x: 0,
            pt_min_y: 0,
            pt_max_x: 0,
            pt_max_y: 0,
            rc_left: 0,
            rc_top: 0,
            rc_right: 0,
            rc_bottom: 0,
        }
    }
}

#[cfg(windows)]
static SAVED_PLACEMENT: std::sync::Mutex<Option<WinPlacement>> = std::sync::Mutex::new(None);
#[cfg(windows)]
static SAVED_MAXIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Locate the eframe main window (the one caption window owned by this process
/// whose title contains the app name).
#[cfg(windows)]
fn main_window_hwnd() -> isize {
    use std::sync::atomic::{AtomicIsize, Ordering};
    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn GetClassNameW(hwnd: isize, buf: *mut u16, len: i32) -> i32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, len: i32) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    const GWL_STYLE: i32 = -16;
    const WS_CAPTION: isize = 0x00C0_0000;

    unsafe extern "system" fn find(hwnd: isize, lparam: isize) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != GetCurrentProcessId() {
            return 1;
        }
        if GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_CAPTION != WS_CAPTION {
            return 1;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
        if String::from_utf16_lossy(&cls[..n.min(cls.len())]).starts_with("tray_icon_app") {
            return 1;
        }
        let mut title = [0u16; 160];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        if n == 0 {
            return 1;
        }
        if !String::from_utf16_lossy(&title[..n.min(title.len())]).contains(APP_NAME) {
            return 1;
        }
        *(lparam as *mut isize) = hwnd;
        0
    }

    let mut hwnd = MAIN_HWND.load(Ordering::Relaxed);
    if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 {
        let mut found: isize = 0;
        unsafe {
            EnumWindows(find, &mut found as *mut isize as isize);
        }
        hwnd = found;
        MAIN_HWND.store(hwnd, Ordering::Relaxed);
    }
    hwnd
}

/// Remember the normal (restored) placement while the window still has one.
/// Hiding an iconic window makes Windows overwrite its normal rect with the
/// off-screen (-32000) iconic coordinates, so the tray restore needs this.
#[cfg(windows)]
fn remember_main_placement() {
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowPlacement(hwnd: isize, wp: *mut WinPlacement) -> i32;
    }
    let hwnd = main_window_hwnd();
    if hwnd == 0 {
        return;
    }
    let mut wp = WinPlacement::blank();
    let ok = unsafe { GetWindowPlacement(hwnd, &mut wp) };
    if ok == 0 {
        return;
    }
    if wp.rc_right - wp.rc_left >= 200 && wp.rc_left > -10_000 && wp.rc_bottom - wp.rc_top >= 200 {
        // WPF_RESTORETOMAXIMIZED: the window was maximized before minimizing.
        SAVED_MAXIMIZED.store(wp.flags & 0x0000_0002 != 0, Ordering::Relaxed);
        if let Ok(mut slot) = SAVED_PLACEMENT.lock() {
            *slot = Some(wp);
        }
    }
}

/// Bring the main Fedra window back to the screen before asking egui for a
/// repaint. A hidden winit window gets no WM_PAINT, so `request_repaint()`
/// alone would never run another frame: the tray callbacks use this to wake
/// the event loop when the window was hidden/minimized to the tray.
#[cfg(windows)]
fn reveal_main_window() {
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowPlacement(hwnd: isize, wp: *mut WinPlacement) -> i32;
        fn SetWindowPlacement(hwnd: isize, wp: *const WinPlacement) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    const SW_SHOWNORMAL: i32 = 1;
    const SW_SHOWMAXIMIZED: i32 = 3;
    const SW_RESTORE: i32 = 9;

    let hwnd = main_window_hwnd();
    if hwnd == 0 {
        return;
    }
    let hidden_or_iconic = unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 };
    if !hidden_or_iconic {
        return;
    }
    // If the OS window placement was clobbered to the iconic off-screen rect
    // (hidden while minimized), put the remembered normal rect back first.
    let mut wp = WinPlacement::blank();
    let broken = unsafe { GetWindowPlacement(hwnd, &mut wp) } != 0
        && (wp.rc_right - wp.rc_left < 200 || wp.rc_left <= -10_000 || wp.rc_top <= -10_000);
    if broken {
        let saved = SAVED_PLACEMENT.lock().ok().and_then(|g| *g);
        if let Some(mut sp) = saved {
            sp.show_cmd = if SAVED_MAXIMIZED.load(Ordering::Relaxed) { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
            unsafe {
                SetWindowPlacement(hwnd, &sp);
                ShowWindow(hwnd, sp.show_cmd as i32);
            }
            return;
        }
    }
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
    }
}

/// Win32 RECT.
#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Whether this process owns the real main Win32 window (false in the harness).
#[cfg(windows)]
pub(crate) fn has_real_window() -> bool {
    main_window_hwnd() != 0
}

#[cfg(not(windows))]
pub(crate) fn has_real_window() -> bool {
    false
}

/// Park the main window off-screen while keeping it "visible": a hidden Win32
/// window receives no WM_PAINT, so the egui loop would stop running. Marking
/// it as a tool window also removes it from the taskbar and Alt+Tab. Returns
/// false when there is no real window (test harness).
#[cfg(windows)]
fn park_main_window() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, val: isize) -> isize;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetWindowRect(hwnd: isize, rc: *mut WinRect) -> i32;
        fn GetWindowPlacement(hwnd: isize, wp: *mut WinPlacement) -> i32;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    const SWP_NOSIZE: u32 = 0x1;
    const SWP_NOZORDER: u32 = 0x4;
    const SWP_NOACTIVATE: u32 = 0x10;
    const SWP_FRAMECHANGED: u32 = 0x20;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;

    let hwnd = main_window_hwnd();
    if hwnd == 0 {
        return false;
    }
    remember_main_placement();
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex & WS_EX_TOOLWINDOW == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW);
        }
        // Minimized windows report the tiny iconic placeholder rect, so the
        // width comes from the remembered normal placement when available.
        let mut w = 0i32;
        let mut wp = WinPlacement::blank();
        if GetWindowPlacement(hwnd, &mut wp) != 0 {
            w = (wp.rc_right - wp.rc_left).max(200);
        }
        if w <= 200 {
            let mut rc = WinRect::default();
            GetWindowRect(hwnd, &mut rc);
            w = (rc.right - rc.left).max(200);
        }
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        // Coming from minimize: leave the iconic state without activating or
        // flashing on screen, then move beyond the virtual screen edge.
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(hwnd, 0, vx - w - 64, vy + 32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
    true
}

/// Bring the parked main window back to its normal (or maximized) placement
/// and restore its taskbar presence.
#[cfg(windows)]
fn unpark_main_window() {
    use std::sync::atomic::Ordering;
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, val: isize) -> isize;
        fn SetWindowPlacement(hwnd: isize, wp: *const WinPlacement) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    const SW_SHOWNORMAL: i32 = 1;
    const SW_SHOWMAXIMIZED: i32 = 3;
    const SW_SHOW: i32 = 5;
    const SWP_NOSIZE: u32 = 0x1;
    const SWP_NOMOVE: u32 = 0x2;
    const SWP_NOZORDER: u32 = 0x4;
    const SWP_NOACTIVATE: u32 = 0x10;
    const SWP_FRAMECHANGED: u32 = 0x20;

    let hwnd = main_window_hwnd();
    if hwnd == 0 {
        return;
    }
    let saved = SAVED_PLACEMENT.lock().ok().and_then(|g| *g);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex & WS_EX_TOOLWINDOW != 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !WS_EX_TOOLWINDOW);
        }
        if let Some(mut sp) = saved {
            sp.flags = 0;
            sp.show_cmd = if SAVED_MAXIMIZED.load(Ordering::Relaxed) { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
            SetWindowPlacement(hwnd, &sp);
            ShowWindow(hwnd, sp.show_cmd as i32);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        SetForegroundWindow(hwnd);
    }
}

/// Primary monitor work area (taskbar excluded) in physical pixels.
#[cfg(windows)]
fn primary_work_area() -> Option<[f32; 4]> {
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut core::ffi::c_void, win_ini: u32) -> i32;
    }
    const SPI_GETWORKAREA: u32 = 0x0030;
    let mut rc = WinRect::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut WinRect as *mut core::ffi::c_void, 0) };
    if ok != 0 && rc.right > rc.left && rc.bottom > rc.top {
        Some([rc.left as f32, rc.top as f32, rc.right as f32, rc.bottom as f32])
    } else {
        None
    }
}

#[cfg(not(windows))]
fn primary_work_area() -> Option<[f32; 4]> {
    None
}

/// Scale factor of the primary monitor (where the taskbar lives).
#[cfg(windows)]
fn primary_dpi_scale() -> Option<f32> {
    #[link(name = "user32")]
    extern "system" {
        fn GetDpiForSystem() -> u32;
    }
    let dpi = unsafe { GetDpiForSystem() };
    if (72..=480).contains(&dpi) {
        Some(dpi as f32 / 96.0)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn primary_dpi_scale() -> Option<f32> {
    None
}

/// Localiza a janela do pop-up do mini player (título próprio, sem o nome do
/// app para não se confundir com a janela principal).
#[cfg(windows)]
pub fn mini_window_hwnd() -> isize {
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, len: i32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    unsafe extern "system" fn find(hwnd: isize, lparam: isize) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != GetCurrentProcessId() {
            return 1;
        }
        let mut title = [0u16; 64];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        if String::from_utf16_lossy(&title[..n.min(title.len())]) != "Fedra Mini" {
            return 1;
        }
        *(lparam as *mut isize) = hwnd;
        0
    }
    let mut found: isize = 0;
    unsafe {
        EnumWindows(find, &mut found as *mut isize as isize);
    }
    found
}

/// Marca a janela do pop-up como janela de ferramenta antes de mostrá-la.
/// Além de mantê-la fora da barra de tarefas e do Alt+Tab, evita que
/// animações de abertura de janela (inclusive mods de terceiros que as
/// aplicam) a cubram com uma cortina escura por alguns instantes.
#[cfg(windows)]
pub fn mark_mini_toolwindow() {
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, val: isize) -> isize;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    let hwnd = mini_window_hwnd();
    if hwnd == 0 {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex & WS_EX_TOOLWINDOW == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW);
        }
    }
}

#[cfg(not(windows))]
pub fn mark_mini_toolwindow() {}

/// A janela do pop-up já existe e está visível para o DWM?
#[cfg(windows)]
pub fn mini_window_shown() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn IsWindowVisible(hwnd: isize) -> i32;
    }
    let h = mini_window_hwnd();
    h != 0 && unsafe { IsWindowVisible(h) != 0 }
}

#[cfg(not(windows))]
pub fn mini_window_shown() -> bool {
    false
}

/// Reaplica a transparência real (DWM blur-behind com região vazia) na janela
/// do pop-up. O winit pede isso ao criar a janela, mas o pop-up nasce oculto
/// para não piscar no tamanho errado e o pedido se perde ao mostrá-lo depois;
/// refazer com a janela já visível deixa os cantos arredondados e a sombra
/// realmente transparentes sobre o desktop.
#[cfg(windows)]
pub fn fix_mini_transparency() {
    #[repr(C)]
    struct DwmBlurBehind {
        flags: u32,
        enable: i32,
        blur_region: isize,
        transition_on_maximized: i32,
    }
    // A importação direta de dwmapi não existe no MinGW GNU; carrega-se a DLL
    // em tempo de execução (o Windows sempre a tem).
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> isize;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    const DWM_BB_ENABLE: u32 = 0x1;
    const DWM_BB_BLURREGION: u32 = 0x2;
    let hwnd = mini_window_hwnd();
    if hwnd == 0 {
        return;
    }
    let dll: Vec<u16> = "dwmapi.dll".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module == 0 {
            return;
        }
        let proc = GetProcAddress(module, b"DwmEnableBlurBehindWindow\0".as_ptr());
        if proc == 0 {
            return;
        }
        let enable_blur: unsafe extern "system" fn(isize, *const DwmBlurBehind) -> i32 =
            std::mem::transmute(proc);
        let region = CreateRectRgn(0, 0, -1, -1);
        let bb = DwmBlurBehind {
            flags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            enable: 1,
            blur_region: region,
            transition_on_maximized: 0,
        };
        enable_blur(hwnd, &bb);
        DeleteObject(region);
    }
}

#[cfg(not(windows))]
pub fn fix_mini_transparency() {}

#[cfg(not(windows))]
fn remember_main_placement() {}

#[cfg(not(windows))]
fn reveal_main_window() {}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Library,
    Playlists,
    Playlist(String),
    Recent,
    Settings,
}

#[derive(Clone, Debug)]
pub enum Modal {
    NewPlaylist { initial: Option<String>, name: String },
    RenamePlaylist { id: String, name: String },
    ClearLibrary,
}

#[derive(Clone, Debug)]
pub enum Menu {
    Sort,
    Scale,
    Context { path: String, pos: Pos2, add_open: bool },
}

#[derive(Clone, Debug)]
pub enum TrayMsg {
    Show,
    /// Clique esquerdo na bandeja: alterna o mini player (ou foca a janela
    /// principal quando ela está visível). `rect` é o retângulo físico do ícone.
    Mini { rect: Option<[f32; 4]> },
    /// Duplo clique na bandeja: abre a janela principal.
    MiniOpen,
    Toggle,
    Prev,
    Next,
    Quit,
}

pub struct App {
    pub store: Store,
    pub state: Value,
    // theme & backdrop
    pub theme_name: String,
    pub accent_color: String,
    pub theme: Theme,
    pub backdrop: Backdrop,
    pub bg_photo: String,
    pub bg_opacity: f32,
    pub surface_opacity: f32,
    pub window_rect: egui::Rect,
    /// Effective resolved darkness of the active theme (auto resolves to the OS).
    pub theme_dark: bool,
    /// Last seen OS preference: Some(true) = dark apps, Some(false) = light.
    pub system_dark: Option<bool>,
    pub theme_poll_at: Option<Instant>,
    pub brand: Option<TextureHandle>,
    // library
    pub tracks: Vec<Track>,
    pub keys: Vec<String>,
    pub index: HashMap<String, usize>,
    pub favorites: Vec<String>,
    pub fav_keys: HashSet<String>,
    pub playlists: Vec<Playlist>,
    pub recent: Vec<String>,
    pub play_counts: HashMap<String, u64>,
    // playback
    pub queue: Vec<String>,
    pub current_key: String,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: String,
    pub eq_preset: String,
    pub eq_gains: [f32; 5],
    pub sort_mode: String,
    pub list_scale: f32,
    pub sidebar_width: f32,
    pub show_lyrics: bool,
    pub close_to_tray: bool,
    pub tray_hint_shown: bool,
    /// Explicit "Reduzir animações" choice; `None` follows the Windows setting.
    pub reduce_motion: Option<bool>,
    /// Cached Windows "show animations" preference (true = animations on).
    pub windows_animations: Option<bool>,
    pub anim_poll_at: Option<Instant>,
    pub shuffle_queue: Vec<String>,
    pub history: Vec<String>,
    pub lyrics: Option<Lyrics>,
    pub current_duration: f64,
    // navigation
    pub view: View,
    pub nav_hist: Vec<View>,
    pub nav_idx: usize,
    pub zen_mode: bool,
    // audio + textures
    pub audio: AudioEngine,
    pub analyzer: Analyzer,
    pub covers: CoverStore,
    pub default_cover: Option<TextureHandle>,
    pub tick_at: Option<Instant>,
    // ui ephemeral
    pub search: String,
    pub settings_open: bool,
    /// Transient: whether the floating lyrics panel is expanded on narrow windows.
    pub lyrics_expanded: bool,
    /// Transient: keyboard shortcuts overlay.
    pub shortcuts_open: bool,
    pub eq_popup: bool,
    pub menu: Option<Menu>,
    pub modal: Option<Modal>,
    pub modal_focus: bool,
    pub accent_picker: bool,
    pub seeking: bool,
    pub sidebar_drag: bool,
    pub scanning: bool,
    pub scan_rx: Option<Receiver<Vec<Track>>>,
    pub pending_paths: Vec<String>,
    pub save_at: Option<Instant>,
    pub scroll_to_key: Option<String>,
    pub last_lyric_line: usize,
    pub last_size: (f32, f32),
    pub hidden: bool,
    /// Latches a minimize gesture already turned into "hide to tray".
    pub was_minimized: bool,
    pub quitting: bool,
    pub toast: Option<(String, Instant)>,
    pub drag_hover: bool,
    pub frame_count: u64,
    // tray
    pub tray: Option<tray_icon::TrayIcon>,
    pub tray_toggle_item: Option<muda::MenuItem>,
    pub tray_tx: Sender<TrayMsg>,
    pub tray_rx: Receiver<TrayMsg>,
    pub tray_prev_state: Option<PlayState>,
    /// True when a tray icon exists (or is emulated by the test harness).
    pub tray_present: bool,
    /// Mini player pop-up da bandeja.
    pub mini: crate::ui::MiniState,
    /// Ignora transições de minimizar até este instante (logo após restaurar).
    pub suppress_minimize_until: Option<Instant>,
    /// Harness de testes: desenha o mini player como sobreposição no contexto
    /// raiz em vez de abrir uma janela própria.
    pub mini_overlay: bool,
    // test harness (enabled only when FEDRA_TEST_DIR is set)
    pub test_dir: Option<std::path::PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::new_with_ctx(&cc.egui_ctx, true)
    }

    /// Build the app around an existing egui context. `with_tray = false` skips
    /// creating the OS tray icon (used by the in-process test harness).
    pub fn new_with_ctx(ctx: &Context, with_tray: bool) -> Self {
        widgets::setup_fonts(ctx);
        widgets::setup_style(ctx);

        let store = Store::new();
        let mut state = store.load();
        let _now = Instant::now();

        let get_str = |s: &Value, k: &str| s.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_default();
        let get_f = |s: &Value, k: &str, d: f32| s.get(k).and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(d);
        let get_b = |s: &Value, k: &str, d: bool| s.get(k).and_then(|v| v.as_bool()).unwrap_or(d);

        let theme_name = match get_str(&state, "theme").as_str() {
            "light" => "light".to_string(),
            "auto" => "auto".to_string(),
            _ => "dark".to_string(),
        };
        let accent_color = theme::normalize_accent(&get_str(&state, "accent_color"));
        let system_dark = system_theme_from_ctx(ctx).or_else(query_system_dark);
        let theme_dark = match theme_name.as_str() {
            "light" => false,
            "auto" => system_dark.unwrap_or(true),
            _ => true,
        };
        let theme = theme::derive(theme_dark, &accent_color);

        let bg_photo = get_str(&state, "bg_photo");
        let bg_opacity = get_f(&state, "bg_opacity", backdrop::DEFAULT_BG_OPACITY).clamp(0.0, 1.0);
        let surface_opacity = get_f(&state, "surface_opacity", backdrop::DEFAULT_SURFACE_OPACITY).clamp(0.0, 1.0);

        let mut backdrop = Backdrop::new();
        backdrop.photo_opacity = bg_opacity;
        backdrop.surface_opacity = surface_opacity;
        let mut bg_photo = bg_photo;
        if !bg_photo.is_empty() {
            let full = store.background_path(&bg_photo);
            if full.is_empty() || !backdrop.set_photo(ctx, &full) {
                bg_photo.clear();
            }
        }
        state["bg_photo"] = json!(bg_photo);

        // default cover art
        let default_cover = {
            let bytes: &[u8] = include_bytes!("../assets/default_cover.png");
            image::load_from_memory(bytes).ok().map(|im| {
                let img = library::square_thumb(&im.to_rgba8(), 640);
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture("default_cover", ci, TextureOptions::LINEAR)
            })
        };

        // brand mark (top bar, rounded corners already baked in assets/brand.png)
        let brand = {
            let bytes: &[u8] = include_bytes!("../assets/brand.png");
            image::load_from_memory(bytes).ok().map(|im| {
                let img = im.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture("brand", ci, TextureOptions::LINEAR)
            })
        };

        // library
        let mut tracks: Vec<Track> = Vec::new();
        if let Some(arr) = state.get("tracks").and_then(|v| v.as_array()) {
            for p in arr {
                if let Some(p) = p.as_str() {
                    tracks.push(library::read_track(p));
                }
            }
        }
        let keys: Vec<String> = tracks.iter().map(|t| library::norm_key(&t.path)).collect();
        let index: HashMap<String, usize> = keys.iter().enumerate().map(|(i, k)| (k.clone(), i)).collect();

        let favorites: Vec<String> = state
            .get("favorites")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let fav_keys: HashSet<String> = favorites.iter().map(|p| library::norm_key(p)).collect();

        let playlists: Vec<Playlist> = state
            .get("playlists")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|pl| {
                        let o = pl.as_object()?;
                        Some(Playlist {
                            id: o.get("id")?.as_str()?.to_string(),
                            name: o.get("name")?.as_str()?.to_string(),
                            tracks: o
                                .get("tracks")
                                .and_then(|t| t.as_array())
                                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                                .unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let recent: Vec<String> = state
            .get("recent")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();

        let mut play_counts: HashMap<String, u64> = HashMap::new();
        if let Some(obj) = state.get("play_counts").and_then(|v| v.as_object()) {
            for (k, v) in obj {
                let n = v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)).unwrap_or(0);
                if n > 0 && !k.is_empty() {
                    play_counts.insert(k.clone(), n);
                }
            }
        }

        let volume = get_f(&state, "volume", 0.8).clamp(0.0, 1.0);
        let muted = get_b(&state, "muted", false);
        let shuffle = get_b(&state, "shuffle", false);
        let repeat = match get_str(&state, "repeat").as_str() {
            "all" => "all".to_string(),
            "one" => "one".to_string(),
            _ => "off".to_string(),
        };
        let eq_preset = match get_str(&state, "eq_preset").as_str() {
            "" => "flat".to_string(),
            s => s.to_string(),
        };
        let eq_gains = audio::clamp_gains(
            &state
                .get("eq_gains")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect::<Vec<f32>>())
                .unwrap_or_default(),
        );
        let sort_mode = match get_str(&state, "sort_mode").as_str() {
            m if library::SORT_MODES.contains(&m) => m.to_string(),
            _ => "added".to_string(),
        };
        let list_scale = get_f(&state, "list_scale", 1.0).clamp(0.85, 1.60);
        let sidebar_width = get_f(&state, "sidebar_width", 272.0).clamp(220.0, 360.0);
        let show_lyrics = get_b(&state, "show_lyrics", true);
        let close_to_tray = get_b(&state, "close_to_tray", true);
        let tray_hint_shown = get_b(&state, "tray_hint_shown", false);
        let reduce_motion = state.get("reduce_motion").and_then(|v| v.as_bool());
        let windows_animations = query_windows_animations();

        let (tray_tx, tray_rx) = mpsc::channel::<TrayMsg>();

        let mut app = Self {
            store,
            state,
            theme_name,
            accent_color,
            theme,
            backdrop,
            bg_photo,
            bg_opacity,
            surface_opacity,
            window_rect: egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1320.0, 780.0)),
            theme_dark,
            system_dark,
            theme_poll_at: None,
            brand,
            tracks,
            keys,
            index,
            favorites,
            fav_keys,
            playlists,
            recent,
            play_counts,
            queue: Vec::new(),
            current_key: String::new(),
            volume,
            muted,
            shuffle,
            repeat,
            eq_preset,
            eq_gains,
            sort_mode,
            list_scale,
            sidebar_width,
            show_lyrics,
            close_to_tray,
            tray_hint_shown,
            reduce_motion,
            windows_animations,
            anim_poll_at: None,
            shuffle_queue: Vec::new(),
            history: Vec::new(),
            lyrics: None,
            current_duration: 0.0,
            view: View::Library,
            nav_hist: vec![View::Library],
            nav_idx: 0,
            zen_mode: false,
            audio: AudioEngine::new(volume, muted, eq_gains),
            analyzer: Analyzer::new(),
            covers: CoverStore::new(ctx),
            default_cover,
            tick_at: None,
            search: String::new(),
            settings_open: false,
            lyrics_expanded: false,
            shortcuts_open: false,
            eq_popup: false,
            menu: None,
            modal: None,
            modal_focus: false,
            accent_picker: false,
            seeking: false,
            sidebar_drag: false,
            scanning: false,
            scan_rx: None,
            pending_paths: Vec::new(),
            save_at: None,
            scroll_to_key: None,
            last_lyric_line: usize::MAX,
            last_size: (1320.0, 780.0),
            hidden: false,
            was_minimized: false,
            quitting: false,
            toast: None,
            drag_hover: false,
            frame_count: 0,
            tray: None,
            tray_toggle_item: None,
            tray_tx,
            tray_rx,
            tray_prev_state: None,
            tray_present: false,
            mini: crate::ui::MiniState::default(),
            suppress_minimize_until: None,
            mini_overlay: false,
            test_dir: std::env::var("FEDRA_TEST_DIR").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
        };

        app.queue = app.tracks.iter().map(|t| t.path.clone()).collect();
        if with_tray {
            app.init_tray(ctx.clone());
        }
        app.tray_present = app.tray.is_some();
        app.restore_last_track(ctx);
        app
    }

    // ------------------------------------------------------------------ tray
    fn init_tray(&mut self, ctx: Context) {
        use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

        // Crisp 32px tray icon from the square brand PNG; fall back to the
        // multi-size ICO when the PNG cannot be decoded.
        let from_png = image::load_from_memory(include_bytes!("../assets/icon.png"))
            .ok()
            .map(|im| {
                let img = image::imageops::resize(&im.to_rgba8(), 32, 32, image::imageops::FilterType::Lanczos3);
                Icon::from_rgba(img.into_raw(), 32, 32)
            })
            .and_then(|r| r.ok());
        let icon = from_png.or_else(|| {
            image::load_from_memory(include_bytes!("../assets/icon.ico"))
                .ok()
                .map(|im| {
                    let img = image::imageops::resize(&im.to_rgba8(), 32, 32, image::imageops::FilterType::CatmullRom);
                    Icon::from_rgba(img.into_raw(), 32, 32)
                })
                .and_then(|r| r.ok())
        });

        let menu = Menu::new();
        let show = MenuItem::with_id("show", "Mostrar Fedra Music", true, None::<muda::accelerator::Accelerator>);
        let sep1 = PredefinedMenuItem::separator();
        let toggle = MenuItem::with_id("toggle", "Tocar", true, None::<muda::accelerator::Accelerator>);
        let prev = MenuItem::with_id("prev", "Anterior", true, None::<muda::accelerator::Accelerator>);
        let next = MenuItem::with_id("next", "Próxima", true, None::<muda::accelerator::Accelerator>);
        let sep2 = PredefinedMenuItem::separator();
        let quit = MenuItem::with_id("quit", "Sair", true, None::<muda::accelerator::Accelerator>);
        if menu
            .append_items(&[&show, &sep1, &toggle, &prev, &next, &sep2, &quit])
            .is_err()
        {
            return;
        }

        // The tray callbacks run on the OS window thread, outside egui's event
        // loop. Sending the message alone is not enough: wake the loop with a
        // repaint request so the next frame drains the tray channel.
        let tx1 = self.tray_tx.clone();
        let tx2 = self.tray_tx.clone();
        let ctx1 = ctx.clone();
        let ctx2 = ctx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let id = event.id().0.as_str();
            let msg = match id {
                "show" => TrayMsg::Show,
                "toggle" => TrayMsg::Toggle,
                "prev" => TrayMsg::Prev,
                "next" => TrayMsg::Next,
                "quit" => TrayMsg::Quit,
                _ => return,
            };
            let _ = tx1.send(msg);
            // For really hidden/iconic windows (fallback path) surface them so
            // the event loop keeps painting; a parked window is already
            // visible off-screen and this is a no-op.
            reveal_main_window();
            ctx1.request_repaint();
        }));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            let msg = match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    rect,
                    ..
                } => {
                    let x0 = rect.position.x as f32;
                    let y0 = rect.position.y as f32;
                    let x1 = (rect.position.x + rect.size.width as f64) as f32;
                    let y1 = (rect.position.y + rect.size.height as f64) as f32;
                    TrayMsg::Mini { rect: Some([x0, y0, x1, y1]) }
                }
                TrayIconEvent::DoubleClick { button: tray_icon::MouseButton::Left, .. } => TrayMsg::MiniOpen,
                _ => return,
            };
            let _ = tx2.send(msg);
            ctx2.request_repaint();
        }));

        let mut builder = TrayIconBuilder::new()
            .with_tooltip("Fedra Music")
            .with_menu(Box::new(menu))
            // Right click opens the menu; left click toggles the mini player.
            .with_menu_on_left_click(false);
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }
        // Note: tray-icon returns Ok even when Shell_NotifyIcon(NIM_ADD) fails
        // (e.g. Explorer not ready yet); `tray_present` still reflects that an
        // icon object exists so close/minimize keep working with hidden window.
        match builder.build() {
            Ok(tray) => {
                self.tray = Some(tray);
                self.tray_toggle_item = Some(toggle);
            }
            Err(e) => {
                eprintln!("[fedra] tray unavailable: {e}");
                self.tray = None;
                self.tray_toggle_item = None;
            }
        }
    }

    fn restore_window(&mut self, ctx: &Context) {
        let was_parked = self.hidden;
        // O pop-up da bandeja dá lugar à janela principal.
        crate::ui::mini::close_mini(self, false);
        self.mini.pending = None;
        if has_real_window() {
            #[cfg(windows)]
            {
                if was_parked {
                    unpark_main_window();
                } else {
                    reveal_main_window();
                }
            }
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Minimized(false));
            self.suppress_minimize_until = Some(Instant::now() + Duration::from_millis(450));
        } else {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Visible(true));
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Minimized(false));
        }
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Focus);
        self.hidden = false;
        ctx.request_repaint();
    }

    fn hide_window(&mut self, ctx: &Context) {
        self.save();
        crate::ui::mini::close_mini(self, false);
        self.mini.pending = None;
        let mut parked = false;
        #[cfg(windows)]
        if has_real_window() {
            parked = park_main_window();
        }
        if !parked {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Visible(false));
        }
        self.hidden = true;
        ctx.request_repaint();
    }

    fn open_mini(&mut self, ctx: &Context, rect: Option<[f32; 4]>) {
        let ppp = primary_dpi_scale().unwrap_or_else(|| ctx.pixels_per_point()).max(0.5);
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let work = primary_work_area();
        let pos = crate::ui::mini::mini_position(rect, ppp, monitor, work);
        let now = Instant::now();
        self.mini.pos = Some(pos);
        self.mini.anchor = rect;
        self.mini.open = true;
        self.mini.blur_at = None;
        self.mini.was_focused = false;
        self.mini.focused = false;
        self.mini.revealed = false;
        self.mini.focus_sent = false;
        self.mini.transparent_fixed = false;
        self.mini.closed_blur = false;
        self.mini.closed_at = None;
        ctx.request_repaint();
    }

    /// Clique esquerdo na bandeja.
    fn on_tray_click(&mut self, ctx: &Context, rect: Option<[f32; 4]>) {
        let now = Instant::now();
        // O clique que segue um duplo clique não deve reabrir o pop-up.
        if let Some(t) = self.mini.last_double {
            if now.duration_since(t) < Duration::from_millis(450) {
                return;
            }
        }
        if self.mini.open {
            // alterna: clique na bandeja com o pop-up aberto fecha
            crate::ui::mini::close_mini(self, false);
            ctx.request_repaint();
            return;
        }
        // Se o pop-up acabou de fechar por perda de foco, este é o mesmo
        // clique no ícone: não reabre.
        if self.mini.closed_blur {
            if let Some(t) = self.mini.closed_at {
                if now.duration_since(t) < Duration::from_millis(500) {
                    self.mini.closed_blur = false;
                    self.mini.closed_at = None;
                    return;
                }
            }
        }
        if !self.hidden {
            // janela principal visível: o clique só a traz para frente
            self.restore_window(ctx);
            return;
        }
        // Espera curta para distinguir clique simples de duplo clique.
        self.mini.pending = Some((now, rect));
        ctx.request_repaint_after(Duration::from_millis(230));
    }

    fn handle_tray_msg(&mut self, ctx: &Context, msg: TrayMsg) {
        match msg {
            TrayMsg::Show => self.restore_window(ctx),
            TrayMsg::Mini { rect } => self.on_tray_click(ctx, rect),
            TrayMsg::MiniOpen => {
                self.mini.last_double = Some(Instant::now());
                self.mini.pending = None;
                self.restore_window(ctx);
            }
            TrayMsg::Toggle => self.toggle_play(ctx),
            TrayMsg::Prev => self.prev_track(ctx),
            TrayMsg::Next => self.next_track(ctx, false),
            TrayMsg::Quit => {
                self.quitting = true;
                self.save();
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }

    // ------------------------------------------------------------------ state
    pub fn schedule_save(&mut self) {
        if self.save_at.is_none() {
            self.save_at = Some(Instant::now() + Duration::from_millis(350));
        }
    }

    pub fn save(&mut self) {
        self.save_at = None;
        let s = &mut self.state;
        s["tracks"] = json!(self.tracks.iter().map(|t| t.path.clone()).collect::<Vec<_>>());
        s["favorites"] = json!(self.favorites);
        s["playlists"] = Value::Array(
            self.playlists
                .iter()
                .map(|p| json!({"id": p.id, "name": p.name, "tracks": p.tracks}))
                .collect(),
        );
        s["recent"] = json!(self.recent.iter().take(100).cloned().collect::<Vec<_>>());
        s["volume"] = json!(self.volume);
        s["muted"] = json!(self.muted);
        s["shuffle"] = json!(self.shuffle);
        s["repeat"] = json!(self.repeat);
        s["theme"] = json!(self.theme_name);
        s["accent_color"] = json!(self.accent_color);
        s["eq_preset"] = json!(self.eq_preset);
        s["eq_gains"] = json!(self.eq_gains.iter().map(|g| *g as f64).collect::<Vec<_>>());
        s["close_to_tray"] = json!(self.close_to_tray);
        s["tray_hint_shown"] = json!(self.tray_hint_shown);
        match self.reduce_motion {
            Some(v) => s["reduce_motion"] = json!(v),
            None => {
                if let Some(o) = s.as_object_mut() {
                    o.remove("reduce_motion");
                }
            }
        }
        s["sort_mode"] = json!(self.sort_mode);
        s["list_scale"] = json!(self.list_scale);
        s["sidebar_width"] = json!(self.sidebar_width.round() as i64);
        s["show_lyrics"] = json!(self.show_lyrics);
        let mut counts = serde_json::Map::new();
        for (k, v) in &self.play_counts {
            if *v > 0 {
                counts.insert(k.clone(), json!(*v));
            }
        }
        s["play_counts"] = Value::Object(counts);
        s["bg_photo"] = json!(self.bg_photo);
        s["bg_opacity"] = json!(self.bg_opacity);
        s["surface_opacity"] = json!(self.surface_opacity);
        s["volume_v2"] = json!(true);
        let last = self
            .index
            .get(&self.current_key)
            .map(|&i| json!(self.tracks[i].path))
            .unwrap_or(Value::Null);
        s["last_track"] = last;
        let w = self.last_size.0.max(1060.0).min(4000.0).round() as i64;
        let h = self.last_size.1.max(660.0).min(3000.0).round() as i64;
        s["size"] = json!([w, h]);
        self.store.save(s);
    }

    // ------------------------------------------------------------------ library
    fn rebuild_track_index(&mut self) {
        self.keys = self.tracks.iter().map(|t| library::norm_key(&t.path)).collect();
        self.index = self.keys.iter().enumerate().map(|(i, k)| (k.clone(), i)).collect();
    }

    pub fn track(&self, idx: usize) -> &Track {
        &self.tracks[idx]
    }

    fn sort_rows(&self, items: &mut [usize]) {
        let mode = self.sort_mode.as_str();
        if mode == "added" {
            return;
        }
        let desc = mode.ends_with("_desc");
        let tracks = &self.tracks;
        let keys = &self.keys;
        let counts = &self.play_counts;
        let cmp = |&a: &usize, &b: &usize| -> std::cmp::Ordering {
            let ta = &tracks[a];
            let tb = &tracks[b];
            use std::cmp::Ordering::Equal;
            let tl = |x: &str| x.to_lowercase();
            if mode.starts_with("title_") {
                tl(&ta.title).cmp(&tl(&tb.title)).then_with(|| tl(&ta.display_artist()).cmp(&tl(&tb.display_artist())))
            } else if mode.starts_with("artist_") {
                tl(&ta.display_artist())
                    .cmp(&tl(&tb.display_artist()))
                    .then_with(|| tl(&ta.album).cmp(&tl(&tb.album)))
                    .then_with(|| tl(&ta.title).cmp(&tl(&tb.title)))
            } else if mode.starts_with("album_") {
                let aa = if ta.album.is_empty() { "\u{ffff}".to_string() } else { tl(&ta.album) };
                let ab = if tb.album.is_empty() { "\u{ffff}".to_string() } else { tl(&tb.album) };
                aa.cmp(&ab).then_with(|| tl(&ta.title).cmp(&tl(&tb.title)))
            } else if mode.starts_with("duration_") {
                ta.duration
                    .partial_cmp(&tb.duration)
                    .unwrap_or(Equal)
                    .then_with(|| tl(&ta.title).cmp(&tl(&tb.title)))
            } else if mode.starts_with("plays_") {
                let ca = counts.get(&keys[a]).copied().unwrap_or(0);
                let cb = counts.get(&keys[b]).copied().unwrap_or(0);
                ca.cmp(&cb)
                    .then_with(|| tl(&ta.title).cmp(&tl(&tb.title)))
                    .then_with(|| tl(&ta.display_artist()).cmp(&tl(&tb.display_artist())))
            } else {
                Equal
            }
        };
        if desc {
            items.sort_by(|a, b| cmp(b, a));
        } else {
            items.sort_by(cmp);
        }
    }

    fn view_base(&self) -> Vec<usize> {
        match &self.view {
            View::Recent => self
                .recent
                .iter()
                .filter_map(|p| self.index.get(&library::norm_key(p)).copied())
                .collect(),
            View::Playlist(pid) if pid == FAVORITES_ID => self
                .favorites
                .iter()
                .filter_map(|p| self.index.get(&library::norm_key(p)).copied())
                .collect(),
            View::Playlist(pid) => self
                .playlists
                .iter()
                .find(|pl| &pl.id == pid)
                .map(|pl| pl.tracks.iter().filter_map(|p| self.index.get(&library::norm_key(p)).copied()).collect())
                .unwrap_or_default(),
            _ => (0..self.tracks.len()).collect(),
        }
    }

    /// Rows shown in the sidebar list (sorted + search filter).
    pub fn rows(&self) -> Vec<usize> {
        let mut base = self.view_base();
        if !matches!(self.view, View::Recent) {
            self.sort_rows(&mut base);
        }
        let q = self.search.trim().to_lowercase();
        if !q.is_empty() {
            base.retain(|&i| {
                let t = &self.tracks[i];
                t.title.to_lowercase().contains(&q)
                    || t.display_artist().to_lowercase().contains(&q)
                    || t.album.to_lowercase().contains(&q)
                    || library::file_name_of(&t.path).to_lowercase().contains(&q)
            });
        }
        base
    }

    pub fn list_title(&self) -> String {
        match &self.view {
            View::Recent => "Recentes".to_string(),
            View::Playlist(pid) if pid == FAVORITES_ID => "Favoritas".to_string(),
            View::Playlist(pid) => self
                .playlists
                .iter()
                .find(|p| &p.id == pid)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Playlist".to_string()),
            _ => "Músicas".to_string(),
        }
    }

    fn library_queue_paths(&self) -> Vec<String> {
        let mut all: Vec<usize> = (0..self.tracks.len()).collect();
        self.sort_rows(&mut all);
        all.into_iter().map(|i| self.tracks[i].path.clone()).collect()
    }

    fn queue_keys(&self) -> Vec<String> {
        let base: Vec<&String> = if self.queue.is_empty() {
            self.keys.iter().collect()
        } else {
            self.queue.iter().filter_map(|p| self.index.get(&library::norm_key(p)).map(|_| p)).collect()
        };
        base.into_iter().filter_map(|p| self.index.get(&library::norm_key(p)).map(|&i| self.keys[i].clone())).collect()
    }

    pub fn path_by_key(&self, key: &str) -> Option<String> {
        self.index.get(key).map(|&i| self.tracks[i].path.clone())
    }

    // ------------------------------------------------------------------ navigation
    pub fn navigate(&mut self, view: View) {
        if matches!(view, View::Settings) {
            self.open_settings();
            return;
        }
        if view != self.view {
            self.nav_hist.truncate(self.nav_idx + 1);
            self.nav_hist.push(view.clone());
            self.nav_idx = self.nav_hist.len() - 1;
        }
        self.view = view;
    }

    pub fn nav_back(&mut self) {
        if self.nav_idx > 0 {
            self.nav_idx -= 1;
            self.view = self.nav_hist[self.nav_idx].clone();
        }
    }

    pub fn nav_forward(&mut self) {
        if self.nav_idx + 1 < self.nav_hist.len() {
            self.nav_idx += 1;
            self.view = self.nav_hist[self.nav_idx].clone();
        }
    }

    // ------------------------------------------------------------------ playlists & favorites
    pub fn find_playlist(&self, pid: &str) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == pid)
    }

    pub fn create_playlist(&mut self, name: &str, initial: Option<String>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let mut tracks = Vec::new();
        if let Some(t) = initial {
            tracks.push(t);
        }
        self.playlists.push(Playlist { id: library::random_hex(10), name: name.to_string(), tracks });
        self.save();
    }

    pub fn rename_playlist(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) {
            pl.name = name.to_string();
            self.save();
        }
    }

    pub fn delete_playlist(&mut self, id: &str) {
        self.playlists.retain(|p| p.id != id);
        if self.view == View::Playlist(id.to_string()) {
            self.navigate(View::Playlists);
        }
        self.save();
    }

    pub fn add_to_playlist(&mut self, path: &str, pid: &str) {
        let nk = library::norm_key(path);
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == pid) {
            if !pl.tracks.iter().any(|p| library::norm_key(p) == nk) {
                pl.tracks.push(path.to_string());
                self.save();
            }
        }
    }

    pub fn toggle_favorite(&mut self, path: &str) {
        let nk = library::norm_key(path);
        if self.fav_keys.contains(&nk) {
            self.fav_keys.remove(&nk);
            self.favorites.retain(|p| library::norm_key(p) != nk);
        } else {
            if !self.index.contains_key(&nk) {
                return;
            }
            self.fav_keys.insert(nk);
            self.favorites.push(path.to_string());
        }
        self.save();
    }

    pub fn toggle_current_favorite(&mut self) {
        if let Some(p) = self.path_by_key(&self.current_key.clone()) {
            self.toggle_favorite(&p);
        }
    }

    // ------------------------------------------------------------------ playlist ops
    pub fn add_paths_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .set_title("Adicionar músicas")
            .add_filter("Áudio", &["mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "aiff", "aif"])
            .add_filter("Todos os arquivos", &["*"])
            .pick_files();
        if let Some(files) = files {
            let paths: Vec<String> = files.into_iter().map(|p| p.to_string_lossy().to_string()).collect();
            self.enqueue_paths(&paths);
        }
    }

    pub fn add_folder_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().set_title("Adicionar pasta de músicas").pick_folder() {
            let found = library::collect_audio_in_folder(&dir);
            if !found.is_empty() {
                self.enqueue_paths(&found);
            }
        }
    }

    pub fn enqueue_paths(&mut self, paths: &[String]) {
        let mut any = false;
        for f in paths {
            if !library::is_audio_path(f) {
                continue;
            }
            let nk = library::norm_key(f);
            if self.index.contains_key(&nk) || self.pending_paths.iter().any(|p| library::norm_key(p) == nk) {
                continue;
            }
            self.pending_paths.push(f.clone());
            any = true;
        }
        if any {
            self.start_scan_if_idle();
        }
    }

    fn start_scan_if_idle(&mut self) {
        if self.scanning || self.pending_paths.is_empty() {
            return;
        }
        let batch: Vec<String> = self.pending_paths.drain(..).collect();
        let (tx, rx) = mpsc::channel::<Vec<Track>>();
        self.scan_rx = Some(rx);
        self.scanning = true;
        let _ = std::thread::Builder::new().name("FedraScan".into()).spawn(move || {
            let tracks: Vec<Track> = batch.iter().map(|p| library::read_track(p)).collect();
            let _ = tx.send(tracks);
        });
    }

    fn poll_scan(&mut self) {
        if !self.scanning {
            return;
        }
        let Some(rx) = &self.scan_rx else {
            self.scanning = false;
            return;
        };
        match rx.try_recv() {
            Ok(new_tracks) => {
                self.scan_rx = None;
                self.scanning = false;
                let mut added = 0;
                for tr in new_tracks {
                    let nk = library::norm_key(&tr.path);
                    if !self.index.contains_key(&nk) {
                        self.tracks.push(tr);
                        self.keys.push(nk.clone());
                        let i = self.tracks.len() - 1;
                        self.index.insert(nk, i);
                        added += 1;
                    }
                }
                if added > 0 {
                    self.queue = self.library_queue_paths();
                    if self.shuffle {
                        self.refill_shuffle();
                    }
                    self.save();
                }
                if !self.pending_paths.is_empty() {
                    self.start_scan_if_idle();
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.scan_rx = None;
                self.scanning = false;
                if !self.pending_paths.is_empty() {
                    self.start_scan_if_idle();
                }
            }
        }
    }

    pub fn remove_track(&mut self, ctx: &Context, path: &str) {
        let nk = library::norm_key(path);
        if let View::Playlist(pid) = self.view.clone() {
            if pid == FAVORITES_ID {
                self.toggle_favorite(path);
                return;
            }
            if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == pid) {
                pl.tracks.retain(|p| library::norm_key(p) != nk);
                self.save();
            }
            return;
        }
        if nk == self.current_key {
            self.show_nothing_playing(ctx);
        }
        self.tracks.retain(|t| library::norm_key(&t.path) != nk);
        self.rebuild_track_index();
        self.queue.retain(|p| library::norm_key(p) != nk);
        self.favorites.retain(|p| library::norm_key(p) != nk);
        self.fav_keys.remove(&nk);
        self.recent.retain(|p| library::norm_key(p) != nk);
        for pl in &mut self.playlists {
            pl.tracks.retain(|p| library::norm_key(p) != nk);
        }
        self.history.retain(|k| k != &nk);
        self.shuffle_queue.retain(|k| k != &nk);
        self.play_counts.remove(&nk);
        self.save();
    }

    pub fn clear_library(&mut self, ctx: &Context) {
        self.show_nothing_playing(ctx);
        self.tracks.clear();
        self.keys.clear();
        self.index.clear();
        self.queue.clear();
        self.favorites.clear();
        self.fav_keys.clear();
        self.recent.clear();
        self.play_counts.clear();
        for pl in &mut self.playlists {
            pl.tracks.clear();
        }
        self.history.clear();
        self.shuffle_queue.clear();
        self.save();
    }

    // ------------------------------------------------------------------ playback
    fn refill_shuffle(&mut self) {
        use rand::seq::SliceRandom;
        let mut keys: Vec<String> = self.queue_keys().into_iter().filter(|k| k != &self.current_key).collect();
        keys.shuffle(&mut rand::thread_rng());
        self.shuffle_queue = keys;
    }

    fn restore_last_track(&mut self, ctx: &Context) {
        let last = self.state.get("last_track").and_then(|v| v.as_str()).map(|s| s.to_string());
        if let Some(last) = last {
            if self.index.contains_key(&library::norm_key(&last)) {
                self.play_track(ctx, &last, false, false);
            }
        }
    }

    pub fn show_nothing_playing(&mut self, ctx: &Context) {
        self.current_key.clear();
        self.lyrics = None;
        self.current_duration = 0.0;
        self.audio.stop();
        self.seeking = false;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Title(APP_NAME.to_string()));
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(APP_NAME));
        }
    }

    pub fn play_track(&mut self, ctx: &Context, path: &str, record: bool, autoplay: bool) {
        let nk = library::norm_key(path);
        let Some(&ti) = self.index.get(&nk) else { return };
        if record && !self.current_key.is_empty() && self.current_key != nk {
            if self.history.last().map(|k| k != &self.current_key).unwrap_or(true) {
                self.history.push(self.current_key.clone());
            }
            if self.history.len() > 400 {
                let keep = self.history.len() - 300;
                self.history.drain(0..keep);
            }
        }
        self.current_key = nk.clone();
        if self.shuffle {
            self.shuffle_queue.retain(|k| k != &nk);
        }
        let tr = self.tracks[ti].clone();
        if autoplay {
            *self.play_counts.entry(nk.clone()).or_insert(0) += 1;
            self.recent.retain(|p| library::norm_key(p) != nk);
            self.recent.insert(0, tr.path.clone());
            self.recent.truncate(100);
        }
        self.lyrics = library::lyrics_for(&tr.path);
        self.last_lyric_line = usize::MAX;
        self.current_duration = tr.duration;
        self.seeking = false;
        self.audio.load(&tr.path, autoplay);
        self.audio.set_muted(self.muted);
        self.audio.set_volume(self.volume);
        self.audio.set_eq(self.eq_gains);
        self.scroll_to_key = Some(nk.clone());
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Title(format!("{} · {} — {}", tr.title, tr.display_artist(), APP_NAME)));
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(format!("{} — {} · {}", tr.title, tr.display_artist(), APP_NAME)));
        }
        self.save();
    }

    pub fn toggle_play(&mut self, ctx: &Context) {
        if self.tracks.is_empty() {
            return;
        }
        match self.audio.state() {
            PlayState::Playing => self.audio.pause(),
            _ => {
                if self.current_key.is_empty() {
                    if let Some(first) = self.queue_keys().first().cloned() {
                        if let Some(p) = self.path_by_key(&first) {
                            self.play_track(ctx, &p, false, true);
                        }
                    }
                    return;
                }
                let d = self.audio.duration_ms();
                let pos = self.audio.position_ms();
                if d > 0 && pos + 200 >= d {
                    self.audio.seek_ms(0);
                }
                self.audio.play();
            }
        }
    }

    pub fn next_track(&mut self, ctx: &Context, _auto: bool) {
        let keys = self.queue_keys();
        if keys.is_empty() {
            return;
        }
        if self.current_key.is_empty() {
            if let Some(p) = self.path_by_key(&keys[0]) {
                self.play_track(ctx, &p, false, true);
            }
            return;
        }
        if self.shuffle {
            if self.shuffle_queue.is_empty() {
                self.refill_shuffle();
            }
            if self.shuffle_queue.is_empty() {
                if self.repeat == "all" {
                    self.restart_current();
                    self.audio.play();
                }
                return;
            }
            let nxt = self.shuffle_queue.remove(0);
            if let Some(p) = self.path_by_key(&nxt) {
                self.play_track(ctx, &p, true, true);
            }
            return;
        }
        let pos = keys.iter().position(|k| k == &self.current_key);
        let next_idx = match pos {
            Some(i) => i + 1,
            None => 0,
        };
        if next_idx < keys.len() {
            if let Some(p) = self.path_by_key(&keys[next_idx]) {
                self.play_track(ctx, &p, true, true);
            }
        } else if self.repeat == "all" {
            if let Some(p) = self.path_by_key(&keys[0]) {
                self.play_track(ctx, &p, true, true);
            }
        }
    }

    pub fn restart_current(&mut self) {
        self.audio.seek_ms(0);
        self.last_lyric_line = usize::MAX;
    }

    pub fn prev_track(&mut self, ctx: &Context) {
        let keys = self.queue_keys();
        if keys.is_empty() {
            return;
        }
        if self.current_key.is_empty() {
            if let Some(p) = self.path_by_key(&keys[0]) {
                self.play_track(ctx, &p, false, true);
            }
            return;
        }
        if self.audio.position_ms() > 3500 {
            let was_playing = self.audio.state() == PlayState::Playing;
            self.restart_current();
            if was_playing {
                self.audio.play();
            }
            return;
        }
        if self.shuffle {
            while let Some(prev) = self.history.pop() {
                if prev != self.current_key && self.index.contains_key(&prev) {
                    if let Some(p) = self.path_by_key(&prev) {
                        self.play_track(ctx, &p, false, true);
                    }
                    return;
                }
            }
            self.restart_current();
            self.audio.play();
            return;
        }
        let idx = keys.iter().position(|k| k == &self.current_key).unwrap_or(0);
        if idx > 0 {
            if let Some(p) = self.path_by_key(&keys[idx - 1]) {
                self.play_track(ctx, &p, false, true);
            }
        } else if self.repeat == "all" {
            if let Some(p) = self.path_by_key(&keys[keys.len() - 1]) {
                self.play_track(ctx, &p, false, true);
            }
        } else {
            self.restart_current();
            self.audio.play();
        }
    }

    fn on_track_finished(&mut self, ctx: &Context) {
        if self.repeat == "one" && !self.current_key.is_empty() {
            self.audio.seek_ms(0);
            self.audio.play();
            self.last_lyric_line = usize::MAX;
        } else {
            self.next_track(ctx, true);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.refill_shuffle();
        } else {
            self.shuffle_queue.clear();
        }
        self.save();
    }

    pub fn cycle_repeat(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        let order = ["off", "all", "one"];
        let i = order.iter().position(|x| *x == self.repeat).unwrap_or(0);
        self.repeat = order[(i + 1) % order.len()].to_string();
        self.save();
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.audio.set_muted(self.muted);
        self.save();
    }

    pub fn set_volume(&mut self, v: f32, persist: bool) {
        self.volume = v.clamp(0.0, 1.0);
        if self.volume > 0.005 && self.muted {
            self.muted = false;
            self.audio.set_muted(false);
        }
        self.audio.set_volume(self.volume);
        if persist {
            self.schedule_save();
        }
    }

    pub fn seek_to_ratio(&mut self, ratio: f32) {
        let d = self.audio.duration_ms();
        if d > 0 {
            let ms = (d as f32 * ratio.clamp(0.0, 1.0)) as u64;
            self.audio.seek_ms(ms);
            self.last_lyric_line = usize::MAX;
        }
    }

    // ------------------------------------------------------------------ settings
    pub fn set_sort_mode(&mut self, mode: &str) {
        if !library::SORT_MODES.contains(&mode) || mode == self.sort_mode {
            return;
        }
        self.sort_mode = mode.to_string();
        let rows = self.rows();
        if !rows.is_empty() {
            self.queue = rows.into_iter().map(|i| self.tracks[i].path.clone()).collect();
        } else {
            self.queue = self.tracks.iter().map(|t| t.path.clone()).collect();
        }
        self.save();
    }

    pub fn clamp_sidebar(&self, w: f32) -> f32 {
        let narrow = self.window_rect.width() <= 1160.0;
        let lo = 220.0;
        let hi = if narrow { 255.0 } else { 360.0 };
        w.clamp(lo, hi)
    }

    pub fn open_settings(&mut self) {
        self.settings_open = true;
        self.eq_popup = false;
        self.shortcuts_open = false;
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
    }

    pub fn set_list_scale(&mut self, scale: f32) {
        self.list_scale = ((scale * 100.0).round() / 100.0).clamp(0.85, 1.60);
        self.schedule_save();
    }

    pub fn set_sidebar_width(&mut self, width: f32) {
        self.sidebar_width = self.clamp_sidebar(width);
        self.schedule_save();
    }

    pub fn set_lyrics_visible(&mut self, visible: bool) {
        self.show_lyrics = visible;
        if !visible {
            self.lyrics_expanded = false;
        }
        self.sidebar_width = self.clamp_sidebar(self.sidebar_width);
        self.save();
    }

    /// Effective motion preference: explicit override, otherwise the Windows
    /// "Show animations" setting (animations off = reduce motion).
    pub fn reduce_motion_active(&self) -> bool {
        match self.reduce_motion {
            Some(v) => v,
            None => self.windows_animations.map(|on| !on).unwrap_or(false),
        }
    }

    /// Set the "Reduzir animações" option (`None` follows Windows).
    pub fn set_reduce_motion(&mut self, value: Option<bool>) {
        self.reduce_motion = value;
        self.schedule_save();
    }

    pub fn toggle_zen_mode(&mut self) {
        self.zen_mode = !self.zen_mode;
        if self.zen_mode && !self.show_lyrics {
            self.show_lyrics = true;
        }
        self.sidebar_width = self.clamp_sidebar(self.sidebar_width);
    }

    pub fn set_bg_opacity(&mut self, v: f32) {
        self.bg_opacity = v.clamp(0.0, 1.0);
        self.backdrop.photo_opacity = self.bg_opacity;
        self.schedule_save();
    }

    pub fn set_surface_opacity(&mut self, v: f32) {
        self.surface_opacity = v.clamp(0.0, 1.0);
        self.backdrop.surface_opacity = self.surface_opacity;
        self.schedule_save();
    }

    pub fn choose_background_photo(&mut self, ctx: &Context) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Escolher foto de fundo")
            .add_filter("Imagens", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file()
        else {
            return;
        };
        let src = path.to_string_lossy().to_string();
        let name = match self.store.import_background(&src) {
            Ok(n) => n,
            Err(_) => return,
        };
        let full = self.store.background_path(&name);
        if full.is_empty() || !self.backdrop.set_photo(ctx, &full) {
            self.store.remove_background(&name);
            return;
        }
        let old = self.bg_photo.clone();
        self.bg_photo = name;
        if !old.is_empty() && old != self.bg_photo {
            self.store.remove_background(&old);
        }
        self.save();
    }

    pub fn remove_background_photo(&mut self) {
        let old = self.bg_photo.clone();
        self.bg_photo.clear();
        self.backdrop.clear();
        if !old.is_empty() {
            self.store.remove_background(&old);
        }
        self.save();
    }

    pub fn set_theme_name(&mut self, name: &str) {
        if name != "dark" && name != "light" && name != "auto" {
            return;
        }
        self.theme_name = name.to_string();
        self.apply_theme();
    }

    pub fn set_accent_color(&mut self, hex: &str) {
        self.accent_color = theme::normalize_accent(hex);
        self.apply_theme();
    }

    fn apply_theme(&mut self) {
        self.apply_theme_runtime();
        self.save();
    }

    fn apply_theme_runtime(&mut self) {
        self.theme_dark = match self.theme_name.as_str() {
            "light" => false,
            "auto" => self.system_dark.unwrap_or(true),
            _ => true,
        };
        self.theme = theme::derive(self.theme_dark, &self.accent_color);
    }

    pub fn on_eq_changed(&mut self, preset: &str, gains: [f32; 5]) {
        self.eq_preset = preset.to_string();
        self.eq_gains = audio::clamp_gains(&gains);
        self.audio.set_eq(self.eq_gains);
        self.schedule_save();
    }

    pub fn set_close_to_tray(&mut self, flag: bool) {
        self.close_to_tray = flag;
        self.save();
    }

    // ------------------------------------------------------------------ shortcuts
    fn handle_shortcuts(&mut self, ctx: &Context) {
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(ctrl_shift, Key::O)) && self.modal.is_none() {
            self.add_folder_dialog();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O)) && self.modal.is_none() {
            self.add_paths_dialog();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("search_edit")));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.mini.open {
                // O pop-up da bandeja está por cima de tudo: Esc fecha ele.
                crate::ui::mini::close_mini(self, false);
                return;
            }
            if self.shortcuts_open {
                self.shortcuts_open = false;
            } else if self.menu.is_some() {
                self.menu = None;
            } else if self.accent_picker {
                self.accent_picker = false;
            } else if self.modal.is_some() {
                self.modal = None;
            } else if self.eq_popup {
                self.eq_popup = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else {
                ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("search_edit")));
            }
            return;
        }
        let overlay_blocks = self.modal.is_some()
            || self.settings_open
            || self.eq_popup
            || self.accent_picker
            || self.menu.is_some();
        let text_focus = ctx.memory(|m| m.focused().is_some());
        // "?" (Shift+/) or F1 toggles the shortcuts overlay. It is allowed to
        // close the overlay itself, but not while typing in a field or when
        // another dialog is on top.
        if !self.hidden && !overlay_blocks && (self.shortcuts_open || !text_focus) {
            let help_key = ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::F1)
                    || i.consume_key(Modifiers::NONE, Key::Questionmark)
                    || i.consume_key(Modifiers::SHIFT, Key::Questionmark)
                    || i.consume_key(Modifiers::SHIFT, Key::Slash)
            });
            if help_key {
                self.shortcuts_open = !self.shortcuts_open;
            }
        }
        let typing = overlay_blocks || self.shortcuts_open || text_focus;
        if typing || self.hidden {
            return;
        }
        let key = |ctx: &Context, k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(ctx, Key::Space) {
            self.toggle_play(ctx);
        } else if key(ctx, Key::ArrowLeft) {
            let d = self.audio.duration_ms();
            if d > 0 && !self.current_key.is_empty() {
                let p = self.audio.position_ms().saturating_sub(5000);
                self.audio.seek_ms(p);
                self.last_lyric_line = usize::MAX;
            }
        } else if key(ctx, Key::ArrowRight) {
            let d = self.audio.duration_ms();
            if d > 0 && !self.current_key.is_empty() {
                let p = (self.audio.position_ms() + 5000).min(d);
                self.audio.seek_ms(p);
                self.last_lyric_line = usize::MAX;
            }
        } else if key(ctx, Key::ArrowUp) {
            let v = (self.volume + 0.05).min(1.0);
            self.set_volume(v, true);
        } else if key(ctx, Key::ArrowDown) {
            let v = (self.volume - 0.05).max(0.0);
            self.set_volume(v, true);
        } else if key(ctx, Key::S) {
            self.toggle_shuffle();
        } else if key(ctx, Key::M) {
            self.toggle_mute();
        } else if key(ctx, Key::E) {
            self.eq_popup = !self.eq_popup;
        } else if key(ctx, Key::L) {
            let v = !self.show_lyrics;
            self.set_lyrics_visible(v);
        }
    }
}

impl App {
    /// File-driven screenshot hook used by the local test scripts (FEDRA_TEST_DIR).
    fn test_hooks(&mut self, ctx: &Context) {
        let mut shots: Vec<(String, std::sync::Arc<egui::ColorImage>)> = Vec::new();
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Screenshot { user_data, image, .. } = ev {
                    if let Some(name) = user_data.data.as_ref().and_then(|d| d.downcast_ref::<String>()) {
                        shots.push((name.clone(), image.clone()));
                    }
                }
            }
        });
        let Some(dir) = self.test_dir.clone() else { return };
        // Scripted high-level actions used to stage visual states on a private desktop.
        let act = dir.join("act.cmd");
        if let Ok(text) = std::fs::read_to_string(&act) {
            let _ = std::fs::remove_file(&act);
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let (cmd, arg) = match line.split_once(' ') {
                    Some((c, a)) => (c, a.trim()),
                    None => (line, ""),
                };
                match cmd {
                    "view" => {
                        let v = match arg {
                            "library" => Some(View::Library),
                            "playlists" => Some(View::Playlists),
                            "recent" => Some(View::Recent),
                            "settings" => {
                                self.open_settings();
                                None
                            }
                            a if a.starts_with("playlist:") => Some(View::Playlist(a["playlist:".len()..].to_string())),
                            _ => None,
                        };
                        if let Some(v) = v {
                            self.navigate(v);
                        }
                    }
                    "settings" => {
                        if arg == "on" {
                            self.open_settings();
                        } else {
                            self.settings_open = false;
                        }
                    }
                    "settings_scroll" => {
                        let v = arg.parse::<f32>().unwrap_or(0.0);
                        ctx.memory_mut(|m| m.data.insert_temp(egui::Id::new("settings_scroll"), v));
                    }
                    "play" => {
                        if let Ok(i) = arg.parse::<usize>() {
                            if let Some(t) = self.tracks.get(i) {
                                let p = t.path.clone();
                                self.play_track(ctx, &p, false, true);
                            }
                        }
                    }
                    "toggle" => self.toggle_play(ctx),
                    "next" => self.next_track(ctx, false),
                    "prev" => self.prev_track(ctx),
                    "eq" => {
                        self.eq_popup = arg == "on";
                        if self.eq_popup {
                            self.settings_open = false;
                        }
                    }
                    "zen" => {
                        let want = arg == "on";
                        if self.zen_mode != want {
                            self.toggle_zen_mode();
                        }
                    }
                    "search" => self.search = arg.to_string(),
                    "menu" => {
                        self.menu = if arg == "sort" {
                            Some(Menu::Sort)
                        } else if arg == "scale" {
                            Some(Menu::Scale)
                        } else if let Some(i) = arg.strip_prefix("context:").and_then(|s| s.parse::<usize>().ok()) {
                            self.tracks.get(i).map(|t| Menu::Context { path: t.path.clone(), pos: Pos2::new(360.0, 300.0), add_open: false })
                        } else {
                            None
                        };
                    }
                    "accent_picker" => self.accent_picker = arg == "on",
                    "modal" => {
                        self.modal = if arg == "new" {
                            Some(Modal::NewPlaylist { initial: None, name: String::new() })
                        } else if arg == "clear" {
                            Some(Modal::ClearLibrary)
                        } else if let Some(id) = arg.strip_prefix("rename:") {
                            self.find_playlist(id).map(|p| Modal::RenamePlaylist { id: p.id.clone(), name: p.name.clone() })
                        } else {
                            None
                        };
                    }
                    "theme" => self.set_theme_name(arg),
                    "accent" => self.set_accent_color(arg),
                    "bgopacity" => {
                        if let Ok(v) = arg.parse::<f32>() {
                            self.set_bg_opacity(v);
                        }
                    }
                    "surfaceopacity" => {
                        if let Ok(v) = arg.parse::<f32>() {
                            self.set_surface_opacity(v);
                        }
                    }
                    "bgphoto" => {
                        if arg == "clear" {
                            self.remove_background_photo();
                        } else {
                            let full = self.store.background_path(arg);
                            if !full.is_empty() && self.backdrop.set_photo(ctx, &full) {
                                self.bg_photo = arg.to_string();
                                self.save();
                            }
                        }
                    }
                    "sort" => self.set_sort_mode(arg),
                    "scale" => {
                        if let Ok(v) = arg.parse::<f32>() {
                            self.set_list_scale(v);
                        }
                    }
                    "lyrics" => self.set_lyrics_visible(arg == "on"),
                    "lyrics_expanded" => self.lyrics_expanded = arg == "on",
                    "shortcuts" => self.shortcuts_open = arg == "on",
                    "reduce_motion" => {
                        self.set_reduce_motion(match arg {
                            "on" => Some(true),
                            "off" => Some(false),
                            _ => None,
                        });
                    }
                    "favorite" => {
                        if let Ok(i) = arg.parse::<usize>() {
                            if let Some(t) = self.tracks.get(i) {
                                let p = t.path.clone();
                                self.toggle_favorite(&p);
                            }
                        }
                    }
                    "save" => self.save(),
                    "mini" => match arg {
                        "open" => self.open_mini(ctx, None),
                        "close" => crate::ui::mini::close_mini(self, false),
                        "double" => {
                            self.mini.last_double = Some(Instant::now());
                            self.mini.pending = None;
                            self.restore_window(ctx);
                        }
                        _ => {}
                    },
                    "specdump" => {
                        let p = self.index.get(&self.current_key).and_then(|&i| self.covers.palette(&self.tracks[i].path));
                        let wave_max = self.analyzer.wave.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                        let bands_max = self.analyzer.bands.iter().fold(0.0f32, |m, v| m.max(*v));
                        let pal = p.map(|p| format!("#{:02X}{:02X}{:02X}", p.primary.r, p.primary.g, p.primary.b));
                        let j = serde_json::json!({
                            "level": self.analyzer.level,
                            "bass": self.analyzer.bass,
                            "mid": self.analyzer.mid,
                            "treble": self.analyzer.treble,
                            "wave_max": wave_max,
                            "bands_max": bands_max,
                            "palette": pal,
                            "accent": self.accent_color,
                            "playing": self.audio.state() == PlayState::Playing,
                            "frame": self.frame_count,
                            "current": self.current_key,
                            "hidden": self.hidden,
                            "theme": self.theme_name,
                            "mini_open": self.mini.open,
                            "mini_focused": self.mini.focused,
                            "mini_pending": self.mini.pending.is_some(),
                        });
                        let _ = std::fs::write(dir.join("spec.json"), j.to_string());
                    }
                    _ => {}
                }
            }
            ctx.request_repaint();
        }
        for (name, img) in shots {
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(w * h * 4);
            for px in &img.pixels {
                let [r, g, b, a] = px.to_array();
                buf.extend_from_slice(&[r, g, b, a]);
            }
            let p = dir.join(format!("{name}.png"));
            let _ = image::save_buffer(&p, &buf, w as u32, h as u32, image::ExtendedColorType::Rgba8);
            let _ = std::fs::write(dir.join(format!("{name}.done")), format!("{w}x{h}"));
        }
        if std::fs::metadata(dir.join("events.on")).is_ok() {
            let log = ctx.input(|i| {
                let p = &i.pointer;
                if i.events.is_empty() && !p.any_down() && !p.any_released() {
                    return String::new();
                }
                let evs: Vec<String> = i
                    .events
                    .iter()
                    .map(|e| format!("{:?}", e).chars().take(90).collect::<String>())
                    .collect();
                format!(
                    "events={:?} hover={:?} latest={:?} press={:?} down={} released={}\n",
                    evs,
                    p.hover_pos(),
                    p.latest_pos(),
                    p.press_origin(),
                    p.any_down(),
                    p.any_released()
                )
            });
            if !log.is_empty() {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("events.log")) {
                    let _ = f.write_all(log.as_bytes());
                }
            }
        }
        let cmd = dir.join("shot.cmd");
        if let Ok(name) = std::fs::read_to_string(&cmd) {
            let _ = std::fs::remove_file(&cmd);
            let name = name.trim().to_string();
            if !name.is_empty() {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Screenshot(egui::UserData::new(name)));
                ctx.request_repaint();
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.test_hooks(ctx);
        self.tick(ctx);
    }

    /// A janela principal é sempre opaca; o alpha do contexto gráfico fica
    /// disponível para o viewport do pop-up (cantos arredondados e sombra).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.theme.window_bg.c().to_normalized_gamma_f32()
    }
}

impl App {
    /// One frame of application logic + UI. Runs inside eframe or a bare egui Context.
    pub fn tick(&mut self, ctx: &Context) {
        self.frame_count += 1;
        let now_i = Instant::now();
        let dt = self.tick_at.map(|t| (now_i - t).as_secs_f32()).unwrap_or(0.033).clamp(0.001, 0.5);
        self.tick_at = Some(now_i);
        // follow the OS theme in real time when the theme is "auto"
        let ctx_dark = system_theme_from_ctx(ctx);
        let sys_dark = match ctx_dark {
            Some(d) => Some(d),
            None => {
                let due = self.theme_poll_at.map(|t| Instant::now() >= t).unwrap_or(true);
                if due {
                    self.theme_poll_at = Some(Instant::now() + Duration::from_millis(1500));
                    query_system_dark().or(self.system_dark)
                } else {
                    self.system_dark
                }
            }
        };
        if sys_dark != self.system_dark {
            self.system_dark = sys_dark;
            if self.theme_name == "auto" {
                self.apply_theme_runtime();
                ctx.request_repaint();
            }
        }
        // window geometry
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if let Some(ir) = ctx.input(|i| i.viewport().inner_rect) {
            if !maximized && ir.width() > 100.0 && ir.height() > 100.0 {
                self.last_size = (ir.width(), ir.height());
            }
            self.window_rect = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(ir.width(), ir.height()));
        }
        self.window_rect = egui::Rect::from_min_size(Pos2::ZERO, ctx.screen_rect().size());
        // the expanded floating lyrics panel only exists on narrow layouts
        if self.lyrics_expanded && (!self.show_lyrics || self.window_rect.width() > 1160.0) {
            self.lyrics_expanded = false;
        }

        // async work
        if self.covers.poll(ctx) {
            ctx.request_repaint();
        }
        self.poll_scan();
        for evt in self.audio.drain_events() {
            match evt {
                Evt::Error(msg) => self.toast = Some((msg, Instant::now())),
                Evt::Info(msg) => self.toast = Some((msg, Instant::now())),
            }
        }
        if self.audio.take_finished() {
            self.on_track_finished(ctx);
        }
        // cached Windows "show animations" preference (re-read every 2 s while
        // the option follows the OS)
        let anim_due = self.anim_poll_at.map(|t| Instant::now() >= t).unwrap_or(true);
        if anim_due {
            self.anim_poll_at = Some(Instant::now() + Duration::from_millis(2000));
            if let Some(on) = query_windows_animations() {
                self.windows_animations = Some(on);
            }
        }
        // tray events
        while let Ok(msg) = self.tray_rx.try_recv() {
            self.handle_tray_msg(ctx, msg);
        }
        // clique esquerdo simples na bandeja: abre o mini player depois da
        // carência que o distingue de um duplo clique
        if let Some((at, rect)) = self.mini.pending {
            if at.elapsed() >= Duration::from_millis(220) {
                self.mini.pending = None;
                if !self.mini.open && self.hidden {
                    self.open_mini(ctx, rect);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        let st = self.audio.state();
        self.analyzer.update(&self.audio, st == PlayState::Playing, dt);
        if self.tray_prev_state != Some(st) {
            self.tray_prev_state = Some(st);
            if let Some(item) = &self.tray_toggle_item {
                let _ = item.set_text(if st == PlayState::Playing { "Pausar" } else { "Tocar" });
            }
            if let Some(tray) = &self.tray {
                let tip = match self.index.get(&self.current_key) {
                    Some(&i) if st == PlayState::Playing => format!("{} — {} · Tocando", self.tracks[i].title, self.tracks[i].display_artist()),
                    Some(&i) if st == PlayState::Paused => format!("{} — {} · Pausado", self.tracks[i].title, self.tracks[i].display_artist()),
                    _ => APP_NAME.to_string(),
                };
                let _ = tray.set_tooltip(Some(tip));
            }
        }

        // dropped files
        let hovered: Vec<PathBuf> = ctx.input(|i| i.raw.hovered_files.iter().filter_map(|f| f.path.clone()).collect());
        self.drag_hover = !hovered.is_empty();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            let paths: Vec<String> = dropped.iter().map(|p| p.to_string_lossy().to_string()).collect();
            let expanded = library::expand_dropped_paths(&paths);
            if !expanded.is_empty() {
                self.enqueue_paths(&expanded);
            }
        }

        self.handle_shortcuts(ctx);

        // close request
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.quitting && self.close_to_tray && (self.tray_present || self.tray.is_some()) {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::CancelClose);
                self.hide_window(ctx);
            } else {
                self.quitting = true;
                self.save();
            }
        }
        // minimize to tray: intercept the minimize transition once, hide the
        // window (removing it from the taskbar) and latch `was_minimized` so the
        // restore command does not immediately hide it again.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !self.hidden {
            let suppress = self.suppress_minimize_until.map(|t| Instant::now() < t).unwrap_or(false);
            if minimized
                && !self.was_minimized
                && !suppress
                && !self.quitting
                && self.close_to_tray
                && (self.tray_present || self.tray.is_some())
            {
                // Hiding an iconic window makes Windows overwrite its normal
                // placement with the off-screen iconic rect; remember the
                // restored rect first so the tray click can bring it back.
                remember_main_placement();
                self.hide_window(ctx);
                self.was_minimized = true;
            } else if !minimized {
                self.was_minimized = false;
            }
        }

        // Com a janela estacionada (bandeja) o root não precisa desenhar a UI
        // principal; o pop-up do mini player continua sendo renderizado.
        let real = has_real_window();
        if !(self.hidden && real) {
            self.draw_ui(ctx);
        }
        crate::ui::mini::draw_mini_window(self, ctx);

        // scheduled save
        if let Some(at) = self.save_at {
            if Instant::now() >= at {
                self.save();
            }
        }
        // toast expiry
        if let Some((_, t)) = &self.toast {
            if t.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            }
        }
        // repaint cadence: smooth during playback or with the mini player open,
        // relaxed otherwise
        if st == PlayState::Playing || self.mini.open {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(180));
        }
    }
}

/// Launch the desktop application.
pub fn run() -> eframe::Result<()> {
    // restore the last window size saved in state.json (default 1360x820)
    let (mut win_w, mut win_h) = (1360.0f32, 820.0f32);
    let state = Store::new().load();
    if let Some(arr) = state.get("size").and_then(|v| v.as_array()) {
        let sw = arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let sh = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        if sw >= 900.0 && sh >= 600.0 {
            win_w = sw.clamp(900.0, 4000.0);
            win_h = sh.clamp(600.0, 3000.0);
        }
    }
    // window icon (taskbar / alt-tab); the exe file icon is embedded by build.rs
    let app_icon = {
        let bytes: &[u8] = include_bytes!("../assets/icon.png");
        image::load_from_memory(bytes).ok().map(|im| {
            let img = im.to_rgba8();
            std::sync::Arc::new(egui::IconData { rgba: img.as_raw().clone(), width: img.width(), height: img.height() })
        })
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_decorations(false)
        .with_resizable(true)
        .with_transparent(true)
        .with_inner_size([win_w, win_h])
        .with_min_inner_size([900.0, 600.0]);
    if let Some(ic) = app_icon {
        viewport = viewport.with_icon(ic);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(APP_NAME, options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
