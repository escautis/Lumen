"""Track metadata, embedded/folder cover art, and persistent state."""

import base64
import json
import os
import shutil
import uuid
from collections import OrderedDict
from dataclasses import dataclass
from pathlib import Path

from PySide6.QtGui import QImage, QPixmap

AUDIO_EXTS = {".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".aiff", ".aif"}
IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"}
COVER_NAMES = ("cover", "folder", "front", "album", "albumart", "artwork")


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
            "opacity": 0.55,
            "last_track": None,
            "size": [1180, 740],
        }

    def load(self):
        data = self.defaults()
        try:
            if self.state_path.exists():
                raw = json.loads(self.state_path.read_text(encoding="utf-8"))
                if isinstance(raw, dict):
                    for k in data:
                        if k in raw:
                            data[k] = raw[k]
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
            data["opacity"] = max(0.0, min(1.0, float(data.get("opacity", 0.55))))
        except Exception:
            data["opacity"] = 0.55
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
