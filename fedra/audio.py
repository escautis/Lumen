"""Audio engine: decoded buffers -> numpy EQ + perceptual volume -> QAudioSink.

QMediaPlayer decodes with the bundled FFmpeg backend and emits PCM through
QAudioBufferOutput. We process the PCM (5-band FIR equalizer + perceptual
volume curve) and push it to a QAudioSink. This is what makes the equalizer
and the quieter 0-100% volume work without any external dependency.

All decoding, DSP and feeding run on a dedicated audio thread (`AudioEngine`
is a thin facade for the GUI thread), so stalls in the UI - hiding the window
to the tray, resizing, opening dialogs - never interrupt playback.
"""

import math
import sys
import time

import numpy as np
from PySide6.QtCore import QMetaObject, QObject, QThread, QTimer, QUrl, Signal, Slot, Qt
from PySide6.QtMultimedia import (QAudioBufferOutput, QAudioFormat, QAudioSink, QMediaDevices,
                                  QMediaPlayer, QtAudio)

EQ_BANDS = (60.0, 230.0, 910.0, 3600.0, 14000.0)
EQ_BAND_LABELS = ("60", "230", "910", "3,6k", "14k")
EQ_MIN_DB = -12.0
EQ_MAX_DB = 12.0
MASTER_GAIN = 0.62  # headroom so 100% is loud but never harsh / clipping

# (key, label, gains in dB for each band)
EQ_PRESETS = (
    ("flat", "Flat", (0, 0, 0, 0, 0)),
    ("rock", "Rock", (5, 3, -1, 2, 5)),
    ("pop", "Pop", (-1, 2, 4, 2, -1)),
    ("jazz", "Jazz", (4, 2, -1, 2, 4)),
    ("classical", "Clássico", (4, 2, -1, 3, 4)),
    ("electronic", "Eletrônica", (5, 2, 0, 3, 4)),
    ("bass", "Grave", (8, 4, 0, -2, -2)),
    ("vocal", "Vocal", (-2, 0, 4, 4, 2)),
    ("custom", "Personalizado", None),
)
EQ_PRESET_KEYS = tuple(p[0] for p in EQ_PRESETS)
EQ_PRESET_LABELS = {k: label for k, label, _ in EQ_PRESETS}
EQ_PRESET_GAINS = {k: tuple(g) for k, _, g in EQ_PRESETS if g is not None}

_EQ_HOP = 4096
_EQ_N = 8192
_EQ_TAPS = 4097
FILTER_DELAY_MS = 46.0  # group delay of the FIR at 44.1 kHz
_EQ_WINDOW = np.blackman(_EQ_TAPS)
_POS_TICK_S = 0.045  # how often the audio thread refreshes the cached position
_SINK_BUFFER_S = 0.45  # deeper jitter buffer so UI bursts never starve the sink
_MAX_QUEUE_S = 1.20
_FEED_INTERVAL_MS = 8


def _raise_current_thread_priority():
    """Boost the calling (audio) thread on Windows; returns an MMCSS handle or None."""
    if sys.platform != "win32":
        return None
    handle = None
    try:
        import ctypes
        from ctypes import wintypes
        k32 = ctypes.windll.kernel32
        k32.GetCurrentThread.restype = wintypes.HANDLE
        k32.SetThreadPriority.argtypes = [wintypes.HANDLE, ctypes.c_int]
        k32.SetThreadPriority.restype = wintypes.BOOL
        # THREAD_PRIORITY_HIGHEST = 2
        k32.SetThreadPriority(k32.GetCurrentThread(), 2)
    except Exception:
        pass
    try:
        import ctypes
        from ctypes import wintypes
        avrt = ctypes.windll.avrt
        avrt.AvSetMmThreadCharacteristicsW.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(wintypes.DWORD)]
        avrt.AvSetMmThreadCharacteristicsW.restype = wintypes.HANDLE
        task_index = wintypes.DWORD(0)
        mm = avrt.AvSetMmThreadCharacteristicsW("Pro Audio", ctypes.byref(task_index))
        if mm:
            handle = mm
            try:
                avrt.AvSetMmThreadPriority.argtypes = [wintypes.HANDLE, ctypes.c_int]
                avrt.AvSetMmThreadPriority.restype = ctypes.c_long
                avrt.AvSetMmThreadPriority(mm, 2)  # AVRT_PRIORITY_HIGH
            except Exception:
                pass
    except Exception:
        handle = None
    return handle


def _restore_current_thread_priority(handle):
    if not handle or sys.platform != "win32":
        return
    try:
        import ctypes
        from ctypes import wintypes
        avrt = ctypes.windll.avrt
        avrt.AvRevertMmThreadCharacteristics.argtypes = [wintypes.HANDLE]
        avrt.AvRevertMmThreadCharacteristics.restype = wintypes.BOOL
        avrt.AvRevertMmThreadCharacteristics(handle)
    except Exception:
        pass

_SF_ENUM = {
    "Int16": QAudioFormat.SampleFormat.Int16,
    "Int32": QAudioFormat.SampleFormat.Int32,
    "Float": QAudioFormat.SampleFormat.Float,
    "UInt8": QAudioFormat.SampleFormat.UInt8,
}


def clamp_gains(gains):
    out = []
    for i in range(len(EQ_BANDS)):
        try:
            g = float(gains[i]) if gains is not None and i < len(gains) else 0.0
        except Exception:
            g = 0.0
        out.append(max(EQ_MIN_DB, min(EQ_MAX_DB, g)))
    return out


def volume_gain(volume):
    """Perceptual 0..100% -> linear gain (-40 dB to -4 dB, with headroom)."""
    v = max(0.0, min(1.0, float(volume)))
    if v <= 0.0:
        return 0.0
    return float(MASTER_GAIN * 10.0 ** (-2.0 * (1.0 - v)))


def legacy_volume_to_new(old):
    """Convert a pre-1.1 linear volume (0..1) to the perceptual scale keeping loudness."""
    v = max(0.0, min(1.0, float(old)))
    if v <= 1e-6:
        return 0.0
    return max(0.0, min(1.0, 1.0 + math.log10(v / MASTER_GAIN) / 2.0))


def preset_matching(gains):
    g = clamp_gains(gains)
    for key, _, values in EQ_PRESETS:
        if values is None:
            continue
        if all(abs(a - b) < 0.05 for a, b in zip(g, values)):
            return key
    return "custom"


def eq_preamp(gains):
    """Small preamp to offset the largest boost so the EQ never clips."""
    peak = max(0.0, max(clamp_gains(gains)))
    return float(10.0 ** (-0.45 * peak / 20.0))


def eq_db_curve(gains, freqs):
    """Smooth dB curve in log-frequency from the five band gains."""
    gains = clamp_gains(gains)
    f = np.maximum(np.asarray(freqs, dtype=np.float64), 20.0)
    lf = np.log2(f)
    db = np.zeros_like(f)
    width = 0.66
    for fc, g in zip(EQ_BANDS, gains):
        if abs(g) < 1e-9:
            continue
        db += g * np.exp(-0.5 * ((lf - math.log2(fc)) / width) ** 2)
    return db


def design_eq_filter(gains, sr):
    """Linear-phase 4097-tap FIR for the band gains (group delay 2048 samples)."""
    gains = clamp_gains(gains)
    h = np.zeros(_EQ_TAPS, dtype=np.float64)
    if all(abs(g) < 1e-6 for g in gains):
        h[_EQ_TAPS // 2] = 1.0
        return h
    freqs = np.fft.rfftfreq(_EQ_N, 1.0 / float(sr))
    mag = 10.0 ** (eq_db_curve(gains, freqs) / 20.0) * eq_preamp(gains)
    spec = np.zeros(_EQ_N, dtype=np.float64)
    spec[:len(mag)] = mag
    spec[len(mag):] = mag[-2:0:-1]
    imp = np.fft.ifft(spec).real
    half = _EQ_TAPS // 2
    idx = (np.arange(_EQ_TAPS) - half) % _EQ_N
    return imp[idx] * _EQ_WINDOW


def _fmt_name(fmt):
    return str(fmt.sampleFormat()).split(".")[-1]


def _decode(raw, name, ch):
    if name == "Int16":
        arr = np.frombuffer(raw, dtype="<i2")
        usable = (arr.size // ch) * ch
        return arr[:usable].reshape(-1, ch).astype(np.float32) / 32768.0
    if name == "Int32":
        arr = np.frombuffer(raw, dtype="<i4")
        usable = (arr.size // ch) * ch
        return (arr[:usable].reshape(-1, ch).astype(np.float64) / 2147483648.0).astype(np.float32)
    if name == "Float":
        arr = np.frombuffer(raw, dtype="<f4")
        usable = (arr.size // ch) * ch
        return np.array(arr[:usable].reshape(-1, ch), dtype=np.float32, copy=True)
    if name == "UInt8":
        arr = np.frombuffer(raw, dtype="u1")
        usable = (arr.size // ch) * ch
        return (arr[:usable].reshape(-1, ch).astype(np.float32) - 128.0) / 128.0
    return None


def _encode(frames, name):
    if frames.size == 0:
        return b""
    if name == "Int16":
        return np.clip(frames * 32767.0, -32768.0, 32767.0).astype("<i2").tobytes()
    if name == "Int32":
        return np.clip(frames * 2147483647.0, -2147483648.0, 2147483647.0).astype("<i4").tobytes()
    if name == "Float":
        return frames.astype("<f4").tobytes()
    if name == "UInt8":
        return np.clip(frames * 128.0 + 128.0, 0.0, 255.0).astype("u1").tobytes()
    return b""


def _soft_limit(x):
    """Transparent below 0.8, gentle saturating knee above, hard ceiling at 1.0."""
    ax = np.abs(x)
    lim = 0.8 + 0.2 * np.tanh((ax - 0.8) / 0.2)
    return np.where(ax > 0.8, np.sign(x) * lim, x).astype(np.float32, copy=False)


class _AudioCore(QObject):
    """Lives on the audio thread: owns the media player, DSP pipeline and sink."""

    positionChanged = Signal(int)
    durationChanged = Signal(int)
    playbackStateChanged = Signal(object)
    mediaStatusChanged = Signal(object)
    errorOccurred = Signal(object, str)
    positionTick = Signal(int)

    def __init__(self):
        super().__init__()
        self.player = None
        self._bufout = None
        self._timer = None
        self._started = False

        self._volume = 0.8
        self._muted = False
        self._target_gain = volume_gain(0.8)
        self._cur_gain = self._target_gain

        self._gains = [0.0] * 5
        self._sr = 0
        self._ch = 0
        self._sf_name = ""
        self._sig = None

        self._out_sr = 0
        self._out_ch = 0
        self._out_sf_name = ""
        self._out_block = 4
        self._out_bps = 1
        self._out_bytes_per_sec = 0
        self._filt = None
        self._filt_target = None
        self._filt_dirty = False
        self._prev_hop = None
        self._pending = None
        self._queue = bytearray()

        self._sink = None
        self._io = None
        self._paused = False
        self.buffers_received = 0
        self._snapshot_ms = 0.0
        self._active = False
        self._last_tick = 0.0
        self._mmcss_handle = None
        self.priority_boosted = False

    # ---- lifecycle (audio thread) --------------------------------------
    @Slot()
    def start(self):
        if self._started:
            return
        self._started = True
        try:
            self._mmcss_handle = _raise_current_thread_priority()
            self.priority_boosted = True
        except Exception:
            self._mmcss_handle = None
        try:
            self.player = QMediaPlayer()
            self._bufout = QAudioBufferOutput()
            self._bufout.audioBufferReceived.connect(self._on_buffer)
            self.player.setAudioBufferOutput(self._bufout)
            self.player.playbackStateChanged.connect(self._relay_state)
            self.player.positionChanged.connect(self._relay_position)
            self.player.durationChanged.connect(self._relay_duration)
            self.player.mediaStatusChanged.connect(self._relay_status)
            self.player.errorOccurred.connect(self._relay_error)
            self._timer = QTimer(self)
            self._timer.setTimerType(Qt.TimerType.PreciseTimer)
            self._timer.setInterval(_FEED_INTERVAL_MS)
            self._timer.timeout.connect(self._feed)
            self._timer.start()
        except Exception:
            pass

    def _relay_position(self, ms):
        self.positionChanged.emit(int(ms))

    def _relay_duration(self, ms):
        self.durationChanged.emit(int(ms))

    def _relay_state(self, state):
        self._on_state(state)
        self.playbackStateChanged.emit(state)

    def _relay_status(self, status):
        self.mediaStatusChanged.emit(status)

    def _relay_error(self, err, msg):
        self.errorOccurred.emit(err, str(msg))

    @Slot()
    def shutdown_core(self):
        if self._timer is not None:
            try:
                self._timer.stop()
            except Exception:
                pass
        self._queue.clear()
        sink = self._sink
        self._sink = None
        self._io = None
        if sink is not None:
            try:
                sink.stop()
                sink.deleteLater()
            except Exception:
                pass
        try:
            if self.player is not None:
                self.player.stop()
        except Exception:
            pass
        self._snapshot_ms = 0.0
        self._active = False
        self._started = False
        try:
            _restore_current_thread_priority(self._mmcss_handle)
        except Exception:
            pass
        self._mmcss_handle = None
        self.priority_boosted = False

    # ---- command slots (audio thread) ----------------------------------
    @Slot(object)
    def _cmd_source(self, url):
        if self.player is None:
            return
        try:
            self.player.setSource(QUrl(url))
        except Exception:
            pass

    @Slot()
    def _cmd_play(self):
        if self.player is not None:
            try:
                self.player.play()
            except Exception:
                pass

    @Slot()
    def _cmd_pause(self):
        if self.player is not None:
            try:
                self.player.pause()
            except Exception:
                pass

    @Slot()
    def _cmd_stop(self):
        if self.player is not None:
            try:
                self.player.stop()
            except Exception:
                pass

    @Slot(int)
    def _cmd_position(self, ms):
        if self.player is not None:
            try:
                self.player.setPosition(int(ms))
            except Exception:
                pass

    @Slot(float)
    def _cmd_volume(self, volume):
        self._volume = max(0.0, min(1.0, float(volume)))
        self._sync_gain()

    @Slot(bool)
    def _cmd_muted(self, muted):
        self._muted = bool(muted)
        self._sync_gain()

    @Slot(object)
    def _cmd_eq(self, gains):
        self._gains = clamp_gains(gains)
        if self._sr > 0:
            self._filt_target = self._design(self._gains, self._sr)
            self._filt_dirty = True

    @Slot()
    def _cmd_flush(self):
        self.flush()

    def _sync_gain(self):
        self._target_gain = 0.0 if self._muted else volume_gain(self._volume)

    @staticmethod
    def _design(gains, sr):
        h = design_eq_filter(gains, sr)
        return np.fft.rfft(h, n=_EQ_N).astype(np.complex64)

    def flush(self):
        """Drop queued audio and DSP history (call on seek / track change)."""
        self._queue.clear()
        if self._ch:
            self._pending = np.zeros((0, self._ch), dtype=np.float32)
            self._prev_hop = np.zeros((_EQ_HOP, self._ch), dtype=np.float32)
        self._cur_gain = self._target_gain
        if self._filt_target is not None:
            self._filt = self._filt_target.copy()
            self._filt_dirty = False
        sink = self._sink
        if sink is not None:
            try:
                sink.reset()
                st = self.player.playbackState() if self.player is not None else None
                self._paused = (st == QMediaPlayer.PlaybackState.PausedState)
                if st == QMediaPlayer.PlaybackState.PlayingState:
                    self._io = sink.start()
                else:
                    self._io = None
            except Exception:
                self._io = None
        self._update_snapshot()

    def _update_snapshot(self):
        sink = self._sink
        if self._out_bytes_per_sec <= 0:
            self._snapshot_ms = 0.0
            self._active = False
            return
        queued = len(self._queue)
        in_sink = 0
        active = False
        if sink is not None:
            try:
                in_sink = max(0, sink.bufferSize() - sink.bytesFree())
                active = (sink.state() == QtAudio.State.ActiveState)
            except Exception:
                in_sink = 0
        self._snapshot_ms = (queued + in_sink) * 1000.0 / self._out_bytes_per_sec
        self._active = bool(active)

    # ---- stream setup --------------------------------------------------
    def _setup_stream(self, fmt):
        self._sink_teardown()
        self._sr = int(fmt.sampleRate())
        self._ch = max(1, int(fmt.channelCount()))
        self._sf_name = _fmt_name(fmt)
        if self._sf_name not in _SF_ENUM:
            self._sig = None
            return
        self._sig = (self._sr, self._ch, self._sf_name)
        self._filt_target = self._design(self._gains, self._sr)
        self._filt = self._filt_target.copy()
        self._filt_dirty = False
        self._prev_hop = np.zeros((_EQ_HOP, self._ch), dtype=np.float32)
        self._pending = np.zeros((0, self._ch), dtype=np.float32)
        self._cur_gain = self._target_gain
        self._queue.clear()
        self._open_sink(fmt)

    def _sink_teardown(self):
        sink = self._sink
        self._sink = None
        self._io = None
        if sink is not None:
            try:
                sink.stop()
                sink.deleteLater()
            except Exception:
                pass

    @staticmethod
    def _supports(dev, sr, ch, sf):
        f = QAudioFormat()
        f.setSampleRate(int(sr))
        f.setChannelCount(int(ch))
        f.setSampleFormat(_SF_ENUM[sf])
        return dev.isFormatSupported(f)

    def _pick_output(self, dev, fmt):
        src_sr, src_ch, src_sf = int(fmt.sampleRate()), max(1, int(fmt.channelCount())), _fmt_name(fmt)
        if src_sf in _SF_ENUM and self._supports(dev, src_sr, src_ch, src_sf):
            return src_sr, src_ch, src_sf
        for sf in ("Int16", "Float"):
            for ch in (src_ch, 2, 1):
                if self._supports(dev, src_sr, ch, sf):
                    return src_sr, max(1, min(2, ch)), sf
        try:
            pf = dev.preferredFormat()
            psr, pch, psf = int(pf.sampleRate()), max(1, int(pf.channelCount())), _fmt_name(pf)
        except Exception:
            psr, pch, psf = 48000, 2, "Int16"
        if psf not in _SF_ENUM:
            psf = "Int16"
        pch = max(1, min(2, pch))
        if psr > 0 and self._supports(dev, psr, pch, psf):
            return psr, pch, psf
        for sr in (48000, 44100):
            for ch in (2, 1):
                if self._supports(dev, sr, ch, "Int16"):
                    return sr, ch, "Int16"
        return src_sr, src_ch, "Int16"

    def _open_sink(self, fmt):
        try:
            dev = QMediaDevices.defaultAudioOutput()
        except Exception:
            dev = None
        if dev is None or dev.isNull():
            return
        out_sr, out_ch, out_sf = self._pick_output(dev, fmt)
        if out_sf not in _SF_ENUM:
            return
        self._out_sr, self._out_ch, self._out_sf_name = out_sr, out_ch, out_sf
        self._out_bps = {"Int16": 2, "Int32": 4, "Float": 4, "UInt8": 1}[out_sf]
        self._out_block = max(1, self._out_bps * out_ch)
        self._out_bytes_per_sec = max(1, out_sr * self._out_block)
        qfmt = QAudioFormat()
        qfmt.setSampleRate(out_sr)
        qfmt.setChannelCount(out_ch)
        qfmt.setSampleFormat(_SF_ENUM[out_sf])
        try:
            sink = QAudioSink(dev, qfmt, self)
            frames = max(2048, int(out_sr * _SINK_BUFFER_S))
            sink.setBufferSize(frames * self._out_block)
            self._sink = sink
            self._io = sink.start()
        except Exception:
            self._sink = None
            self._io = None
        self._update_snapshot()

    def _on_state(self, state):
        if state == QMediaPlayer.PlaybackState.PausedState:
            self._paused = True
        else:
            self._paused = False
        sink = self._sink
        if sink is None:
            self._update_snapshot()
            return
        try:
            if state == QMediaPlayer.PlaybackState.PausedState:
                if sink.state() == QtAudio.State.ActiveState:
                    sink.suspend()
            elif state == QMediaPlayer.PlaybackState.PlayingState:
                st = sink.state()
                if st == QtAudio.State.SuspendedState:
                    sink.resume()
                elif st == QtAudio.State.StoppedState or self._io is None:
                    self._io = sink.start()
                self._feed()
            elif state == QMediaPlayer.PlaybackState.StoppedState:
                sink.reset()
                self._io = None
        except Exception:
            pass
        self._update_snapshot()

    # ---- processing ----------------------------------------------------
    def _on_buffer(self, buf):
        try:
            fmt = buf.format()
            sig = (int(fmt.sampleRate()), max(1, int(fmt.channelCount())), _fmt_name(fmt))
        except Exception:
            return
        if sig[0] <= 0 or sig[2] not in _SF_ENUM:
            return
        if sig != self._sig:
            self._setup_stream(fmt)
        if self._sig is None:
            return
        self.buffers_received += 1
        raw = bytes(buf.data())
        frames = _decode(raw, self._sf_name, self._ch)
        if frames is None or frames.shape[0] == 0:
            return
        out = self._process(frames)
        if out.shape[0]:
            out = self._convert_out(out)
            if out.shape[0]:
                self._queue.extend(_encode(out, self._out_sf_name))
                max_bytes = int(self._out_bytes_per_sec * _MAX_QUEUE_S)
                if len(self._queue) > max_bytes:
                    drop = len(self._queue) - max_bytes
                    drop -= drop % self._out_block
                    if drop > 0:
                        del self._queue[:drop]
        self._feed()
        self._update_snapshot()

    def _process(self, frames):
        hop_n = _EQ_HOP
        nfft = _EQ_N
        pending = self._pending
        if pending.shape[0]:
            buf = np.concatenate((pending, frames), axis=0)
        else:
            buf = frames
        total = buf.shape[0]
        idx = 0
        parts = []
        while total - idx >= hop_n:
            hop = buf[idx:idx + hop_n]
            idx += hop_n
            frame = np.empty((nfft, self._ch), dtype=np.float32)
            frame[:hop_n] = self._prev_hop
            frame[hop_n:] = hop
            self._prev_hop = hop.copy()

            if self._filt_dirty:
                self._filt += (self._filt_target - self._filt) * 0.75
                if float(np.max(np.abs(self._filt_target - self._filt))) < 2e-3:
                    self._filt = self._filt_target.copy()
                    self._filt_dirty = False
            if abs(self._cur_gain - self._target_gain) > 1e-6:
                self._cur_gain += (self._target_gain - self._cur_gain) * 0.7
                if abs(self._target_gain - self._cur_gain) < 2e-4:
                    self._cur_gain = self._target_gain

            spec = np.fft.rfft(frame, axis=0)
            spec *= self._filt[:, None]
            y = np.fft.irfft(spec, n=nfft, axis=0)
            out = y[hop_n:].astype(np.float32, copy=False)
            out *= self._cur_gain
            parts.append(_soft_limit(out))

        self._pending = buf[idx:].copy() if idx < total else np.zeros((0, self._ch), dtype=np.float32)
        if not parts:
            return np.zeros((0, self._ch), dtype=np.float32)
        if len(parts) == 1:
            return parts[0]
        return np.concatenate(parts, axis=0)

    def _convert_out(self, frames):
        """Adapt channel count / sample rate when the sink needs another format."""
        ch = self._out_ch
        if frames.shape[1] != ch:
            if ch == 1:
                frames = frames.mean(axis=1, keepdims=True)
            elif frames.shape[1] == 1:
                frames = np.repeat(frames, ch, axis=1)
            else:
                frames = frames[:, :ch]
        if self._out_sr and self._out_sr != self._sr and frames.shape[0] > 1:
            n = frames.shape[0]
            step = self._sr / float(self._out_sr)
            count = max(1, int(n / step))
            pos = np.arange(count, dtype=np.float64) * step
            pos = pos[pos < n - 1]
            if pos.size == 0:
                return np.zeros((0, ch), dtype=np.float32)
            x = np.arange(n, dtype=np.float64)
            frames = np.stack([np.interp(pos, x, frames[:, c]) for c in range(ch)], axis=1)
        return np.ascontiguousarray(frames, dtype=np.float32)

    def _feed(self):
        try:
            if not self._paused:
                io = self._io
                sink = self._sink
                if io is not None and sink is not None and self._queue:
                    free = sink.bytesFree()
                    if free > 0:
                        n = min(int(free), len(self._queue))
                        n -= n % self._out_block
                        if n > 0:
                            chunk = bytes(self._queue[:n])
                            del self._queue[:n]
                            written = io.write(chunk)
                            if written < n:
                                self._queue[0:0] = chunk[max(0, written):]
            now = time.monotonic()
            if self.player is not None and now - self._last_tick >= _POS_TICK_S:
                self._last_tick = now
                try:
                    self.positionTick.emit(int(max(0, self.player.position())))
                except Exception:
                    pass
        except Exception:
            pass
        finally:
            self._update_snapshot()


class _PlayerProxy(QObject):
    """Thread-safe stand-in for QMediaPlayer; every call is queued to the audio thread."""

    positionChanged = Signal(int)
    durationChanged = Signal(int)
    playbackStateChanged = Signal(object)
    mediaStatusChanged = Signal(object)
    errorOccurred = Signal(object, str)

    _cmdSource = Signal(object)
    _cmdPlay = Signal()
    _cmdPause = Signal()
    _cmdStop = Signal()
    _cmdPosition = Signal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self._state = QMediaPlayer.PlaybackState.StoppedState
        self._status = QMediaPlayer.MediaStatus.NoMedia
        self._position = 0
        self._duration = 0
        self._source = QUrl()
        self._error = QMediaPlayer.Error.NoError
        self._error_str = ""

    # ---- QMediaPlayer-like API -----------------------------------------
    def setSource(self, url):
        if not isinstance(url, QUrl):
            url = QUrl(url)
        self._source = QUrl(url)
        self._cmdSource.emit(self._source)

    def source(self):
        return QUrl(self._source)

    def play(self):
        self._cmdPlay.emit()

    def pause(self):
        self._cmdPause.emit()

    def stop(self):
        self._cmdStop.emit()

    def setPosition(self, ms):
        self._cmdPosition.emit(int(ms))

    def position(self):
        return int(self._position)

    def duration(self):
        return int(self._duration)

    def playbackState(self):
        return self._state

    def mediaStatus(self):
        return self._status

    def error(self):
        return self._error

    def errorString(self):
        return self._error_str

    # ---- slots fed by the audio thread (queued into the GUI thread) ----
    @Slot(int)
    def _on_position(self, ms):
        self._position = int(ms)
        self.positionChanged.emit(int(ms))

    @Slot(int)
    def _on_position_tick(self, ms):
        self._position = int(ms)

    @Slot(int)
    def _on_duration(self, ms):
        self._duration = int(ms)
        self.durationChanged.emit(int(ms))

    @Slot(object)
    def _on_state(self, state):
        self._state = state
        self.playbackStateChanged.emit(state)

    @Slot(object)
    def _on_status(self, status):
        self._status = status
        self.mediaStatusChanged.emit(status)

    @Slot(object, str)
    def _on_error(self, err, msg):
        self._error = err
        self._error_str = str(msg)
        self.errorOccurred.emit(err, str(msg))


class AudioEngine(QObject):
    """GUI-thread facade: audio runs on its own thread so UI stalls never glitch playback."""

    _cmdVolume = Signal(float)
    _cmdMuted = Signal(bool)
    _cmdEq = Signal(object)
    _cmdFlush = Signal()

    def __init__(self, parent=None):
        super().__init__(parent)
        # Let the audio/Qt worker threads take the GIL quickly during heavy UI work.
        try:
            if sys.getswitchinterval() > 0.0005:
                sys.setswitchinterval(0.0005)
        except Exception:
            pass
        self._core = _AudioCore()
        self._thread = QThread(self)
        self._thread.setObjectName("LumenAudio")
        self._core.moveToThread(self._thread)
        self._thread.started.connect(self._core.start)

        self.player = _PlayerProxy(self)
        self.player._cmdSource.connect(self._core._cmd_source)
        self.player._cmdPlay.connect(self._core._cmd_play)
        self.player._cmdPause.connect(self._core._cmd_pause)
        self.player._cmdStop.connect(self._core._cmd_stop)
        self.player._cmdPosition.connect(self._core._cmd_position)

        self._cmdVolume.connect(self._core._cmd_volume)
        self._cmdMuted.connect(self._core._cmd_muted)
        self._cmdEq.connect(self._core._cmd_eq)
        self._cmdFlush.connect(self._core._cmd_flush)

        self._core.positionChanged.connect(self.player._on_position)
        self._core.positionTick.connect(self.player._on_position_tick)
        self._core.durationChanged.connect(self.player._on_duration)
        self._core.playbackStateChanged.connect(self.player._on_state)
        self._core.mediaStatusChanged.connect(self.player._on_status)
        self._core.errorOccurred.connect(self.player._on_error)

        self._thread.start()

    # ---- controls (non-blocking, delivered to the audio thread) --------
    def set_volume(self, volume):
        self._cmdVolume.emit(float(volume))

    def set_muted(self, muted):
        self._cmdMuted.emit(bool(muted))

    def set_eq(self, gains):
        self._cmdEq.emit(list(gains or []))

    def flush(self):
        self._cmdFlush.emit()

    # ---- snapshots (safe to read from the GUI thread) ------------------
    def __getattr__(self, name):
        core = self.__dict__.get("_core")
        if core is not None and hasattr(core, name):
            return getattr(core, name)
        raise AttributeError(name)

    @property
    def buffers_received(self):
        return int(self._core.buffers_received)

    def buffered_ms(self):
        """Audio decoded/buffered but not heard yet (keeps lyrics in sync)."""
        return float(self._core._snapshot_ms)

    def output_active(self):
        return bool(self._core._active)

    def shutdown(self):
        th = getattr(self, "_thread", None)
        core = getattr(self, "_core", None)
        if th is None:
            return
        if th.isRunning():
            try:
                QMetaObject.invokeMethod(core, "shutdown_core", Qt.BlockingQueuedConnection)
            except Exception:
                pass
            th.quit()
            th.wait(2500)
