"""Living background: gradient + cover-fitted photos + opacity veil + frosted blur for glass."""

import os
from collections import OrderedDict

from PySide6.QtCore import QEasingCurve, QObject, QPointF, QRectF, QTimer, Qt, QVariantAnimation, Signal
from PySide6.QtGui import (QColor, QImage, QImageReader, QLinearGradient, QPainter, QPixmap,
                           QRadialGradient)
from PySide6.QtWidgets import QGraphicsBlurEffect, QGraphicsPixmapItem, QGraphicsScene

from . import theme as _theme

SLIDE_MS = 45000
FADE_MS = 620


def load_photo(path, max_side=2560):
    reader = QImageReader(path)
    reader.setAutoTransform(True)
    size = reader.size()
    if size.isValid() and max(size.width(), size.height()) > max_side:
        reader.setScaledSize(size.scaled(max_side, max_side, Qt.KeepAspectRatio))
    img = reader.read()
    if img.isNull():
        pm = QPixmap(path)
        return None if pm.isNull() else pm
    return QPixmap.fromImage(img)


def _blur_image(img, radius):
    w, h = img.width(), img.height()
    pad = int(radius * 2) + 2
    scene = QGraphicsScene()
    scene.setSceneRect(-pad, -pad, w + 2 * pad, h + 2 * pad)
    item = QGraphicsPixmapItem(QPixmap.fromImage(img))
    eff = QGraphicsBlurEffect()
    eff.setBlurRadius(radius)
    eff.setBlurHints(QGraphicsBlurEffect.QualityHint)
    item.setGraphicsEffect(eff)
    scene.addItem(item)
    out = QImage(w + 2 * pad, h + 2 * pad, QImage.Format_ARGB32_Premultiplied)
    out.fill(Qt.transparent)
    p = QPainter(out)
    p.setRenderHint(QPainter.Antialiasing, True)
    p.setRenderHint(QPainter.SmoothPixmapTransform, True)
    scene.render(p, QRectF(0, 0, w + 2 * pad, h + 2 * pad), QRectF(-pad, -pad, w + 2 * pad, h + 2 * pad))
    p.end()
    return QPixmap.fromImage(out.copy(pad, pad, w, h))


def _scaled(color, k):
    c = QColor(color)
    c.setAlpha(max(0, min(255, int(c.alpha() * k))))
    return c


class Backdrop(QObject):
    changed = Signal()
    indexChanged = Signal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.photos = []
        self.index = -1
        self.opacity = 0.88
        self.theme_name = "dark"
        self._cur_path = None
        self._prev_path = None
        self._blend = 1.0
        self._size = (0, 0)
        self._dpr = 1.0
        self._raw = QPixmap()
        self._blur = QPixmap()
        self._photo_cache = OrderedDict()
        self._cover_cache = OrderedDict()
        self._base_cache = OrderedDict()
        self._anim = None
        self._timer = QTimer(self)
        self._timer.setInterval(SLIDE_MS)
        self._timer.timeout.connect(self._auto_next)
        self._refresh_timer = QTimer(self)
        self._refresh_timer.setSingleShot(True)
        self._refresh_timer.setInterval(16)
        self._refresh_timer.timeout.connect(self._refresh)

    # ---- configuration -------------------------------------------------
    def _schedule_refresh(self, delay=16):
        if self._size[0] <= 0 or self._size[1] <= 0:
            return
        self._refresh_timer.start(int(delay))

    def set_theme(self, name):
        if name == self.theme_name:
            return
        self.theme_name = name
        self._refresh()

    def set_opacity(self, value):
        value = max(0.0, min(1.0, float(value)))
        if abs(value - self.opacity) < 1e-4:
            return
        self.opacity = value
        self._schedule_refresh(16)

    def set_photos(self, photos, index=0, animate=False):
        self.photos = list(photos)
        if not self.photos:
            self.index = -1
            self._restart_timer()
            self._transition_to(None, animate)
            return
        index = max(0, min(len(self.photos) - 1, index))
        self.index = index
        self._restart_timer()
        self._transition_to(self.photos[index], animate)

    def set_index(self, index, animate=True):
        if not self.photos:
            return
        index = index % len(self.photos)
        if index == self.index and (self._anim is None or self._blend >= 1.0):
            return
        self.index = index
        self._restart_timer()
        self._transition_to(self.photos[index], animate)
        self.indexChanged.emit(self.index)

    def _auto_next(self):
        if len(self.photos) > 1:
            self.set_index((self.index + 1) % len(self.photos), animate=True)

    def _restart_timer(self):
        if len(self.photos) > 1:
            self._timer.start()
        else:
            self._timer.stop()

    # ---- transitions ---------------------------------------------------
    def _transition_to(self, new_path, animate):
        old_path = self._cur_path
        if new_path == old_path and self._blend >= 1.0 and self._anim is None:
            self._refresh()
            return
        if self._anim is not None:
            self._anim.stop()
            self._anim = None
        if self._prev_path is not None and self._blend < 1.0:
            # mid-fade target is the honest starting point
            old_path = self._cur_path
        if not animate:
            self._prev_path = None
            self._cur_path = new_path
            self._blend = 1.0
            self._refresh()
            return
        self._prev_path = old_path
        self._cur_path = new_path
        self._blend = 0.0
        anim = QVariantAnimation(self)
        anim.setStartValue(0.0)
        anim.setEndValue(1.0)
        anim.setDuration(FADE_MS)
        anim.setEasingCurve(QEasingCurve.OutCubic)
        anim.valueChanged.connect(self._on_fade)
        anim.finished.connect(self._on_fade_done)
        self._anim = anim
        anim.start()

    def _on_fade(self, value):
        self._blend = float(value)
        self._schedule_refresh(20)

    def _on_fade_done(self):
        self._refresh_timer.stop()
        self._blend = 1.0
        self._prev_path = None
        self._anim = None
        self._refresh()

    # ---- assets --------------------------------------------------------
    def _photo(self, path):
        pm = self._photo_cache.get(path)
        if pm is None:
            pm = load_photo(path)
            if pm is None:
                return None
            self._photo_cache[path] = pm
            while len(self._photo_cache) > 6:
                self._photo_cache.popitem(last=False)
        return pm

    def _cover(self, path, pw, ph):
        key = (path, pw, ph)
        hit = self._cover_cache.get(key)
        if hit is not None:
            self._cover_cache.move_to_end(key)
            return hit
        src = self._photo(path)
        if src is None:
            return None
        scaled = src.scaled(pw, ph, Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
        x = max(0, (scaled.width() - pw) // 2)
        y = max(0, (scaled.height() - ph) // 2)
        cover = scaled.copy(x, y, pw, ph)
        self._cover_cache[key] = cover
        while len(self._cover_cache) > 8:
            self._cover_cache.popitem(last=False)
        return cover

    def _base(self, w, h, dpr):
        key = (self.theme_name, w, h, round(dpr, 3))
        hit = self._base_cache.get(key)
        if hit is not None:
            return hit
        pw, ph = max(1, int(round(w * dpr))), max(1, int(round(h * dpr)))
        pm = QPixmap(pw, ph)
        pm.setDevicePixelRatio(dpr)
        p = QPainter(pm)
        p.setRenderHint(QPainter.Antialiasing, True)
        W, H = float(w), float(h)
        if self.theme_name == "dark":
            g = QLinearGradient(0, 0, W, H)
            g.setColorAt(0.0, QColor(9, 13, 33))
            g.setColorAt(0.52, QColor(16, 22, 54))
            g.setColorAt(1.0, QColor(38, 17, 52))
            p.fillRect(QRectF(0, 0, W, H), g)
            self._glow(p, W * 0.20, H * 0.14, W * 0.58, QColor(72, 106, 255, 132), W, H)
            self._glow(p, W * 0.86, H * 0.84, W * 0.56, QColor(233, 68, 150, 104), W, H)
            self._glow(p, W * 0.58, H * 0.42, W * 0.42, QColor(126, 92, 255, 74), W, H)
            self._glow(p, W * 0.06, H * 0.95, W * 0.38, QColor(40, 190, 200, 46), W, H)
        else:
            g = QLinearGradient(0, 0, W, H)
            g.setColorAt(0.0, QColor(232, 240, 252))
            g.setColorAt(0.5, QColor(244, 236, 247))
            g.setColorAt(1.0, QColor(233, 232, 251))
            p.fillRect(QRectF(0, 0, W, H), g)
            self._glow(p, W * 0.18, H * 0.12, W * 0.62, QColor(126, 168, 255, 140), W, H)
            self._glow(p, W * 0.86, H * 0.84, W * 0.58, QColor(255, 158, 200, 126), W, H)
            self._glow(p, W * 0.56, H * 0.44, W * 0.44, QColor(188, 168, 255, 100), W, H)
        p.end()
        self._base_cache[key] = pm
        while len(self._base_cache) > 5:
            self._base_cache.popitem(last=False)
        return pm

    @staticmethod
    def _glow(p, cx, cy, rad, color, W, H):
        rg = QRadialGradient(QPointF(cx, cy), rad)
        c0 = QColor(color)
        c1 = QColor(color)
        c1.setAlpha(0)
        rg.setColorAt(0.0, c0)
        rg.setColorAt(1.0, c1)
        p.fillRect(QRectF(0, 0, W, H), rg)

    # ---- rendering -----------------------------------------------------
    @property
    def raw(self):
        return self._raw

    @property
    def blur(self):
        return self._blur

    def refresh(self):
        self._refresh()

    def _refresh(self):
        w, h = self._size
        if w <= 0 or h <= 0:
            return
        self.render(w, h, self._dpr)
        self.changed.emit()

    def render(self, w, h, dpr):
        w, h = max(1, int(w)), max(1, int(h))
        dpr = max(1.0, float(dpr))
        self._size = (w, h)
        self._dpr = dpr
        pw, ph = max(1, int(round(w * dpr))), max(1, int(round(h * dpr)))
        raw = QPixmap(pw, ph)
        raw.setDevicePixelRatio(dpr)
        p = QPainter(raw)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        p.drawPixmap(0, 0, self._base(w, h, dpr))

        op = self.opacity
        a_prev = op * (1.0 - self._blend) if self._prev_path else 0.0
        a_cur = op * self._blend if self._cur_path else 0.0
        if a_prev > 0.003:
            cover = self._cover(self._prev_path, pw, ph)
            if cover is not None:
                p.setOpacity(a_prev)
                p.drawPixmap(QRectF(0, 0, w, h), cover, QRectF(cover.rect()))
        if a_cur > 0.003:
            cover = self._cover(self._cur_path, pw, ph)
            if cover is not None:
                p.setOpacity(a_cur)
                p.drawPixmap(QRectF(0, 0, w, h), cover, QRectF(cover.rect()))
        p.setOpacity(1.0)

        veil_k = max(a_prev, a_cur)
        if veil_k > 0.003:
            t = _theme.current()
            g = QLinearGradient(0, 0, 0, float(h))
            g.setColorAt(0.0, _scaled(t.veil_top, veil_k))
            g.setColorAt(1.0, _scaled(t.veil_bot, veil_k))
            p.fillRect(QRectF(0, 0, w, h), g)

        # gentle vignette for depth
        vg = QRadialGradient(QPointF(w * 0.5, h * 0.45), max(w, h) * 0.75)
        edge = QColor(0, 0, 0, 34 if self.theme_name == "dark" else 8)
        vg.setColorAt(0.58, QColor(0, 0, 0, 0))
        vg.setColorAt(1.0, edge)
        p.fillRect(QRectF(0, 0, w, h), vg)
        p.end()

        sw = max(8, int(round(w / 4.5)))
        sh = max(8, int(round(h / 4.5)))
        small = raw.toImage().scaled(sw, sh, Qt.IgnoreAspectRatio, Qt.SmoothTransformation)
        self._raw = raw
        self._blur = _blur_image(small, 5.0)
