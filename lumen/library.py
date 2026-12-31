"""Track metadata, embedded/folder cover art, lyrics, and persistent state."""

import base64
import codecs
import json
import os
import re
import shutil
import uuid
from collections import OrderedDict
from dataclasses import dataclass, field
from pathlib import Path

from PySide6.QtGui import QImage, QPixmap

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


def cover_for(path):
    key = os.path.normcase(os.path.abspath(path))
    hit = _cover_cache.get(key)
    if hit is not None:
        _cover_cache.move_to_end(key)
        return hit
    pm = None
    data = _embedded_cover_data(path)
    if data:
        img = QImage()
        if img.loadFromData(data):
            pm = QPixmap.fromImage(img)
    if pm is None:
        folder = Path(path).parent
        try:
            candidates = sorted(os.listdir(folder))
        except OSError:
            candidates = []
        for name in candidates:
            stem, ext = os.path.splitext(name)
            if ext.lower() in IMAGE_EXTS and stem.lower().replace(" ", "") in COVER_NAMES:
                cand = QPixmap(os.path.join(folder, name))
                if not cand.isNull():
                    pm = cand
                    break
    _cover_cache[key] = pm
    while len(_cover_cache) > 80:
        _cover_cache.popitem(last=False)
    return pm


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


def lyrics_for(audio_path):
    """Find `<audio name>.lrc` (case-insensitive) in the audio file's folder."""
    try:
        folder = os.path.dirname(audio_path)
        stem = os.path.splitext(os.path.basename(audio_path))[0]
        target = (stem + ".lrc").casefold()
        for name in os.listdir(folder):
            if name.casefold() == target:
                return read_lrc(os.path.join(folder, name))
    except OSError:
        return None
    return None


class Store:
    def __init__(self):
        base = os.environ.get("APPDATA") or str(Path.home())
        self.dir = Path(base) / "Lumen"
        self.photos_dir = self.dir / "backgrounds"
        self.dir.mkdir(parents=True, exist_ok=True)
        self.photos_dir.mkdir(parents=True, exist_ok=True)
        self.state_path = self.dir / "state.json"

    def defaults(self):
        return {
            "tracks": [],
            "volume": 0.8,
            "muted": False,
            "shuffle": False,
            "repeat": "off",
            "theme": "dark",
            "photos": [],
            "photo_index": 0,
            "opacity": DEFAULT_OPACITY,
            "last_track": None,
            "size": [1180, 740],
            "fx": 2,
            "volume_v2": True,
            "eq_preset": "flat",
            "eq_gains": [0.0, 0.0, 0.0, 0.0, 0.0],
            "close_to_tray": True,
            "tray_hint_shown": False,
        }

    def load(self):
        from .audio import (EQ_PRESET_GAINS, EQ_PRESET_KEYS, clamp_gains, legacy_volume_to_new)
        data = self.defaults()
        raw = {}
        try:
            if self.state_path.exists():
                loaded = json.loads(self.state_path.read_text(encoding="utf-8"))
                if isinstance(loaded, dict):
                    raw = loaded
                    for k in data:
                        if k in raw:
                            data[k] = raw[k]
        except Exception:
            raw = {}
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
        photos = []
        for p in data.get("photos") or []:
            try:
                if os.path.isfile(p):
                    photos.append(p)
            except Exception:
                pass
        data["photos"] = photos
        if not photos:
            data["photo_index"] = 0
        else:
            try:
                data["photo_index"] = int(data.get("photo_index", 0)) % len(photos)
            except Exception:
                data["photo_index"] = 0
        try:
            data["opacity"] = max(0.0, min(1.0, float(data.get("opacity", DEFAULT_OPACITY))))
        except Exception:
            data["opacity"] = DEFAULT_OPACITY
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

        # one-time migrations from 1.0.x state files
        if raw:
            if not raw.get("volume_v2"):
                data["volume"] = legacy_volume_to_new(data["volume"])
            try:
                fx = int(raw.get("fx", 1))
            except Exception:
                fx = 1
            if fx < 2:
                data["opacity"] = max(data["opacity"], 0.86)
        data["volume_v2"] = True
        data["fx"] = 2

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

    def add_photo(self, src):
        src_path = Path(src)
        ext = src_path.suffix.lower()
        if ext not in IMAGE_EXTS:
            ext = ".png"
        dest = self.photos_dir / ("bg_" + uuid.uuid4().hex[:12] + ext)
        try:
            shutil.copyfile(src_path, dest)
            return str(dest)
        except Exception:
            return None

    def remove_photo(self, stored_path):
        try:
            p = Path(stored_path)
            if p.exists() and p.resolve().parent == self.photos_dir.resolve():
                p.unlink()
        except Exception:
            pass
