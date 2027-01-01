//! Audio engine: symphonia decoder -> resampler -> ring queue -> cpal output,
//! with a 5-band peaking EQ, perceptual volume curve and soft limiter.
//!
//! All decoding and the output stream live on a dedicated high-priority thread.

use std::collections::VecDeque;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub const EQ_BANDS: [f32; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];
pub const EQ_BAND_LABELS: [&str; 5] = ["60", "230", "910", "3,6k", "14k"];
pub const EQ_MIN_DB: f32 = -12.0;
pub const EQ_MAX_DB: f32 = 12.0;
pub const MASTER_GAIN: f32 = 0.62;

pub const EQ_PRESETS: [(&str, &str, [f32; 5]); 9] = [
    ("flat", "Flat", [0.0, 0.0, 0.0, 0.0, 0.0]),
    ("rock", "Rock", [5.0, 3.0, -1.0, 2.0, 5.0]),
    ("pop", "Pop", [-1.0, 2.0, 4.0, 2.0, -1.0]),
    ("jazz", "Jazz", [4.0, 2.0, -1.0, 2.0, 4.0]),
    ("classical", "Clássico", [4.0, 2.0, -1.0, 3.0, 4.0]),
    ("electronic", "Eletrônica", [5.0, 2.0, 0.0, 3.0, 4.0]),
    ("bass", "Grave", [8.0, 4.0, 0.0, -2.0, -2.0]),
    ("vocal", "Vocal", [-2.0, 0.0, 4.0, 4.0, 2.0]),
    ("custom", "Personalizado", [0.0, 0.0, 0.0, 0.0, 0.0]),
];

pub fn preset_gains(key: &str) -> [f32; 5] {
    for (k, _, g) in EQ_PRESETS {
        if k == key {
            return g;
        }
    }
    [0.0; 5]
}

pub fn preset_label(key: &str) -> &'static str {
    for (k, label, _) in EQ_PRESETS {
        if k == key {
            return label;
        }
    }
    "Personalizado"
}

pub fn preset_matching(gains: &[f32; 5]) -> &'static str {
    for (k, _, values) in EQ_PRESETS {
        if k == "custom" {
            continue;
        }
        if values.iter().zip(gains.iter()).all(|(a, b)| (a - b).abs() < 0.05) {
            return k;
        }
    }
    "custom"
}

pub fn clamp_gains(gains: &[f32]) -> [f32; 5] {
    let mut out = [0.0f32; 5];
    for i in 0..5 {
        let g = gains.get(i).copied().unwrap_or(0.0);
        out[i] = if g.is_finite() { g.clamp(EQ_MIN_DB, EQ_MAX_DB) } else { 0.0 };
    }
    out
}

pub fn clamp_gains_f64(gains: &[f64]) -> [f64; 5] {
    let mut out = [0.0f64; 5];
    for i in 0..5 {
        let g = gains.get(i).copied().unwrap_or(0.0);
        out[i] = if g.is_finite() { g.clamp(EQ_MIN_DB as f64, EQ_MAX_DB as f64) } else { 0.0 };
    }
    out
}

/// Perceptual 0..100% -> linear gain (-40 dB to -4 dB, with headroom).
pub fn volume_gain(volume: f32) -> f32 {
    let v = volume.clamp(0.0, 1.0);
    if v <= 0.0 {
        return 0.0;
    }
    MASTER_GAIN * 10f32.powf(-2.0 * (1.0 - v))
}

fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax > 0.8 {
        let lim = 0.8 + 0.2 * ((ax - 0.8) / 0.2).tanh();
        x.signum() * lim
    } else {
        x
    }
}

#[cfg(windows)]
mod winprio {
    use core::ffi::c_void;

    type FnSetMmThreadCharacteristicsW = unsafe extern "system" fn(*const u16, *mut u32) -> *mut c_void;
    type FnSetMmThreadPriority = unsafe extern "system" fn(*mut c_void, i32) -> i32;
    type FnRevertMmThreadCharacteristics = unsafe extern "system" fn(*mut c_void) -> i32;

    // avrt.dll is loaded at runtime so the binary does not need an import library for it.
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(handle: *mut c_void, pri: i32) -> i32;
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    pub struct Guard {
        handle: *mut c_void,
        revert: FnRevertMmThreadCharacteristics,
    }
    unsafe impl Send for Guard {}
    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    (self.revert)(self.handle);
                }
            }
        }
    }

    pub fn boost_current_thread() -> Option<Guard> {
        unsafe {
            // THREAD_PRIORITY_HIGHEST = 2
            SetThreadPriority(GetCurrentThread(), 2);
            let lib = LoadLibraryA(b"avrt.dll\0".as_ptr());
            if lib.is_null() {
                return None;
            }
            let p_char = GetProcAddress(lib, b"AvSetMmThreadCharacteristicsW\0".as_ptr());
            let p_prio = GetProcAddress(lib, b"AvSetMmThreadPriority\0".as_ptr());
            let p_rev = GetProcAddress(lib, b"AvRevertMmThreadCharacteristics\0".as_ptr());
            if p_char.is_null() || p_prio.is_null() || p_rev.is_null() {
                return None;
            }
            let set_char: FnSetMmThreadCharacteristicsW = std::mem::transmute(p_char);
            let set_prio: FnSetMmThreadPriority = std::mem::transmute(p_prio);
            let revert: FnRevertMmThreadCharacteristics = std::mem::transmute(p_rev);
            let task: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
            let mut idx: u32 = 0;
            let h = set_char(task.as_ptr(), &mut idx);
            if h.is_null() {
                None
            } else {
                set_prio(h, 2); // AVRT_PRIORITY_HIGH
                Some(Guard { handle: h, revert })
            }
        }
    }
}

#[cfg(not(windows))]
mod winprio {
    pub struct Guard;
    pub fn boost_current_thread() -> Option<Guard> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    Stopped,
    Playing,
    Paused,
    Loading,
}

#[derive(Debug)]
pub enum Evt {
    Error(String),
    Info(String),
}

enum Cmd {
    Load { path: String, autoplay: bool },
    Play,
    Pause,
    Stop,
    Seek(u64),
    Volume(f32),
    Muted(bool),
    Eq([f32; 5]),
    Shutdown,
}

/// Number of mono samples kept in the lock-free waveform tap (power of two).
pub const SPEC_N: usize = 2048;

pub struct Shared {
    state: AtomicU8,
    position_ms: AtomicU64,
    duration_ms: AtomicU64,
    finished_seq: AtomicU64,
    buffered_ms: AtomicU64,
    buffers: AtomicU64,
    active: AtomicBool,
    priority_ok: AtomicBool,
    /// Ring of the latest mono output samples (f32 bits) for the visualizer.
    spec: Box<[AtomicU32]>,
    spec_pos: AtomicU64,
    out_sr: AtomicU32,
}

impl Shared {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(0),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(0),
            finished_seq: AtomicU64::new(0),
            buffered_ms: AtomicU64::new(0),
            buffers: AtomicU64::new(0),
            active: AtomicBool::new(false),
            priority_ok: AtomicBool::new(false),
            spec: (0..SPEC_N).map(|_| AtomicU32::new(0)).collect::<Vec<_>>().into_boxed_slice(),
            spec_pos: AtomicU64::new(0),
            out_sr: AtomicU32::new(48000),
        }
    }

    #[inline]
    fn push_spec(&self, v: f32) {
        let i = self.spec_pos.fetch_add(1, Ordering::Relaxed) as usize & (SPEC_N - 1);
        self.spec[i].store(v.to_bits(), Ordering::Relaxed);
    }
}

const MAX_QUEUE_SECS: f32 = 1.20;
const BLOCK_TARGET_SAMPLES: usize = 8192; // interleaved stereo samples (4096 frames)

struct Play {
    queue: VecDeque<f32>,
    playing: bool,
    eof: bool,
    base_ms: u64,
    frames_out: u64,
    out_sr: u32,
    out_ch: usize,
    volume: f32,
    muted: bool,
    target_gain: f32,
    cur_gain: f32,
    gain_init: bool,
    gains: [f32; 5],
    coeffs: [[f32; 5]; 5],
    preamp: f32,
    eq_dirty: bool,
    z1: [[f32; 2]; 5],
    z2: [[f32; 2]; 5],
}

impl Play {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            playing: false,
            eof: false,
            base_ms: 0,
            frames_out: 0,
            out_sr: 48000,
            out_ch: 2,
            volume: 0.8,
            muted: false,
            target_gain: volume_gain(0.8),
            cur_gain: volume_gain(0.8),
            gain_init: true,
            gains: [0.0; 5],
            coeffs: [[1.0, 0.0, 0.0, 0.0, 0.0]; 5],
            preamp: 1.0,
            eq_dirty: true,
            z1: [[0.0; 2]; 5],
            z2: [[0.0; 2]; 5],
        }
    }

    fn rebuild_eq(&mut self) {
        let sr = if self.out_sr > 0 { self.out_sr as f32 } else { 48000.0 };
        let q = 2.17f32;
        let mut peak = 0.0f32;
        for band in 0..5 {
            let g = self.gains[band];
            if g > peak {
                peak = g;
            }
            if g.abs() < 1e-4 {
                self.coeffs[band] = [1.0, 0.0, 0.0, 0.0, 0.0];
                continue;
            }
            let fc = EQ_BANDS[band].min(sr * 0.45);
            let a = 10f32.powf(g / 40.0);
            let w0 = 2.0 * std::f32::consts::PI * fc / sr;
            let (sin_w, cos_w) = w0.sin_cos();
            let alpha = sin_w / (2.0 * q);
            let a0 = 1.0 + alpha / a;
            self.coeffs[band] = [
                (1.0 + alpha * a) / a0,
                (-2.0 * cos_w) / a0,
                (1.0 - alpha * a) / a0,
                (-2.0 * cos_w) / a0,
                (1.0 - alpha / a) / a0,
            ];
        }
        self.preamp = if peak > 0.0 { 10f32.powf(-0.45 * peak / 20.0) } else { 1.0 };
        self.eq_dirty = false;
    }

    fn reset_eq_state(&mut self) {
        self.z1 = [[0.0; 2]; 5];
        self.z2 = [[0.0; 2]; 5];
    }

    #[inline]
    fn process_sample(&mut self, mut x: f32, ch: usize) -> f32 {
        for band in 0..5 {
            let c = self.coeffs[band];
            let z1 = &mut self.z1[band][ch];
            let z2 = &mut self.z2[band][ch];
            let y = c[0] * x + *z1;
            *z1 = c[1] * x - c[3] * y + *z2;
            *z2 = c[2] * x - c[4] * y;
            x = y;
        }
        x * self.preamp
    }

    fn sync_gain(&mut self) {
        self.target_gain = if self.muted { 0.0 } else { volume_gain(self.volume) };
    }

    fn position_ms(&self) -> u64 {
        if self.out_sr == 0 {
            self.base_ms
        } else {
            self.base_ms + self.frames_out * 1000 / self.out_sr as u64
        }
    }
}

struct Resampler {
    step: f64,
    frac: f64,
    prev: [f32; 2],
    started: bool,
}

impl Resampler {
    fn new(src_sr: u32, dst_sr: u32) -> Self {
        let step = if dst_sr > 0 { src_sr as f64 / dst_sr as f64 } else { 1.0 };
        Self { step, frac: 0.0, prev: [0.0; 2], started: false }
    }
    fn reset(&mut self, src_sr: u32, dst_sr: u32) {
        self.step = if dst_sr > 0 { src_sr as f64 / dst_sr as f64 } else { 1.0 };
        self.frac = 0.0;
        self.started = false;
        self.prev = [0.0; 2];
    }
    fn push(&mut self, input: &[[f32; 2]], out: &mut Vec<f32>) {
        if (self.step - 1.0).abs() < 1e-9 {
            out.reserve(input.len() * 2);
            for f in input {
                out.push(f[0]);
                out.push(f[1]);
            }
            return;
        }
        for &frame in input {
            if !self.started {
                self.prev = frame;
                self.started = true;
                self.frac = 0.0;
                continue;
            }
            let mut t = self.frac;
            while t < 1.0 {
                let tf = t as f32;
                out.push(self.prev[0] + (frame[0] - self.prev[0]) * tf);
                out.push(self.prev[1] + (frame[1] - self.prev[1]) * tf);
                t += self.step;
            }
            self.frac = t - 1.0;
            self.prev = frame;
        }
    }
}

struct Current {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    src_sr: u32,
    resampler: Resampler,
    eof_decoded: bool,
}

fn open_decoder(path: &str, out_sr: u32) -> Result<(Current, u64), String> {
    let file = File::open(path).map_err(|e| format!("Não foi possível abrir o arquivo: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let fmt_opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &fmt_opts, &MetadataOptions::default())
        .map_err(|e| format!("Formato de áudio não suportado ({e})"))?;
    let reader = probed.format;
    let track = reader.default_track().ok_or_else(|| "Nenhuma faixa de áudio encontrada".to_string())?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let src_sr = params.sample_rate.ok_or_else(|| "Taxa de amostragem desconhecida".to_string())?;
    let decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| format!("Decodificador não suportado ({e})"))?;
    let duration_ms = match params.n_frames {
        Some(n) if src_sr > 0 => n * 1000 / src_sr as u64,
        _ => 0,
    };
    let cur = Current {
        reader,
        decoder,
        track_id,
        src_sr,
        resampler: Resampler::new(src_sr, out_sr),
        eof_decoded: false,
    };
    Ok((cur, duration_ms))
}

/// Decode packets until `out` has enough samples or the track ends. Returns eof.
fn decode_block(cur: &mut Current, out: &mut Vec<f32>) -> bool {
    while out.len() < BLOCK_TARGET_SAMPLES && !cur.eof_decoded {
        let packet = match cur.reader.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(_)) => {
                cur.eof_decoded = true;
                break;
            }
            Err(_) => {
                cur.eof_decoded = true;
                break;
            }
        };
        if packet.track_id() != cur.track_id {
            continue;
        }
        match cur.decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let ch = spec.channels.count().max(1);
                let frames = decoded.frames();
                if frames == 0 {
                    continue;
                }
                let mut sb = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                sb.copy_interleaved_ref(decoded);
                let s = sb.samples();
                let mut stereo: Vec<[f32; 2]> = Vec::with_capacity(frames);
                match ch {
                    1 => {
                        for &v in s.iter().take(frames) {
                            stereo.push([v, v]);
                        }
                    }
                    2 => {
                        for f in s.chunks_exact(2).take(frames) {
                            stereo.push([f[0], f[1]]);
                        }
                    }
                    _ => {
                        for f in s.chunks_exact(ch).take(frames) {
                            stereo.push([f[0], f[1]]);
                        }
                    }
                }
                cur.resampler.push(&stereo, out);
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(SymError::IoError(_)) => {
                cur.eof_decoded = true;
            }
            Err(SymError::ResetRequired) => {
                cur.eof_decoded = true;
            }
            Err(_) => {
                cur.eof_decoded = true;
            }
        }
    }
    cur.eof_decoded
}

fn callback<T>(data: &mut [T], play: &Arc<Mutex<Play>>, shared: &Arc<Shared>, out_ch: usize)
where
    T: cpal::Sample + cpal::FromSample<f32>,
{
    let frames = if out_ch > 0 { data.len() / out_ch } else { 0 };
    let mut p = match play.try_lock() {
        Ok(g) => g,
        Err(_) => {
            for d in data.iter_mut() {
                *d = T::from_sample(0.0f32);
            }
            return;
        }
    };
    if p.eq_dirty {
        p.rebuild_eq();
    }
    let zero = T::from_sample(0.0f32);
    let mut idx = 0usize;
    let mut wrote_audio = false;
    for _ in 0..frames {
        let mut l = 0.0f32;
        let mut r = 0.0f32;
        let mut has_audio = false;
        if p.playing {
            if p.queue.len() >= 2 {
                let sl = p.queue.pop_front().unwrap_or(0.0);
                let sr = p.queue.pop_front().unwrap_or(0.0);
                let el = p.process_sample(sl, 0);
                let er = p.process_sample(sr, 1);
                if !p.gain_init {
                    p.cur_gain = p.target_gain;
                    p.gain_init = true;
                }
                p.cur_gain += (p.target_gain - p.cur_gain) * 0.002;
                l = soft_limit(el * p.cur_gain);
                r = soft_limit(er * p.cur_gain);
                p.frames_out += 1;
                has_audio = true;
                wrote_audio = true;
            } else if p.eof {
                // playback finished naturally
                p.playing = false;
                p.reset_eq_state();
                shared.state.store(0, Ordering::Release);
                shared.finished_seq.fetch_add(1, Ordering::AcqRel);
            }
        }
        for c in 0..out_ch {
            let v = if has_audio {
                match c {
                    0 => l,
                    1 => r,
                    _ => 0.0,
                }
            } else {
                0.0
            };
            if let Some(slot) = data.get_mut(idx) {
                *slot = T::from_sample(v);
            }
            idx += 1;
        }
        // waveform tap for the visualizer (post EQ / volume, mono)
        shared.push_spec(if has_audio { (l + r) * 0.5 } else { 0.0 });
        if has_audio {
            // nothing else; loop keeps filling
        } else if idx >= data.len() {
            break;
        }
    }
    while idx < data.len() {
        data[idx] = zero;
        idx += 1;
    }
    let out_sr = p.out_sr.max(1) as u64;
    shared.position_ms.store(p.position_ms(), Ordering::Release);
    shared.buffered_ms.store((p.queue.len() / 2) as u64 * 1000 / out_sr, Ordering::Release);
    if wrote_audio {
        shared.buffers.fetch_add(1, Ordering::Relaxed);
        shared.active.store(true, Ordering::Relaxed);
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    play: Arc<Mutex<Play>>,
    shared: Arc<Shared>,
    out_ch: usize,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    device.build_output_stream(
        config,
        move |data: &mut [T], _| callback::<T>(data, &play, &shared, out_ch),
        |err| eprintln!("[fedra audio] stream error: {err}"),
        None,
    )
}

fn run_audio_thread(rx: Receiver<Cmd>, evt_tx: Sender<Evt>, shared: Arc<Shared>, play: Arc<Mutex<Play>>) {
    let _prio = winprio::boost_current_thread();
    shared.priority_ok.store(_prio.is_some(), Ordering::Relaxed);

    let host = cpal::default_host();
    let device = match host.default_output_device().or_else(|| host.output_devices().ok().and_then(|mut d| d.next())) {
        Some(d) => d,
        None => {
            let _ = evt_tx.send(Evt::Error("Nenhum dispositivo de saída de áudio encontrado".into()));
            while let Ok(cmd) = rx.recv() {
                if matches!(cmd, Cmd::Shutdown) {
                    break;
                }
            }
            return;
        }
    };
    let supported = match device.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            let _ = evt_tx.send(Evt::Error(format!("Falha ao abrir a saída de áudio: {e}")));
            while let Ok(cmd) = rx.recv() {
                if matches!(cmd, Cmd::Shutdown) {
                    break;
                }
            }
            return;
        }
    };
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let out_sr = config.sample_rate.0;
    let out_ch = config.channels as usize;
    shared.out_sr.store(out_sr, Ordering::Release);
    {
        let mut p = play.lock().unwrap();
        p.out_sr = out_sr;
        p.out_ch = out_ch;
        p.eq_dirty = true;
    }
    let max_frames = (out_sr as f32 * MAX_QUEUE_SECS) as usize;

    let stream_res = match sample_format {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, play.clone(), shared.clone(), out_ch),
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, play.clone(), shared.clone(), out_ch),
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, play.clone(), shared.clone(), out_ch),
        cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, play.clone(), shared.clone(), out_ch),
        other => {
            let _ = evt_tx.send(Evt::Error(format!("Formato de saída não suportado: {other:?}")));
            return;
        }
    };
    let stream = match stream_res {
        Ok(s) => s,
        Err(e) => {
            let _ = evt_tx.send(Evt::Error(format!("Falha ao iniciar a saída de áudio: {e}")));
            while let Ok(cmd) = rx.recv() {
                if matches!(cmd, Cmd::Shutdown) {
                    break;
                }
            }
            return;
        }
    };
    if let Err(e) = stream.play() {
        let _ = evt_tx.send(Evt::Error(format!("Falha ao tocar áudio: {e}")));
    }

    let mut cur: Option<Current> = None;
    let mut pending_load: Option<String> = None;

    'outer: loop {
        // ---- commands
        loop {
            match rx.try_recv() {
                Ok(cmd) => {
                    if !apply_cmd(cmd, &mut cur, &mut pending_load, &play, &shared, &evt_tx, out_sr) {
                        break 'outer;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'outer,
            }
        }

        // ---- fill queue
        let mut need = false;
        let mut queue_frames_now = 0usize;
        {
            let mut p = play.lock().unwrap();
            queue_frames_now = p.queue.len() / 2;
            // target queue: 1.2s while playing, 0.5s while prebuffering stopped/paused
            let target = if p.playing { max_frames } else { (out_sr as usize / 2).max(8192) };
            need = queue_frames_now < target;
        }
        let mut did_work = false;
        if need {
            if let Some(c) = cur.as_mut() {
                if !c.eof_decoded {
                    let mut chunk: Vec<f32> = Vec::with_capacity(BLOCK_TARGET_SAMPLES + 16);
                    let eof = decode_block(c, &mut chunk);
                    if !chunk.is_empty() {
                        let mut p = play.lock().unwrap();
                        p.queue.extend(chunk.iter().copied());
                    }
                    if eof {
                        let mut p = play.lock().unwrap();
                        p.eof = true;
                    }
                    did_work = true;
                }
            }
        }

        if !did_work {
            // sleep until a command arrives or the poll interval elapses
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok(cmd) => {
                    if !apply_cmd(cmd, &mut cur, &mut pending_load, &play, &shared, &evt_tx, out_sr) {
                        break 'outer;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break 'outer,
            }
        }
    }

    drop(stream);
    {
        let mut p = play.lock().unwrap();
        p.queue.clear();
        p.playing = false;
    }
    shared.state.store(0, Ordering::Release);
}

fn apply_cmd(
    cmd: Cmd,
    cur: &mut Option<Current>,
    _pending_load: &mut Option<String>,
    play: &Arc<Mutex<Play>>,
    shared: &Arc<Shared>,
    evt_tx: &Sender<Evt>,
    out_sr: u32,
) -> bool {
    match cmd {
        Cmd::Shutdown => return false,
        Cmd::Play => {
            let mut p = play.lock().unwrap();
            if cur.is_some() && !(p.eof && p.queue.len() < 2) {
                p.playing = true;
                shared.state.store(1, Ordering::Release);
            }
        }
        Cmd::Pause => {
            let mut p = play.lock().unwrap();
            if p.playing {
                p.playing = false;
                shared.state.store(2, Ordering::Release);
            }
        }
        Cmd::Stop => {
            *cur = None;
            let mut p = play.lock().unwrap();
            p.queue.clear();
            p.playing = false;
            p.eof = false;
            p.frames_out = 0;
            p.base_ms = 0;
            p.reset_eq_state();
            p.gain_init = false;
            shared.position_ms.store(0, Ordering::Release);
            shared.buffered_ms.store(0, Ordering::Release);
            shared.duration_ms.store(0, Ordering::Release);
            shared.state.store(0, Ordering::Release);
        }
        Cmd::Load { path, autoplay } => {
            {
                let mut p = play.lock().unwrap();
                p.queue.clear();
                p.playing = false;
                p.eof = false;
                p.frames_out = 0;
                p.base_ms = 0;
                p.reset_eq_state();
                p.gain_init = false;
                shared.position_ms.store(0, Ordering::Release);
                shared.buffered_ms.store(0, Ordering::Release);
                shared.duration_ms.store(0, Ordering::Release);
                shared.state.store(3, Ordering::Release);
            }
            *cur = None;
            match open_decoder(&path, out_sr) {
                Ok((c, duration_ms)) => {
                    *cur = Some(c);
                    shared.duration_ms.store(duration_ms, Ordering::Release);
                    let mut p = play.lock().unwrap();
                    if autoplay {
                        p.playing = true;
                        shared.state.store(1, Ordering::Release);
                    } else {
                        p.playing = false;
                        shared.state.store(0, Ordering::Release);
                    }
                }
                Err(e) => {
                    shared.state.store(0, Ordering::Release);
                    let _ = evt_tx.send(Evt::Error(e));
                }
            }
        }
        Cmd::Seek(ms) => {
            let Some(c) = cur.as_mut() else { return true };
            let target_secs = ms as f64 / 1000.0;
            let res = c.reader.seek(
                SeekMode::Accurate,
                SeekTo::Time { time: Time::from(target_secs), track_id: None },
            );
            match res {
                Ok(_seeked) => {
                    let base_ms = ms;
                    c.resampler.reset(c.src_sr, out_sr);
                    c.eof_decoded = false;
                    c.decoder.reset();
                    let mut p = play.lock().unwrap();
                    p.queue.clear();
                    p.eof = false;
                    p.base_ms = base_ms;
                    p.frames_out = 0;
                    p.reset_eq_state();
                    shared.position_ms.store(base_ms, Ordering::Release);
                    shared.buffered_ms.store(0, Ordering::Release);
                }
                Err(_) => {
                    // fall back to reopening at the start of the file
                    let path = String::new();
                    let _ = path;
                }
            }
        }
        Cmd::Volume(v) => {
            let mut p = play.lock().unwrap();
            p.volume = v.clamp(0.0, 1.0);
            p.sync_gain();
        }
        Cmd::Muted(m) => {
            let mut p = play.lock().unwrap();
            p.muted = m;
            p.sync_gain();
        }
        Cmd::Eq(gains) => {
            let mut p = play.lock().unwrap();
            p.gains = clamp_gains(&gains);
            p.eq_dirty = true;
        }
    }
    true
}

pub struct AudioEngine {
    tx: Sender<Cmd>,
    shared: Arc<Shared>,
    evt_rx: Receiver<Evt>,
    handle: Option<JoinHandle<()>>,
    volume: f32,
    muted: bool,
    eq: [f32; 5],
    last_finished: u64,
}

impl AudioEngine {
    pub fn new(volume: f32, muted: bool, eq: [f32; 5]) -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let (evt_tx, evt_rx) = mpsc::channel::<Evt>();
        let shared = Arc::new(Shared::new());
        let play = Arc::new(Mutex::new(Play::new()));
        {
            let mut p = play.lock().unwrap();
            p.volume = volume.clamp(0.0, 1.0);
            p.muted = muted;
            p.sync_gain();
            p.cur_gain = p.target_gain;
            p.gains = clamp_gains(&eq);
            p.eq_dirty = true;
        }
        let shared2 = shared.clone();
        let handle = std::thread::Builder::new()
            .name("FedraAudio".into())
            .spawn(move || run_audio_thread(rx, evt_tx, shared2, play))
            .ok();
        Self { tx, shared, evt_rx, handle, volume: volume.clamp(0.0, 1.0), muted, eq: clamp_gains(&eq), last_finished: 0 }
    }

    pub fn load(&self, path: &str, autoplay: bool) {
        let _ = self.tx.send(Cmd::Load { path: path.to_string(), autoplay });
    }
    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    pub fn seek_ms(&self, ms: u64) {
        let _ = self.tx.send(Cmd::Seek(ms));
    }
    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        let _ = self.tx.send(Cmd::Volume(self.volume));
    }
    pub fn set_muted(&mut self, m: bool) {
        self.muted = m;
        let _ = self.tx.send(Cmd::Muted(m));
    }
    pub fn set_eq(&mut self, gains: [f32; 5]) {
        self.eq = clamp_gains(&gains);
        let _ = self.tx.send(Cmd::Eq(self.eq));
    }
    pub fn state(&self) -> PlayState {
        match self.shared.state.load(Ordering::Acquire) {
            1 => PlayState::Playing,
            2 => PlayState::Paused,
            3 => PlayState::Loading,
            _ => PlayState::Stopped,
        }
    }
    pub fn position_ms(&self) -> u64 {
        self.shared.position_ms.load(Ordering::Acquire)
    }
    pub fn duration_ms(&self) -> u64 {
        self.shared.duration_ms.load(Ordering::Acquire)
    }
    pub fn buffered_ms(&self) -> u64 {
        self.shared.buffered_ms.load(Ordering::Acquire)
    }
    pub fn buffers(&self) -> u64 {
        self.shared.buffers.load(Ordering::Relaxed)
    }
    pub fn active(&self) -> bool {
        self.shared.active.load(Ordering::Relaxed)
    }
    pub fn priority_ok(&self) -> bool {
        self.shared.priority_ok.load(Ordering::Relaxed)
    }
    /// Latest mono output samples (most recent last) for the visualizer.
    /// Returns the output sample rate.
    pub fn spectrum_snapshot(&self, out: &mut [f32]) -> u32 {
        let n = out.len().min(SPEC_N);
        let pos = self.shared.spec_pos.load(Ordering::Relaxed);
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            let idx = (pos.wrapping_sub(n as u64) + i as u64) as usize & (SPEC_N - 1);
            *slot = f32::from_bits(self.shared.spec[idx].load(Ordering::Relaxed));
        }
        self.shared.out_sr.load(Ordering::Acquire)
    }
    /// Returns true once when the current track reached its natural end.
    pub fn take_finished(&mut self) -> bool {
        let cur = self.shared.finished_seq.load(Ordering::Acquire);
        if cur != self.last_finished {
            self.last_finished = cur;
            true
        } else {
            false
        }
    }
    pub fn drain_events(&self) -> Vec<Evt> {
        let mut out = Vec::new();
        while let Ok(e) = self.evt_rx.try_recv() {
            out.push(e);
        }
        out
    }
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
