"""Track metadata, embedded/folder cover art, lyrics, and persistent state."""

import base64
import codecs
import difflib
import json
import os
import queue
import re
import shutil
import threading
import unicodedata
import uuid
from collections import OrderedDict
from dataclasses import dataclass, field
from pathlib import Path

from PySide6.QtCore import QCoreApplication, QObject, Qt, Signal, Slot
from PySide6.QtGui import QImage, QImageReader, QPixmap

AUDIO_EXTS = {".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".aiff", ".aif"}
IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"}
COVER_NAMES = ("cover", "folder", "front", "album", "albumart", "artwork")
DEFAULT_OPACITY = 0.88


@dataclass
class Track:
    path: str
    title: str
    artist: str = ""
    album: str = ""
    duration: float = 0.0

    @property
    def kind(self):
        ext = os.path.splitext(self.path)[1].lstrip(".").upper()
        return ext or "AUDIO"

    @property
    def display_artist(self):
        return self.artist or "Artista desconhecido"


def _first(value):
    if value is None:
        return ""
    if isinstance(value, (list, tuple)):
        parts = [str(x).strip() for x in value if str(x).strip()]
        return ", ".join(parts)
    return str(value).strip()


def read_track(path):
    p = Path(path)
    ext = p.suffix.lower()
    title = artist = album = ""
    duration = 0.0
    try:
        if ext == ".mp3":
            from mutagen.mp3 import MP3
            m = MP3(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("TIT2"))
                artist = _first(m.tags.get("TPE1"))
                album = _first(m.tags.get("TALB"))
        elif ext == ".flac":
            from mutagen.flac import FLAC
            m = FLAC(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("title"))
                artist = _first(m.tags.get("artist"))
                album = _first(m.tags.get("album"))
        elif ext in (".m4a", ".aac", ".mp4"):
            from mutagen.mp4 import MP4
            m = MP4(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("\xa9nam"))
                artist = _first(m.tags.get("\xa9ART"))
                album = _first(m.tags.get("\xa9alb"))
        elif ext == ".ogg":
            from mutagen.oggvorbis import OggVorbis
            m = OggVorbis(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("title"))
                artist = _first(m.tags.get("artist"))
                album = _first(m.tags.get("album"))
        elif ext == ".opus":
            from mutagen.oggopus import OggOpus
            m = OggOpus(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("title"))
                artist = _first(m.tags.get("artist"))
                album = _first(m.tags.get("album"))
        elif ext == ".wav":
            from mutagen.wave import WAVE
            m = WAVE(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("TIT2"))
                artist = _first(m.tags.get("TPE1"))
                album = _first(m.tags.get("TALB"))
        elif ext in (".aiff", ".aif"):
            from mutagen.aiff import AIFF
            m = AIFF(p)
            duration = float(m.info.length)
            if m.tags is not None:
                title = _first(m.tags.get("TIT2"))
                artist = _first(m.tags.get("TPE1"))
                album = _first(m.tags.get("TALB"))
    except Exception:
        pass
    if not title:
        title = p.stem
    return Track(path=str(p), title=title.strip() or p.stem, artist=artist, album=album, duration=duration)


_cover_cache = OrderedDict()
_thumb_cache = OrderedDict()

SORT_MODES = (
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
)


def _embedded_cover_data(path):
    p = Path(path)
    ext = p.suffix.lower()
    data = None
    try:
        if ext == ".mp3":
            from mutagen.id3 import ID3
            tags = ID3(p)
            apics = tags.getall("APIC")
            if apics:
                data = apics[0].data
        elif ext == ".wav":
            from mutagen.wave import WAVE
            tags = WAVE(p).tags
            apics = tags.getall("APIC") if tags is not None else []
            if apics:
                data = apics[0].data
        elif ext in (".aiff", ".aif"):
            from mutagen.aiff import AIFF
            tags = AIFF(p).tags
            apics = tags.getall("APIC") if tags is not None else []
            if apics:
                data = apics[0].data
        elif ext == ".flac":
            from mutagen.flac import FLAC
            m = FLAC(p)
            if m.pictures:
                data = m.pictures[0].data
        elif ext in (".m4a", ".aac", ".mp4"):
            from mutagen.mp4 import MP4
            m = MP4(p)
            covers = m.tags.get("covr") if m.tags is not None else None
            if covers:
                data = bytes(covers[0])
        elif ext in (".ogg", ".opus"):
            if ext == ".ogg":
                from mutagen.oggvorbis import OggVorbis as _Ogg
            else:
                from mutagen.oggopus import OggOpus as _Ogg
            from mutagen.flac import Picture
            m = _Ogg(p)
            blocks = m.tags.get("metadata_block_picture") if m.tags is not None else None
            if blocks:
                data = Picture(base64.b64decode(blocks[0])).data
            elif m.tags is not None and m.tags.get("coverart"):
                data = base64.b64decode(m.tags.get("coverart")[0])
    except Exception:
        data = None
    return data


def _decode_cover_image(path):
    """Decode embedded/folder cover art into a QImage (safe off the GUI thread)."""
    try:
        data = _embedded_cover_data(path)
    except Exception:
        data = None
    if data:
        img = QImage()
        try:
            if img.loadFromData(data) and not img.isNull():
                return img
        except Exception:
            pass
    folder = Path(path).parent
    try:
        candidates = sorted(os.listdir(folder))
    except OSError:
        candidates = []
    for name in candidates:
        stem, ext = os.path.splitext(name)
        if ext.lower() in IMAGE_EXTS and stem.lower().replace(" ", "") in COVER_NAMES:
            try:
                reader = QImageReader(os.path.join(folder, name))
                reader.setAutoTransform(True)
                img = reader.read()
                if not img.isNull():
                    return img
            except Exception:
                continue
    return None


def cover_for(path):
    key = os.path.normcase(os.path.abspath(path))
    if key in _cover_cache:
        hit = _cover_cache[key]
        _cover_cache.move_to_end(key)
        return hit
    img = _decode_cover_image(path)
    pm = QPixmap.fromImage(img) if img is not None and not img.isNull() else None
    _cover_cache[key] = pm
    while len(_cover_cache) > 80:
        _cover_cache.popitem(last=False)
    return pm


def _thumb_key(path, size=128):
    return (os.path.normcase(os.path.abspath(path)), int(size))


def peek_thumb(path, size=128):
    """Return a cached thumbnail QPixmap (or None) without doing any I/O."""
    key = _thumb_key(path, size)
    if key in _thumb_cache:
        hit = _thumb_cache[key]
        _thumb_cache.move_to_end(key)
        return hit
    return None


def thumb_ready(path, size=128):
    """True once the thumbnail lookup finished (including 'no cover')."""
    return _thumb_key(path, size) in _thumb_cache


def thumb_for(path, size=112):
    """Return a cached thumbnail QPixmap (or None) for list rows (synchronous)."""
    key = _thumb_key(path, size)
    if key in _thumb_cache:
        hit = _thumb_cache[key]
        _thumb_cache.move_to_end(key)
        return hit
    pm = cover_for(path)
    thumb = None
    if pm is not None and not pm.isNull():
        thumb = pm.scaled(int(size), int(size), Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
    _thumb_cache[key] = thumb
    while len(_thumb_cache) > 500:
        _thumb_cache.popitem(last=False)
    return thumb


# ---- asynchronous thumbnail loader (keeps cover I/O off the GUI/audio path)
_thumb_queue = queue.Queue()
_thumb_pending = set()
_thumb_lock = threading.Lock()
_thumb_thread = None
_thumb_bus = None


class _ThumbBus(QObject):
    # emitted from the worker thread, delivered queued on the GUI thread
    _loaded = Signal(str, int, object)
    # emitted on the GUI thread after the cache was updated
    ready = Signal(str, int)

    def __init__(self):
        super().__init__()
        self._loaded.connect(self._on_loaded)

    @Slot(str, int, object)
    def _on_loaded(self, path_key, size, image):
        key = (str(path_key), int(size))
        pm = None
        try:
            if image is not None and not image.isNull():
                pm = QPixmap.fromImage(image)
        except Exception:
            pm = None
        _thumb_cache[key] = pm
        _thumb_cache.move_to_end(key)
        while len(_thumb_cache) > 500:
            _thumb_cache.popitem(last=False)
        with _thumb_lock:
            _thumb_pending.discard(key)
        self.ready.emit(str(path_key), int(size))


def thumb_bus():
    global _thumb_bus
    if _thumb_bus is None:
        _thumb_bus = _ThumbBus()
        app = QCoreApplication.instance()
        if app is not None and _thumb_bus.thread() is not app.thread():
            _thumb_bus.moveToThread(app.thread())
    return _thumb_bus


def _thumb_worker():
    while True:
        path_key, size, full_path = _thumb_queue.get()
        img = None
        try:
            img = _decode_cover_image(full_path)
            if img is not None and not img.isNull():
                img = img.scaled(int(size), int(size), Qt.KeepAspectRatioByExpanding,
                                 Qt.SmoothTransformation)
        except Exception:
            img = None
        try:
            bus = _thumb_bus
            if bus is not None:
                bus._loaded.emit(str(path_key), int(size), img)
        except Exception:
            pass


def request_thumb(path, size=128):
    """Queue an asynchronous thumbnail load; the GUI is notified via thumb_bus().ready."""
    global _thumb_thread
    bus = thumb_bus()
    key = _thumb_key(path, size)
    with _thumb_lock:
        if key in _thumb_cache or key in _thumb_pending:
            return bus
        _thumb_pending.add(key)
        _thumb_queue.put((key[0], int(size), os.path.abspath(path)))
    if _thumb_thread is None or not _thumb_thread.is_alive():
        _thumb_thread = threading.Thread(target=_thumb_worker, name="FedraThumbs", daemon=True)
        _thumb_thread.start()
    return bus


# --------------------------------------------------------------------------
# lyrics (.lrc next to the audio file)
# --------------------------------------------------------------------------

_LRC_TIME_RE = re.compile(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]")
_LRC_WORD_RE = re.compile(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>")
_LRC_META_RE = re.compile(r"^\[([A-Za-z#]+):([^\]]*)\]\s*$")
_LRC_META_KEYS = {"ti", "ar", "al", "au", "by", "offset", "length", "re", "ve",
                  "tool", "encoding", "id3", "la", "editedby", "language"}


@dataclass
class Lyrics:
    synced: bool
    lines: list = field(default_factory=list)  # synced: [(seconds, text)] sorted
    plain: str = ""
    meta: dict = field(default_factory=dict)


def _decode_lyrics(raw):
    if raw.startswith(codecs.BOM_UTF8):
        return raw.decode("utf-8-sig", errors="replace")
    if raw[:2] in (codecs.BOM_UTF16_LE, codecs.BOM_UTF16_BE):
        try:
            return raw.decode("utf-16")
        except Exception:
            pass
    for enc in ("utf-8-sig", "cp1252", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    return raw.decode("latin-1", errors="replace")


def parse_lrc(text):
    """Parse LRC content. Returns Lyrics or None when there is nothing to show."""
    meta = {}
    timed = []
    plain = []
    for raw_line in (text or "").splitlines():
        line = raw_line.replace("\ufeff", "").strip()
        if not line:
            plain.append("")
            continue
        m = _LRC_META_RE.match(line)
        if m and m.group(1).lower() in _LRC_META_KEYS:
            key = m.group(1).lower()
            if key not in meta:
                meta[key] = m.group(2).strip()
            continue
        stamps = list(_LRC_TIME_RE.finditer(line))
        if stamps:
            body = _LRC_TIME_RE.sub("", line)
            body = _LRC_WORD_RE.sub("", body).strip()
            for st in stamps:
                minutes = int(st.group(1))
                seconds = int(st.group(2))
                frac = st.group(3)
                if not frac:
                    sub = 0.0
                elif len(frac) == 1:
                    sub = int(frac) / 10.0
                elif len(frac) == 2:
                    sub = int(frac) / 100.0
                else:
                    sub = int(frac) / 1000.0
                timed.append((minutes * 60 + seconds + sub, body))
        else:
            plain.append(line)
    try:
        offset = float(str(meta.get("offset", "0")).replace("+", "").strip() or "0") / 1000.0
    except Exception:
        offset = 0.0
    if timed:
        lines = [(max(0.0, t - offset), body) for t, body in timed]
        lines.sort(key=lambda x: x[0])
        return Lyrics(synced=True, lines=lines, plain="", meta=meta)
    plain_text = "\n".join(plain).strip("\n").rstrip()
    if not plain_text.strip():
        return None
    return Lyrics(synced=False, lines=[], plain=plain_text, meta=meta)


def read_lrc(path):
    try:
        raw = Path(path).read_bytes()
    except OSError:
        return None
    try:
        return parse_lrc(_decode_lyrics(raw))
    except Exception:
        return None


# Names of .lrc files rarely match the audio file name exactly (downloads add
# suffixes such as "_private", "(MP3_160K)", "(Official Music Video)" or use
# full-width / mathematical unicode letters). Normalize both sides and keep a
# per-folder index with a conservative fuzzy fallback.
_LRC_BRACKET_RE = re.compile(r"[\(\[\{][^\)\]\}]*[\)\]\}]")
_LRC_NOISE_TOKENS = frozenset({
    "official", "oficial", "video", "music", "lyrics", "lyric", "audio",
    "visualizer", "legendado", "legenda", "traducao", "traducoes", "portugues",
    "portuguesa", "portugueses", "clipe", "hd", "4k", "8k", "remaster",
    "remastered", "slowed", "reverb", "premiere", "estreia", "copyright",
    "gratis", "free", "mp3", "160k", "128k", "320k", "tiktok", "edit", "edicao",
    "shorts", "vertical", "full", "song",
})
_LRC_BRACKET_FILLER = _LRC_NOISE_TOKENS | frozenset({
    "em", "no", "na", "de", "do", "da", "e", "en", "the", "a", "o", "with", "com",
})
_FUZZY_RATIO = 0.92
_FUZZY_CONTAINMENT = 0.85
_FUZZY_MIN_RATIO = 0.72
_FUZZY_MIN_TOKENS = 3
_FUZZY_MAX_PAIRS = 400000


def _strip_noise_brackets(s):
    def repl(m):
        inner = m.group(0)[1:-1]
        toks = re.findall(r"[a-z0-9]+", inner)
        if not toks:
            return " "
        if any(t in _LRC_NOISE_TOKENS for t in toks):
            return " "
        if all(t in _LRC_BRACKET_FILLER for t in toks):
            return " "
        return m.group(0)

    prev = None
    while prev != s:
        prev = s
        s = _LRC_BRACKET_RE.sub(repl, s)
    return s


def normalize_song_name(name):
    """Normalize a track/lyrics file stem so equivalent names collide."""
    s = unicodedata.normalize("NFKD", str(name or ""))
    s = "".join(ch for ch in s if not unicodedata.combining(ch)).casefold()
    s = s.replace("_private", " ").replace("_ign", " ")
    s = _strip_noise_brackets(s)
    s = re.sub(r"\bmp3[_\s-]*\d+k?\b", " ", s)
    s = re.sub(r"^\s*\d{1,2}\s*[-._)\]]\s+", " ", s)
    s = re.sub(r"\b(?:feat|ft|featuring)\b\.?\s+.*$", " ", s)
    s = re.sub(r"\bno\.?\s*\d+\b", " ", s)
    s = re.sub(r"[^0-9a-z]+", " ", s)
    toks = [t for t in s.split() if t not in _LRC_NOISE_TOKENS]
    out = []
    for t in toks:
        if not out or out[-1] != t:
            out.append(t)
    return " ".join(out)


def _token_containment(a, b):
    ta, tb = set(a.split()), set(b.split())
    if not ta or not tb:
        return 0.0, 0
    small, big = (ta, tb) if len(ta) <= len(tb) else (tb, ta)
    return len(small & big) / float(len(small)), len(small)


class _LyricsFolder:
    """Cached listing + normalized matching tables for one directory."""

    def __init__(self, folder):
        self.folder = folder
        self.mtime = None
        self.by_key = {}
        self.stem_map = {}
        self.fuzzy = {}
        self._built = False

    def refresh_if_needed(self):
        try:
            mtime = os.stat(self.folder).st_mtime_ns
        except OSError:
            mtime = None
        if not self._built or mtime != self.mtime:
            self._build(mtime)

    def _build(self, mtime):
        self.mtime = mtime
        self.by_key = {}
        self.stem_map = {}
        self.fuzzy = {}
        self._built = True
        try:
            names = sorted(os.listdir(self.folder))
        except OSError:
            return
        audio_keys = set()
        lrc_entries = []
        for name in names:
            low = name.lower()
            stem, ext = os.path.splitext(name)
            if ext.lower() == ".lrc":
                key = normalize_song_name(stem)
                path = os.path.join(self.folder, name)
                lrc_entries.append((key, stem.casefold(), path))
                self.stem_map[stem.casefold()] = path
                self.by_key.setdefault(key, []).append(path)
            elif ext.lower() in AUDIO_EXTS:
                audio_keys.add(normalize_song_name(stem))
        unmatched_audio = [k for k in audio_keys if k and k not in self.by_key]
        unmatched_lrc = [k for k in self.by_key if k and k not in audio_keys]
        if (not unmatched_audio or not unmatched_lrc
                or len(unmatched_audio) * len(unmatched_lrc) > _FUZZY_MAX_PAIRS):
            return
        pairs = []
        for mk in unmatched_audio:
            for lk in unmatched_lrc:
                ratio = difflib.SequenceMatcher(None, mk, lk).ratio()
                ct, nmin = _token_containment(mk, lk)
                if nmin < 2:
                    continue
                strong = (nmin >= _FUZZY_MIN_TOKENS and ratio >= _FUZZY_RATIO)
                near = (nmin == 2 and ratio >= 0.95)
                if strong or near or (nmin >= _FUZZY_MIN_TOKENS and ct >= _FUZZY_CONTAINMENT
                                      and ratio >= _FUZZY_MIN_RATIO):
                    pairs.append((ratio + ct, ratio, mk, lk))
        pairs.sort(reverse=True)
        used_audio = set()
        used_lrc = set()
        for _score, _ratio, mk, lk in pairs:
            if mk in used_audio or lk in used_lrc:
                continue
            used_audio.add(mk)
            used_lrc.add(lk)
            self.fuzzy[mk] = self.by_key[lk][0]

    def find(self, audio_path):
        self.refresh_if_needed()
        stem = os.path.splitext(os.path.basename(audio_path))[0]
        direct = self.stem_map.get(stem.casefold())
        if direct is not None:
            return direct
        key = normalize_song_name(stem)
        if not key:
            return None
        paths = self.by_key.get(key)
        if paths:
            return paths[0]
        return self.fuzzy.get(key)


_LYRICS_FOLDERS = {}
_lyrics_cache = OrderedDict()


def _read_lrc_cached(path):
    try:
        st = os.stat(path)
        key = (path, st.st_mtime_ns, st.st_size)
    except OSError:
        return None
    hit = _lyrics_cache.get(key)
    if hit is not None:
        _lyrics_cache.move_to_end(key)
        return hit[0]
    lyrics = read_lrc(path)
    _lyrics_cache[key] = (lyrics,)
    while len(_lyrics_cache) > 48:
        _lyrics_cache.popitem(last=False)
    return lyrics


def lyrics_for(audio_path):
    """Find the matching `.lrc` for an audio file in its folder (robust matching)."""
    try:
        folder = os.path.abspath(os.path.dirname(audio_path))
    except Exception:
        return None
    if not os.path.isdir(folder):
        return None
    idx = _LYRICS_FOLDERS.get(folder)
    if idx is None:
        idx = _LyricsFolder(folder)
        _LYRICS_FOLDERS[folder] = idx
        while len(_LYRICS_FOLDERS) > 12:
            _LYRICS_FOLDERS.pop(next(iter(_LYRICS_FOLDERS)))
    try:
        path = idx.find(audio_path)
    except Exception:
        path = None
    if not path:
        return None
    return _read_lrc_cached(path)


class Store:
    def __init__(self):
        base = os.environ.get("APPDATA") or str(Path.home())
        self.base = Path(base)
        self.dir = self.base / "FedraMusic"
        self.backgrounds_dir = self.dir / "backgrounds"
        self.legacy_state_path = self.base / "Lumen" / "state.json"
        self.dir.mkdir(parents=True, exist_ok=True)
        self.state_path = self.dir / "state.json"

    def defaults(self):
        from .theme import DEFAULT_ACCENT
        return {
            "tracks": [],
            "favorites": [],
            "playlists": [],
            "recent": [],
            "volume": 0.8,
            "muted": False,
            "shuffle": False,
            "repeat": "off",
            "theme": "dark",
            "last_track": None,
            "size": [1320, 780],
            "volume_v2": True,
            "eq_preset": "flat",
            "eq_gains": [0.0, 0.0, 0.0, 0.0, 0.0],
            "close_to_tray": True,
            "tray_hint_shown": False,
            "accent_color": DEFAULT_ACCENT,
            "sort_mode": "added",
            "list_scale": 1.0,
            "sidebar_width": 410,
            "show_lyrics": True,
            "play_counts": {},
            "bg_photo": "",
            "bg_opacity": 0.55,
            "surface_opacity": 0.80,
        }

    # ---- background photo files ---------------------------------------
    def background_path(self, name):
        if not name:
            return ""
        base = os.path.basename(str(name))
        if not base:
            return ""
        cand = self.backgrounds_dir / base
        return str(cand) if cand.is_file() else ""

    def import_background(self, src_path):
        """Copy an image into the app data folder and return its stored name."""
        ext = os.path.splitext(str(src_path))[1].lower()
        if ext not in IMAGE_EXTS:
            ext = ".png"
        self.backgrounds_dir.mkdir(parents=True, exist_ok=True)
        name = f"bg_{uuid.uuid4().hex[:12]}{ext}"
        dst = self.backgrounds_dir / name
        shutil.copyfile(str(src_path), str(dst))
        return name

    def remove_background(self, name):
        if not name:
            return
        base = os.path.basename(str(name))
        if not base:
            return
        try:
            (self.backgrounds_dir / base).unlink()
        except OSError:
            pass

    def load(self):
        from .audio import (EQ_PRESET_GAINS, EQ_PRESET_KEYS, clamp_gains, legacy_volume_to_new)
        from .theme import DEFAULT_ACCENT, normalize_accent
        data = self.defaults()
        raw = {}
        source_path = self.state_path if self.state_path.exists() else self.legacy_state_path
        migrating = (source_path == self.legacy_state_path and source_path.exists())
        try:
            if source_path.exists():
                loaded = json.loads(source_path.read_text(encoding="utf-8"))
                if isinstance(loaded, dict):
                    raw = loaded
                    for k in data:
                        if k in raw:
                            data[k] = raw[k]
        except Exception:
            raw = {}
        if migrating:
            # Start Fedra Music with the monochrome identity unless the user picks a color later
            data["accent_color"] = DEFAULT_ACCENT
            data["size"] = [1320, 780]
            data["sidebar_width"] = max(360, int(raw.get("sidebar_width", 410) or 410))
            data["list_scale"] = 1.0
            try:
                photos = raw.get("photos") or []
                idx = int(raw.get("photo_index", 0) or 0)
                if isinstance(photos, list) and photos and 0 <= idx < len(photos):
                    src = photos[idx]
                    if not os.path.isabs(str(src)):
                        src = self.base / "Lumen" / "backgrounds" / str(src)
                    if os.path.isfile(str(src)):
                        data["bg_photo"] = self.import_background(str(src))
                        try:
                            data["bg_opacity"] = max(0.0, min(1.0, float(raw.get("opacity", 0.55))))
                        except Exception:
                            data["bg_opacity"] = 0.55
            except Exception:
                pass

        tracks = []
        seen = set()
        for p in data.get("tracks") or []:
            try:
                if os.path.isfile(p):
                    nk = os.path.normcase(os.path.abspath(p))
                    if nk not in seen:
                        seen.add(nk)
                        tracks.append(p)
            except Exception:
                pass
        data["tracks"] = tracks

        favs = []
        fav_seen = set()
        for p in data.get("favorites") or []:
            try:
                nk = os.path.normcase(os.path.abspath(p))
                if nk in seen and nk not in fav_seen:
                    fav_seen.add(nk)
                    favs.append(p)
            except Exception:
                pass
        data["favorites"] = favs

        playlists = []
        for pl in data.get("playlists") or []:
            if not isinstance(pl, dict):
                continue
            name = str(pl.get("name") or "").strip()
            if not name:
                continue
            pid = str(pl.get("id") or uuid.uuid4().hex[:10])
            pl_tracks = []
            pl_seen = set()
            for p in pl.get("tracks") or []:
                try:
                    nk = os.path.normcase(os.path.abspath(p))
                    if nk in seen and nk not in pl_seen:
                        pl_seen.add(nk)
                        pl_tracks.append(p)
                except Exception:
                    pass
            playlists.append({"id": pid, "name": name, "tracks": pl_tracks})
        data["playlists"] = playlists

        recent = []
        rec_seen = set()
        for p in data.get("recent") or []:
            try:
                nk = os.path.normcase(os.path.abspath(p))
                if nk in seen and nk not in rec_seen:
                    rec_seen.add(nk)
                    recent.append(p)
            except Exception:
                pass
        data["recent"] = recent[:100]

        try:
            data["volume"] = max(0.0, min(1.0, float(data.get("volume", 0.8))))
        except Exception:
            data["volume"] = 0.8
        if data.get("theme") not in ("dark", "light"):
            data["theme"] = "dark"
        if data.get("repeat") not in ("off", "all", "one"):
            data["repeat"] = "off"
        data["shuffle"] = bool(data.get("shuffle"))
        data["muted"] = bool(data.get("muted"))
        data["close_to_tray"] = bool(data.get("close_to_tray", True))
        data["tray_hint_shown"] = bool(data.get("tray_hint_shown", False))
        data["show_lyrics"] = bool(data.get("show_lyrics", True))
        accent = normalize_accent(data.get("accent_color", DEFAULT_ACCENT))
        # The old violet was the v2.0 default, never chosen explicitly; move it to monochrome.
        if accent.upper() == "#8E72F2":
            accent = DEFAULT_ACCENT
        data["accent_color"] = accent
        if data.get("sort_mode") not in SORT_MODES:
            data["sort_mode"] = "added"
        try:
            data["list_scale"] = max(0.85, min(1.60, float(data.get("list_scale", 1.0))))
        except Exception:
            data["list_scale"] = 1.0
        try:
            data["sidebar_width"] = max(300, min(720, int(data.get("sidebar_width", 410))))
        except Exception:
            data["sidebar_width"] = 410

        # Play counts (most/least played sorting)
        counts = {}
        raw_counts = data.get("play_counts")
        if isinstance(raw_counts, dict):
            for key, val in raw_counts.items():
                if not isinstance(key, str) or not key:
                    continue
                try:
                    n = int(val)
                except Exception:
                    continue
                if n > 0:
                    counts[key] = min(n, 1000000000)
                if len(counts) >= 10000:
                    break
        data["play_counts"] = counts

        # Background photo + glass opacities
        photo_name = str(data.get("bg_photo") or "").strip()
        if photo_name:
            photo_name = os.path.basename(photo_name)
            if not (self.backgrounds_dir / photo_name).is_file():
                photo_name = ""
        data["bg_photo"] = photo_name
        try:
            data["bg_opacity"] = max(0.0, min(1.0, float(data.get("bg_opacity", 0.55))))
        except Exception:
            data["bg_opacity"] = 0.55
        try:
            data["surface_opacity"] = max(0.0, min(1.0, float(data.get("surface_opacity", 0.80))))
        except Exception:
            data["surface_opacity"] = 0.80

        if raw and not raw.get("volume_v2"):
            data["volume"] = legacy_volume_to_new(data["volume"])
        data["volume_v2"] = True

        preset = data.get("eq_preset")
        if preset not in EQ_PRESET_KEYS:
            preset = "flat"
        if preset == "custom":
            gains = clamp_gains(data.get("eq_gains"))
        else:
            gains = list(EQ_PRESET_GAINS[preset])
        data["eq_preset"] = preset
        data["eq_gains"] = gains
        return data

    def save(self, data):
        try:
            tmp = self.state_path.with_suffix(".tmp")
            tmp.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")
            os.replace(tmp, self.state_path)
        except Exception:
            pass
