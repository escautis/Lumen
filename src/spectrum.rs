//! Real-time audio analyzer for the hero visualizer.
//!
//! The audio callback writes the latest mono output samples into a lock-free
//! ring (`audio::Shared`). Every frame the analyzer runs a 2048-point FFT over
//! that window and exposes 48 log-spaced, smoothed bands (35 Hz - 16 kHz) plus
//! bass / mid / treble envelopes, and decimates the same window into a short
//! oscilloscope waveform. The liquid spectrum is painted from these values:
//! every displacement is proportional to the live signal, so when the sound
//! drops (or pauses) the wave collapses back onto the artwork disc instead of
//! keeping an idle shape.

use crate::audio::{AudioEngine, SPEC_N};

pub const BANDS: usize = 48;
/// Points in the oscilloscope waveform (mirrored around the disc when painted).
pub const WAVE_N: usize = 192;
const MIN_HZ: f32 = 35.0;
const MAX_HZ: f32 = 16000.0;
const DB_LO: f32 = -54.0;
const DB_HI: f32 = -8.0;
/// Mono samples used for the waveform (the newest slice of the ring).
const WAVE_SPAN: usize = 1152;
/// Fixed oscilloscope gain (no auto-gain: quiet audio must look quiet).
const WAVE_GAIN: f32 = 1.85;
/// Band envelope attack / release time constants (seconds).
const BAND_ATTACK: f32 = 0.035;
const BAND_RELEASE: f32 = 0.14;
/// Waveform smoothing time constant (seconds).
const WAVE_SMOOTH: f32 = 0.022;
/// Idle decay time constants (seconds) used when playback is paused.
const IDLE_BAND_DECAY: f32 = 0.16;
const IDLE_WAVE_DECAY: f32 = 0.10;

pub struct Analyzer {
    /// Smoothed log-spaced band levels (0..1), low to high frequency.
    pub bands: [f32; BANDS],
    /// Fixed-gain oscilloscope waveform in -1..1 (newest samples last).
    pub wave: [f32; WAVE_N],
    /// Envelopes derived from the bands (0..1).
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    /// Overall energy (0..1): max of the three envelopes.
    pub level: f32,
    samples: [f32; SPEC_N],
    re: [f32; SPEC_N],
    im: [f32; SPEC_N],
    hann: [f32; SPEC_N],
    edges: [(f32, f32); BANDS],
    bass_idx: (usize, usize),
    mid_idx: (usize, usize),
    treble_idx: (usize, usize),
}

impl Analyzer {
    pub fn new() -> Self {
        let mut hann = [0.0f32; SPEC_N];
        for (i, w) in hann.iter_mut().enumerate() {
            let x = i as f32 / (SPEC_N - 1) as f32;
            *w = 0.5 - 0.5 * (std::f32::consts::TAU * x).cos();
        }
        let ratio = MAX_HZ / MIN_HZ;
        let mut edges = [(0.0f32, 0.0f32); BANDS];
        for (i, e) in edges.iter_mut().enumerate() {
            let f0 = MIN_HZ * ratio.powf(i as f32 / BANDS as f32);
            let f1 = MIN_HZ * ratio.powf((i + 1) as f32 / BANDS as f32);
            *e = (f0, f1);
        }
        // band index ranges by centre frequency: bass < 220 Hz, mids < 2.2 kHz
        let mut bass_end = 1usize;
        let mut mid_end = bass_end + 1;
        for (i, &(f0, f1)) in edges.iter().enumerate() {
            let fc = (f0 * f1).sqrt();
            if fc < 220.0 {
                bass_end = i + 1;
            }
            if fc < 2200.0 {
                mid_end = i + 1;
            }
        }
        let bass_end = bass_end.clamp(1, BANDS - 2);
        let mid_end = mid_end.clamp(bass_end + 1, BANDS - 1);
        Self {
            bands: [0.0; BANDS],
            wave: [0.0; WAVE_N],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            level: 0.0,
            samples: [0.0; SPEC_N],
            re: [0.0; SPEC_N],
            im: [0.0; SPEC_N],
            hann,
            edges,
            bass_idx: (0, bass_end),
            mid_idx: (bass_end, mid_end),
            treble_idx: (mid_end, BANDS),
        }
    }

    /// Pull the latest samples from the engine and refresh bands and waveform.
    /// `dt` is the time since the previous update; attack/release constants are
    /// time based so the motion is the same at any frame rate. When not playing
    /// everything decays smoothly to rest.
    pub fn update(&mut self, audio: &AudioEngine, playing: bool, dt: f32) {
        let dt = dt.clamp(0.001, 0.5);
        if playing {
            let sr = audio.spectrum_snapshot(&mut self.samples).max(8000) as f32;
            for i in 0..SPEC_N {
                self.re[i] = self.samples[i] * self.hann[i];
                self.im[i] = 0.0;
            }
            fft(&mut self.re, &mut self.im);
            let scale = 4.0 / SPEC_N as f32;
            let max_bin = SPEC_N / 2 - 1;
            let attack = 1.0 - (-dt / BAND_ATTACK).exp();
            let release = 1.0 - (-dt / BAND_RELEASE).exp();
            for b in 0..BANDS {
                let (f0, f1) = self.edges[b];
                let k0 = (f0 * SPEC_N as f32 / sr).max(1.0);
                let k1 = (f1 * SPEC_N as f32 / sr).min(max_bin as f32);
                let lo = (k0.floor() as usize).clamp(1, max_bin);
                let hi = (k1.ceil() as usize).clamp(lo, max_bin);
                let mut acc = 0.0f32;
                for k in lo..=hi {
                    acc += (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * scale;
                }
                let mag = acc / (hi - lo + 1) as f32;
                // gentle high-frequency tilt so treble stays visible
                let tilt = 1.0 + 0.55 * (b as f32 / (BANDS - 1) as f32);
                let v = band_unit(mag * tilt);
                let cur = self.bands[b];
                let k = if v > cur { attack } else { release };
                self.bands[b] = cur + (v - cur) * k;
            }

            // ---- oscilloscope waveform from the newest samples (fixed gain)
            let start = SPEC_N - WAVE_SPAN;
            let dc = mean_dc(&self.samples[start..]);
            let smooth = 1.0 - (-dt / WAVE_SMOOTH).exp();
            let chunk = WAVE_SPAN / WAVE_N;
            for (j, slot) in self.wave.iter_mut().enumerate() {
                let a = start + j * chunk;
                let b = (a + chunk).min(SPEC_N);
                let mut sum = 0.0f32;
                for &s in &self.samples[a..b] {
                    sum += s;
                }
                let avg = sum / (b - a).max(1) as f32;
                let v = wave_sample(avg, dc);
                *slot += (v - *slot) * smooth;
            }
        } else {
            self.decay_idle(dt);
            return;
        }
        self.recompute_env();
    }

    /// Let every band and waveform sample fall back to rest. Used while paused
    /// and exposed so tests can assert the retraction without an audio device.
    pub fn decay_idle(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.5);
        let decay_b = (-dt / IDLE_BAND_DECAY).exp();
        let decay_w = (-dt / IDLE_WAVE_DECAY).exp();
        for b in &mut self.bands {
            *b *= decay_b;
            if *b < 0.002 {
                *b = 0.0;
            }
        }
        for w in &mut self.wave {
            *w *= decay_w;
            if w.abs() < 0.002 {
                *w = 0.0;
            }
        }
        self.recompute_env();
    }

    fn recompute_env(&mut self) {
        self.bass = macro_env(&self.bands, self.bass_idx);
        self.mid = macro_env(&self.bands, self.mid_idx);
        self.treble = macro_env(&self.bands, self.treble_idx);
        self.level = self.bass.max(self.mid).max(self.treble);
    }

    pub fn is_idle(&self) -> bool {
        self.level < 0.01 && self.wave.iter().all(|v| v.abs() < 0.01)
    }

    /// Test helper: replace the band array and refresh the envelopes.
    #[cfg(test)]
    pub(crate) fn set_bands_test(&mut self, bands: [f32; BANDS]) {
        self.bands = bands;
        self.recompute_env();
    }

    /// Test helper: frequency ranges of the bass / mid / treble envelopes.
    #[cfg(test)]
    pub(crate) fn band_ranges_test(&self) -> ((usize, usize), (usize, usize), (usize, usize)) {
        (self.bass_idx, self.mid_idx, self.treble_idx)
    }
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

/// Map a linear FFT magnitude to a 0..1 band level using the dB window.
fn band_unit(mag: f32) -> f32 {
    let db = 20.0 * (mag.max(0.0) + 1e-7).log10();
    ((db - DB_LO) / (DB_HI - DB_LO)).clamp(0.0, 1.0).powf(1.25)
}

/// Fixed-gain, DC-free oscilloscope sample in -1..1.
fn wave_sample(avg: f32, dc: f32) -> f32 {
    ((avg - dc) * WAVE_GAIN).clamp(-1.0, 1.0)
}

fn mean_dc(samples: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for &s in samples {
        sum += s;
    }
    sum / samples.len().max(1) as f32
}

/// Blend of mean and peak inside a band range so both sustained and transient
/// content move the envelopes.
fn macro_env(bands: &[f32; BANDS], (lo, hi): (usize, usize)) -> f32 {
    if hi <= lo || lo >= BANDS {
        return 0.0;
    }
    let hi = hi.min(BANDS);
    let mut sum = 0.0f32;
    let mut peak = 0.0f32;
    for &v in &bands[lo..hi] {
        sum += v;
        if v > peak {
            peak = v;
        }
    }
    let mean = sum / (hi - lo) as f32;
    (mean * 0.55 + peak * 0.45).clamp(0.0, 1.0)
}

/// In-place iterative radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wlen_re, wlen_im) = (ang.cos(), ang.sin());
        let half = len / 2;
        let mut i = 0usize;
        while i < n {
            let (mut w_re, mut w_im) = (1.0f32, 0.0f32);
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let nw_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = nw_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_sine_bin() {
        let mut re = [0.0f32; 64];
        let mut im = [0.0f32; 64];
        for i in 0..64 {
            re[i] = (std::f32::consts::TAU * 5.0 * i as f32 / 64.0).sin();
        }
        fft(&mut re, &mut im);
        let mag5 = (re[5] * re[5] + im[5] * im[5]).sqrt();
        let mag9 = (re[9] * re[9] + im[9] * im[9]).sqrt();
        assert!(mag5 > 20.0 && mag9 < 1.0, "mag5={mag5} mag9={mag9}");
    }

    #[test]
    fn envelopes_are_bounded() {
        let mut a = Analyzer::new();
        assert_eq!(a.bass + a.mid + a.treble + a.level, 0.0);
        a.bands[0] = 1.0;
        a.bands[47] = 1.0;
        a.bass = macro_env(&a.bands, a.bass_idx);
        a.treble = macro_env(&a.bands, a.treble_idx);
        assert!(a.bass > 0.2 && a.bass <= 1.0);
        assert!(a.treble > 0.01 && a.treble <= 1.0);
        assert_eq!((a.bass_idx.0, a.treble_idx.1), (0, BANDS));
        assert!(a.bass_idx.1 < a.mid_idx.1 && a.mid_idx.1 < a.treble_idx.0 + 1);
    }

    #[test]
    fn silence_retracts_envelopes_and_wave() {
        let mut a = Analyzer::new();
        a.bands = [0.9; BANDS];
        a.wave = [0.8; WAVE_N];
        a.recompute_env();
        assert!(a.level > 0.5, "loud input must raise level: {}", a.level);
        // half a second of silence: down to ~5% (bands) and < 1% (wave)
        a.decay_idle(0.5);
        assert!(a.level < 0.07, "level did not collapse: {}", a.level);
        assert!(a.wave.iter().all(|v| v.abs() < 0.02), "wave did not collapse");
        // after a couple of seconds everything is exactly at rest
        for _ in 0..8 {
            a.decay_idle(0.5);
        }
        assert!(a.is_idle(), "analyzer should be idle: level={} wave={:?}", a.level, a.wave[0]);
        assert_eq!(a.bass + a.mid + a.treble + a.level, 0.0);
    }

    #[test]
    fn wave_gain_is_fixed_and_bounded() {
        // quiet signal stays quiet (no auto-gain), loud signal saturates at +-1
        let quiet = wave_sample(0.05, 0.0);
        let loud = wave_sample(2.0, 0.0);
        assert!((quiet - 0.05 * WAVE_GAIN).abs() < 1e-5, "quiet={quiet}");
        assert_eq!(loud, 1.0);
        assert_eq!(wave_sample(-2.0, 0.0), -1.0);
        // DC is removed before scaling
        assert_eq!(wave_sample(0.4, 0.4), 0.0);
    }

    #[test]
    fn band_scale_is_monotonic() {
        let lo = band_unit(0.0001);
        let mid = band_unit(0.05);
        let hi = band_unit(1.0);
        assert_eq!(lo, 0.0);
        assert!(mid > 0.2 && mid < 1.0, "mid={mid}");
        assert_eq!(hi, 1.0);
    }
}
