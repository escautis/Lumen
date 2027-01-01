"""Fedra Music UI widgets: monochrome liquid-glass panels, crisp vector icons."""

import bisect
import html
import math
import os

from PySide6.QtCore import (QEasingCurve, QPoint, QPointF, QRectF, QSize, Qt,
                            QVariantAnimation, Signal)
from PySide6.QtGui import (QBrush, QColor, QFontMetricsF, QLinearGradient, QPainter,
                           QPainterPath, QPen, QPixmap)
from PySide6.QtWidgets import (QColorDialog, QFrame, QGridLayout, QHBoxLayout, QLabel, QLineEdit,
                               QMenu, QScrollArea, QSizePolicy, QVBoxLayout, QWidget)

from . import theme as _theme
from .audio import (EQ_BAND_LABELS, EQ_MAX_DB, EQ_MIN_DB, EQ_PRESET_GAINS, EQ_PRESETS,
                    clamp_gains)
from .backdrop import backdrop
from .icons import paint_icon
from .library import peek_thumb, request_thumb, thumb_bus, thumb_ready

_DEFAULT_COVER = None


def set_default_cover(pixmap):
    global _DEFAULT_COVER
    _DEFAULT_COVER = pixmap if (pixmap is not None and not pixmap.isNull()) else None


def default_cover():
    return _DEFAULT_COVER


def rgba(color):
    c = QColor(color)
    return f"rgba({c.red()},{c.green()},{c.blue()},{c.alpha()})"


def color_alpha(color, alpha):
    c = QColor(color)
    c.setAlpha(max(0, min(255, int(round(alpha)))))
    return c


def paint_glass_panel(p, widget, rect, radius, t, *, alt=False, border=True, hover=False,
                      accent=False, mul=1.0, glass=True, base_color=None, border_color=None,
                      shadow=False):
    """Paint a monochrome liquid-glass surface.

    When a background photo is active the frosted photo under the panel is drawn
    first, then a translucent gradient tint, a soft top sheen and a hairline border.
    """
    r = QRectF(rect)
    radius = float(radius)
    path = QPainterPath()
    path.addRoundedRect(r, radius, radius)
    alpha = max(0.0, min(1.0, backdrop.surface_opacity() * float(mul)))

    if shadow and alpha > 0.05:
        for i, (spread, av) in enumerate(((6.0, 20), (3.0, 26), (1.0, 32))):
            sp = QColor(0, 0, 0, int(av * alpha))
            p.setPen(Qt.NoPen)
            p.setBrush(sp)
            p.drawRoundedRect(r.adjusted(-spread * 0.5, -spread * 0.25 + 1.5, spread * 0.5,
                                         spread * 0.9 + 1.5), radius + spread * 0.5, radius + spread * 0.5)

    if glass:
        backdrop.paint_glass(p, widget, r, path, t, t.surface, alpha)

    base = QColor(base_color) if base_color is not None else QColor(t.surface_alt if alt else t.surface)
    if hover:
        lift = QColor(255, 255, 255) if t.dark else QColor(0, 0, 0)
        base = _theme.mix(base, lift, 0.07 if t.dark else 0.035)

    if alpha > 0.002:
        top_src = _theme.mix(base, QColor(255, 255, 255), 0.11 if t.dark else 0.0)
        bot_src = _theme.mix(base, QColor(0, 0, 0), 0.07 if t.dark else 0.028)
        a = int(round(255.0 * alpha))
        grad = QLinearGradient(r.left(), r.top(), r.left(), r.bottom())
        grad.setColorAt(0.0, color_alpha(top_src, min(255, a + (10 if t.dark else 0))))
        grad.setColorAt(0.55, color_alpha(base, a))
        grad.setColorAt(1.0, color_alpha(bot_src, a))
        p.setPen(Qt.NoPen)
        p.setBrush(QBrush(grad))
        p.drawPath(path)
        if glass and alpha > 0.04:
            p.save()
            p.setClipPath(path)
            hs = min(30.0, max(8.0, r.height() * 0.42))
            sheen = QLinearGradient(0.0, r.top(), 0.0, r.top() + hs)
            sheen.setColorAt(0.0, QColor(255, 255, 255, 34 if t.dark else 170))
            sheen.setColorAt(0.35, QColor(255, 255, 255, 12 if t.dark else 62))
            sheen.setColorAt(1.0, QColor(255, 255, 255, 0))
            p.fillRect(QRectF(r.left(), r.top(), r.width(), hs), sheen)
            p.restore()

    if border and (alpha > 0.002 or border_color is not None or accent or hover):
        if border_color is not None:
            bc = QColor(border_color)
        elif accent:
            bc = color_alpha(t.accent, 128 if t.dark else 118)
        elif hover:
            bc = color_alpha(t.accent, 70 if t.dark else 58)
        else:
            bc = color_alpha(t.border, 225 if t.dark else 235)
        p.setPen(QPen(bc, 1.0))
        p.setBrush(Qt.NoBrush)
        p.drawPath(path)
    return path


def _scroll_qss(t):
    return (
        "QScrollArea[scrollable='true']{background:transparent;border:none;}"
        "QScrollArea[scrollable='true'] > QWidget > QWidget{background:transparent;}"
        "QScrollBar:vertical{background:transparent;width:6px;margin:2px 0 2px 0;}"
        f"QScrollBar::handle:vertical{{background:{rgba(t.scroll_thumb)};min-height:28px;border-radius:3px;}}"
        f"QScrollBar::handle:vertical:hover{{background:{rgba(t.scroll_hover)};}}"
        "QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical{height:0;}"
        "QScrollBar::add-page:vertical,QScrollBar::sub-page:vertical{background:transparent;}"
        "QScrollBar:horizontal{background:transparent;height:6px;margin:0 2px 0 2px;}"
        f"QScrollBar::handle:horizontal{{background:{rgba(t.scroll_thumb)};min-width:28px;border-radius:3px;}}"
        f"QScrollBar::handle:horizontal:hover{{background:{rgba(t.scroll_hover)};}}"
        "QScrollBar::add-line:horizontal,QScrollBar::sub-line:horizontal{width:0;}"
        "QScrollBar::add-page:horizontal,QScrollBar::sub-page:horizontal{background:transparent;}"
    )


def apply_theme(root):
    t = _theme.current()
    qss = (
        f"QLabel{{background:transparent;color:{rgba(t.text)};}}"
        f"QLabel[role='text2']{{color:{rgba(t.text2)};}}"
        f"QLabel[role='text3']{{color:{rgba(t.text3)};}}"
        f"QLabel[role='accent']{{color:{rgba(t.accent)};}}"
        f"QLabel[role='badge']{{color:{rgba(t.text2)};background:{rgba(t.surface_alt)};"
        f"border:1px solid {rgba(t.border)};border-radius:5px;padding:2px 6px;}}"
        f"QToolTip{{background:{t.menu_bg};color:{rgba(t.text)};"
        f"border:1px solid {rgba(t.border_strong)};padding:5px 9px;border-radius:6px;}}"
        + _scroll_qss(t)
    )
    root.setStyleSheet(qss)


def styled_menu(parent):
    t = _theme.current()
    menu = QMenu(parent)
    menu.setFont(_theme.font(12.5, _theme.MEDIUM))
    menu.setStyleSheet(
        f"QMenu{{background:{t.menu_bg};color:{rgba(t.text)};border:1px solid {rgba(t.border_strong)};"
        f"border-radius:10px;padding:5px;}}"
        f"QMenu::item{{padding:7px 22px 7px 14px;border-radius:7px;}}"
        f"QMenu::item:selected{{background:{rgba(t.accent)};color:{rgba(t.on_accent)};}}"
        f"QMenu::item:disabled{{color:{rgba(t.text3)};}}"
        f"QMenu::separator{{height:1px;background:{rgba(t.border)};margin:5px 8px;}}"
        f"QMenu::indicator{{width:10px;height:10px;border-radius:5px;}}"
        f"QMenu::indicator:unchecked{{background:transparent;border:1px solid {rgba(t.border_strong)};}}"
        f"QMenu::indicator:checked{{background:{rgba(t.accent)};border:1px solid {rgba(t.accent_hi)};}}"
    )
    return menu


def make_label(text, size, weight=_theme.REGULAR, role="text", spacing=None):
    lbl = QLabel(text)
    lbl.setFont(_theme.font(size, weight, spacing))
    lbl.setProperty("role", role)
    lbl.setAttribute(Qt.WA_TranslucentBackground, True)
    return lbl


def _paint_cover_pixmap(p, pm, rect, radius):
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    p.save()
    p.setClipPath(path)
    try:
        dpr = float(p.device().devicePixelRatioF())
    except Exception:
        dpr = 1.0
    w, h = rect.width(), rect.height()
    scaled = pm.scaled(max(1, int(round(w * dpr))), max(1, int(round(h * dpr))),
                       Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
    scaled.setDevicePixelRatio(dpr)
    sw, sh = scaled.width() / dpr, scaled.height() / dpr
    x = rect.left() - (sw - w) / 2.0
    y = rect.top() - (sh - h) / 2.0
    p.drawPixmap(QPointF(x, y), scaled)
    p.restore()


def _paint_fallback_cover(p, rect, radius, t, big=False):
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    if _DEFAULT_COVER is not None and not _DEFAULT_COVER.isNull():
        p.save()
        p.setClipPath(path)
        p.fillRect(rect, QColor(0, 0, 0))
        _paint_cover_pixmap(p, _DEFAULT_COVER, rect, radius)
        p.restore()
        return
    p.save()
    p.setClipPath(path)
    p.fillRect(rect, QColor(10, 10, 12) if t.dark else QColor(30, 30, 34))
    isz = rect.width() * (0.48 if big else 0.56)
    c = rect.center()
    paint_icon(p, "hat", QRectF(c.x() - isz / 2.0, c.y() - isz / 2.0, isz, isz),
               QColor(232, 232, 236), 1.6)
    p.restore()


# --------------------------------------------------------------------------
# core building blocks
# --------------------------------------------------------------------------

class SurfaceCard(QWidget):
    """Liquid-glass rounded container panel (translucent, frosted, hairline border)."""

    def __init__(self, radius=16, alt=False, border=True, parent=None):
        super().__init__(parent)
        self._radius = float(radius)
        self._alt = bool(alt)
        self._border = bool(border)
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        paint_glass_panel(p, self, r, self._radius, t, alt=self._alt, border=self._border)
        p.end()


class HLine(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setFixedHeight(1)
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        col = color_alpha(t.border, 190 if t.dark else 220)
        p.fillRect(self.rect(), col)
        p.end()


class ElidedLabel(QLabel):
    def __init__(self, text="", size=13, weight=_theme.REGULAR, role="text", parent=None):
        super().__init__(parent)
        self._full = text
        self.setFont(_theme.font(size, weight))
        self.setProperty("role", role)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Preferred)
        self._update()

    def setText(self, text):
        self._full = text or ""
        self._update()

    def text(self):
        return self._full

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self._update()

    def changeEvent(self, event):
        super().changeEvent(event)
        self._update()

    def _update(self):
        fm = QFontMetricsF(self.font())
        w = max(8.0, float(self.width()) - 2.0)
        super().setText(fm.elidedText(self._full, Qt.ElideRight, w))


class IconButton(QWidget):
    clicked = Signal()

    def __init__(self, icon, size=34, icon_size=16, tooltip="", bg=False,
                 radius=8, danger_hover=False, parent=None):
        super().__init__(parent)
        self._icon = icon
        self._icon_size = icon_size
        self._bg = bg
        self._radius = radius
        self._danger_hover = danger_hover
        self._hover = False
        self._down = False
        self._active = False
        self._enabled = True
        self._active_dot = False
        self.setFixedSize(size, size)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)
        if tooltip:
            self.setToolTip(tooltip)

    def set_icon(self, icon):
        if icon != self._icon:
            self._icon = icon
            self.update()

    def set_active(self, on, dot=False):
        on = bool(on)
        dot = bool(dot)
        if on != self._active or dot != self._active_dot:
            self._active = on
            self._active_dot = dot
            self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if self._enabled else Qt.ArrowCursor)
        self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self._down = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and self._enabled:
            self._down = True
            self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            was_down = self._down
            self._down = False
            self.update()
            if was_down and self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        if self._down and self._enabled:
            if self._danger_hover:
                p.setPen(Qt.NoPen)
                p.setBrush(color_alpha(t.danger, 210))
            else:
                c = color_alpha(t.surface_active, 235 if t.dark else 220)
                p.setPen(QPen(color_alpha(t.border_strong, 160), 1.0))
                p.setBrush(c)
            p.drawRoundedRect(r, self._radius, self._radius)
        elif self._hover and self._enabled:
            if self._danger_hover:
                p.setPen(Qt.NoPen)
                p.setBrush(t.danger)
            else:
                c = color_alpha(t.surface_hover, 210 if t.dark else 190)
                p.setPen(QPen(color_alpha(t.border_strong, 110), 1.0))
                p.setBrush(c)
                p.drawRoundedRect(r, self._radius, self._radius)
        elif self._bg:
            g = QLinearGradient(r.topLeft(), r.bottomLeft())
            bg_a = int(round(255 * min(1.0, backdrop.surface_opacity() * 0.85)))
            g.setColorAt(0.0, color_alpha(_theme.mix(t.surface_alt, QColor(255, 255, 255), 0.08 if t.dark else 0.0), bg_a))
            g.setColorAt(1.0, color_alpha(t.surface_alt, bg_a))
            p.setPen(QPen(color_alpha(t.border, 210), 1.0))
            p.setBrush(QBrush(g))
            p.drawRoundedRect(r, self._radius, self._radius)

        if not self._enabled:
            col = QColor(t.text3)
            col.setAlpha(90)
        elif self._hover and self._danger_hover:
            col = QColor(255, 255, 255)
        elif self._active:
            col = QColor(t.accent)
        elif self._hover:
            col = QColor(t.text)
        else:
            col = QColor(t.text2)

        cx, cy = self.width() / 2.0, self.height() / 2.0
        if self._active and self._active_dot:
            cy -= 2.0
        isz = float(self._icon_size)
        paint_icon(p, self._icon, QRectF(cx - isz / 2.0, cy - isz / 2.0, isz, isz), col, 1.75)

        if self._active and self._active_dot:
            p.setPen(Qt.NoPen)
            p.setBrush(t.accent)
            p.drawEllipse(QPointF(self.width() / 2.0, self.height() - 5.0), 2.0, 2.0)
        p.end()


class PillButton(QWidget):
    clicked = Signal()

    def __init__(self, text, icon=None, style="surface", height=34, expand=False, parent=None):
        super().__init__(parent)
        self._text = text
        self._icon = icon
        self._style = style
        self._hover = False
        self._down = False
        self._enabled = True
        self._font = _theme.font(12.5, _theme.DEMI)
        self.setFixedHeight(height)
        fm = QFontMetricsF(self._font)
        w = int(fm.horizontalAdvance(text)) + 26 + (20 if icon else 0)
        if expand:
            self.setMinimumWidth(w)
            self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
        else:
            self.setFixedWidth(w)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)

    def set_text(self, text):
        self._text = text
        self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if self._enabled else Qt.ArrowCursor)
        self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self._down = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and self._enabled:
            self._down = True
            self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            was = self._down
            self._down = False
            self.update()
            if was and self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = max(8.0, r.height() / 2.0)
        if self._style == "primary":
            top = _theme.mix(t.accent, t.accent_hi, 0.72 if (self._hover and self._enabled) else 0.38)
            bot = _theme.mix(t.accent, QColor(0, 0, 0), 0.14 if (self._down and self._enabled) else 0.0)
            if not self._enabled:
                top = color_alpha(top, 90)
                bot = color_alpha(bot, 90)
            grad = QLinearGradient(r.topLeft(), r.bottomLeft())
            grad.setColorAt(0.0, top)
            grad.setColorAt(1.0, bot)
            fg = QColor(t.on_accent)
            if not self._enabled:
                fg.setAlpha(120)
            path = QPainterPath()
            path.addRoundedRect(r, rad, rad)
            p.setPen(Qt.NoPen)
            p.setBrush(QBrush(grad))
            p.drawPath(path)
            if self._enabled:
                p.save()
                p.setClipPath(path)
                sheen = QLinearGradient(0, r.top(), 0, r.top() + r.height() * 0.55)
                sheen.setColorAt(0.0, QColor(255, 255, 255, 62))
                sheen.setColorAt(1.0, QColor(255, 255, 255, 0))
                p.fillRect(r, sheen)
                p.restore()
        elif self._style == "danger":
            bg = color_alpha(t.danger, 46 if not self._hover else 76)
            fg = QColor(t.danger)
            if not self._enabled:
                fg.setAlpha(110)
            p.setPen(QPen(color_alpha(t.danger, 115), 1.0))
            p.setBrush(bg)
            p.drawRoundedRect(r, rad, rad)
        else:
            paint_glass_panel(p, self, r, rad, t, alt=True, hover=(self._hover and self._enabled),
                              border=True, glass=False, mul=0.92 if not self._down else 1.0)
            fg = QColor(t.text if self._hover else t.text2)
            if not self._enabled:
                fg.setAlpha(110)

        fm = QFontMetricsF(self._font)
        tw = fm.horizontalAdvance(self._text)
        iw = 14.0 if self._icon else 0.0
        gap = 7.0 if self._icon else 0.0
        x = (self.width() - (iw + gap + tw)) / 2.0
        if self._icon:
            paint_icon(p, self._icon, QRectF(x, (self.height() - iw) / 2.0, iw, iw), fg, 2.0)
            x += iw + gap
        p.setFont(self._font)
        p.setPen(fg)
        p.drawText(QPointF(x, self.height() / 2.0 + (fm.ascent() - fm.descent()) / 2.0), self._text)
        p.end()


class PlayButton(QWidget):
    """Primary circular Fedra Music play/pause button (shows witch hat when paused, pause bars when playing)."""

    clicked = Signal()

    def __init__(self, size=44, parent=None):
        super().__init__(parent)
        self._playing = False
        self._hover = False
        self._down = False
        self._enabled = True
        self.setFixedSize(size, size)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)
        self.setToolTip("Tocar / Pausar (Espaço)")

    def set_playing(self, playing):
        playing = bool(playing)
        if playing != self._playing:
            self._playing = playing
            self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if self._enabled else Qt.ArrowCursor)
        self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self._down = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and self._enabled:
            self._down = True
            self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            was = self._down
            self._down = False
            self.update()
            if was and self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        pad = 2.0 if self._down else (0.5 if self._hover else 1.5)
        r = QRectF(self.rect()).adjusted(pad, pad, -pad, -pad)
        bg = QColor(t.play_bg)
        if not self._enabled:
            bg.setAlpha(90)
        elif self._hover:
            bg = _theme.mix(bg, t.accent_hi, 0.14)
        p.setPen(Qt.NoPen)
        p.setBrush(bg)
        p.drawEllipse(r)
        fg = QColor(t.play_fg)
        if not self._enabled:
            fg.setAlpha(120)
        icon_name = "pause" if self._playing else "hat"
        isz = r.width() * (0.44 if self._playing else 0.56)
        c = r.center()
        paint_icon(p, icon_name, QRectF(c.x() - isz / 2.0, c.y() - isz / 2.0, isz, isz), fg, 2.0)
        p.end()


class SeekSlider(QWidget):
    """Sleek horizontal glass slider for seek progress, volume and opacities."""

    valueChanged = Signal(float)
    dragStarted = Signal()
    dragEnded = Signal(float)

    def __init__(self, height=20, track_h=4.0, knob_r=5.5, parent=None):
        super().__init__(parent)
        self._value = 0.0
        self._enabled = True
        self._hover = False
        self._drag = False
        self._track_h = float(track_h)
        self._knob_r = float(knob_r)
        self.setFixedHeight(height)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)

    def value(self):
        return self._value

    def set_value(self, v):
        v = max(0.0, min(1.0, float(v)))
        if not self._drag and abs(v - self._value) > 1e-4:
            self._value = v
            self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if self._enabled else Qt.ArrowCursor)
        self.update()

    def _x_to_val(self, x):
        pad = self._knob_r + 2.0
        span = max(1.0, self.width() - pad * 2.0)
        return max(0.0, min(1.0, (x - pad) / span))

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and self._enabled:
            self._drag = True
            self._value = self._x_to_val(event.position().x())
            self.dragStarted.emit()
            self.valueChanged.emit(self._value)
            self.update()

    def mouseMoveEvent(self, event):
        if self._drag and self._enabled:
            self._value = self._x_to_val(event.position().x())
            self.valueChanged.emit(self._value)
            self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton and self._drag:
            self._drag = False
            self._value = self._x_to_val(event.position().x())
            self.valueChanged.emit(self._value)
            self.dragEnded.emit(self._value)
            self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        pad = self._knob_r + 2.0
        cy = self.height() / 2.0
        th = self._track_h
        w = max(1.0, self.width() - pad * 2.0)
        track = QRectF(pad, cy - th / 2.0, w, th)
        p.setPen(Qt.NoPen)
        p.setBrush(t.track_idle)
        p.drawRoundedRect(track, th / 2.0, th / 2.0)
        fw = w * self._value
        if fw > 0.5:
            col = t.accent_hi if (self._hover or self._drag) else t.accent
            if not self._enabled:
                col = QColor(col)
                col.setAlpha(90)
            p.setBrush(col)
            p.drawRoundedRect(QRectF(pad, cy - th / 2.0, fw, th), th / 2.0, th / 2.0)
        if self._enabled:
            kr = self._knob_r + (1.2 if (self._hover or self._drag) else 0.0)
            kx = pad + fw
            p.setBrush(t.accent_hi if self._drag else t.accent)
            p.drawEllipse(QPointF(kx, cy), kr, kr)
            p.setBrush(QColor(255, 255, 255, 220))
            p.drawEllipse(QPointF(kx, cy), kr * 0.42, kr * 0.42)
        p.end()


class SegmentedControl(QWidget):
    changed = Signal(int)

    def __init__(self, labels, width=190, height=32, parent=None):
        super().__init__(parent)
        self._labels = list(labels)
        self._index = 0
        self._hover = -1
        self.setFixedSize(width, height)
        self.setCursor(Qt.PointingHandCursor)
        self.setMouseTracking(True)
        self.setAttribute(Qt.WA_Hover, True)

    def set_index(self, idx):
        idx = max(0, min(len(self._labels) - 1, int(idx)))
        if idx != self._index:
            self._index = idx
            self.update()

    def mouseMoveEvent(self, event):
        seg_w = self.width() / max(1, len(self._labels))
        idx = max(0, min(len(self._labels) - 1, int(event.position().x() // seg_w)))
        if idx != self._hover:
            self._hover = idx
            self.update()

    def leaveEvent(self, event):
        self._hover = -1
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            seg_w = self.width() / max(1, len(self._labels))
            idx = max(0, min(len(self._labels) - 1, int(event.position().x() // seg_w)))
            if idx != self._index:
                self._index = idx
                self.update()
                self.changed.emit(idx)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = r.height() / 2.0
        paint_glass_panel(p, self, r, rad, t, alt=True, border=True, glass=False, mul=0.82)
        n = max(1, len(self._labels))
        sw = (self.width() - 6.0) / n
        f = _theme.font(12, _theme.DEMI)
        p.setFont(f)
        fm = QFontMetricsF(f)
        for i, lbl in enumerate(self._labels):
            sr = QRectF(3.0 + i * sw, 3.0, sw, self.height() - 6.0)
            srad = sr.height() / 2.0
            if i == self._index:
                g = QLinearGradient(sr.topLeft(), sr.bottomLeft())
                g.setColorAt(0.0, _theme.mix(t.accent, t.accent_hi, 0.4))
                g.setColorAt(1.0, t.accent)
                p.setPen(Qt.NoPen)
                p.setBrush(QBrush(g))
                p.drawRoundedRect(sr, srad, srad)
                p.setPen(t.on_accent)
            elif i == self._hover:
                p.setPen(Qt.NoPen)
                p.setBrush(color_alpha(t.surface_hover, 180))
                p.drawRoundedRect(sr, srad, srad)
                p.setPen(t.text)
            else:
                p.setPen(t.text2)
            tw = fm.horizontalAdvance(lbl)
            p.drawText(QPointF(sr.center().x() - tw / 2.0,
                               sr.center().y() + (fm.ascent() - fm.descent()) / 2.0), lbl)
        p.end()


class SearchBox(QWidget):
    textChanged = Signal(str)

    def __init__(self, placeholder="Buscar", parent=None):
        super().__init__(parent)
        self.setFixedHeight(34)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(34, 0, 10, 0)
        lay.setSpacing(4)
        self.edit = QLineEdit()
        self.edit.setPlaceholderText(placeholder)
        self.edit.setFrame(False)
        self.edit.setFont(_theme.font(12.5, _theme.REGULAR))
        self.edit.setClearButtonEnabled(True)
        self.edit.textChanged.connect(self.textChanged)
        lay.addWidget(self.edit)
        self._apply_style()

    def _apply_style(self):
        t = _theme.current()
        self.edit.setStyleSheet(
            f"QLineEdit{{background:transparent;border:none;color:{rgba(t.text)};"
            f"selection-background-color:{rgba(t.accent)};selection-color:{rgba(t.on_accent)};}}"
            f"QLineEdit::placeholder{{color:{rgba(t.text3)};}}"
        )

    def text(self):
        return self.edit.text()

    def setText(self, text):
        self.edit.setText(text)

    def setFocus(self):
        self.edit.setFocus()
        self.edit.selectAll()

    def refresh_theme(self):
        self._apply_style()
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        focused = self.edit.hasFocus()
        rad = r.height() / 2.0
        alpha = max(0.0, min(1.0, backdrop.surface_opacity() * 0.88))
        base = t.input_bg
        top = _theme.mix(base, QColor(255, 255, 255), 0.06 if t.dark else 0.25)
        grad = QLinearGradient(r.left(), r.top(), r.left(), r.bottom())
        grad.setColorAt(0.0, color_alpha(top, int(255 * alpha)))
        grad.setColorAt(1.0, color_alpha(base, int(255 * alpha)))
        p.setBrush(QBrush(grad))
        p.setPen(QPen(color_alpha(t.accent, 130) if focused else color_alpha(t.border, 215), 1.0))
        p.drawRoundedRect(r, rad, rad)
        paint_icon(p, "search", QRectF(12, (self.height() - 14) / 2.0, 14, 14),
                   t.accent if focused else t.text3, 1.8)
        p.end()


# --------------------------------------------------------------------------
# sidebar navigation & resize handle
# --------------------------------------------------------------------------

class NavItem(QWidget):
    clicked = Signal()

    def __init__(self, icon, text, parent=None):
        super().__init__(parent)
        self._icon = icon
        self._text = text
        self._active = False
        self._hover = False
        self._badge = ""
        self.setFixedHeight(38)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)

    def set_active(self, on):
        on = bool(on)
        if on != self._active:
            self._active = on
            self.update()

    def set_badge(self, text):
        s = str(text or "")
        if s != self._badge:
            self._badge = s
            self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 1.5, -0.5, -1.5)
        rad = 11.0
        if self._active:
            base = _theme.mix(t.surface_active, t.accent, 0.10 if t.dark else 0.08)
            paint_glass_panel(p, self, r, rad, t, base_color=base, border=True,
                              glass=False, mul=0.96)
        elif self._hover:
            paint_glass_panel(p, self, r, rad, t, base_color=t.surface_hover, border=False,
                              glass=False, mul=0.62)
        if self._active:
            p.setPen(Qt.NoPen)
            p.setBrush(t.accent)
            p.drawRoundedRect(QRectF(6.0, (self.height() - 15.0) / 2.0, 3.0, 15.0), 1.5, 1.5)
        ic = t.text if (self._active or self._hover) else t.text2
        paint_icon(p, self._icon, QRectF(16, (self.height() - 17) / 2.0, 17, 17), ic, 1.8)
        f = _theme.font(13, _theme.DEMI if self._active else _theme.MEDIUM)
        fm = QFontMetricsF(f)
        p.setFont(f)
        p.setPen(t.text if (self._active or self._hover) else t.text2)
        p.drawText(QPointF(42, self.height() / 2.0 + (fm.ascent() - fm.descent()) / 2.0), self._text)
        if self._badge:
            bf = _theme.font(11, _theme.MEDIUM)
            bfm = QFontMetricsF(bf)
            p.setFont(bf)
            p.setPen(t.text3)
            bw = bfm.horizontalAdvance(self._badge)
            p.drawText(QPointF(self.width() - 12 - bw,
                               self.height() / 2.0 + (bfm.ascent() - bfm.descent()) / 2.0), self._badge)
        p.end()


class ResizeHandle(QWidget):
    dragged = Signal(int)
    dragFinished = Signal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self._hover = False
        self._dragging = False
        self._start_x = 0
        self.setFixedWidth(10)
        self.setCursor(Qt.SizeHorCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setToolTip("Arraste para ajustar a largura da biblioteca")

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._dragging = True
            self._start_x = int(event.globalPosition().x())
            self.update()

    def mouseMoveEvent(self, event):
        if self._dragging:
            gx = int(event.globalPosition().x())
            dx = gx - self._start_x
            if dx:
                self._start_x = gx
                self.dragged.emit(dx)

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton and self._dragging:
            self._dragging = False
            self.update()
            self.dragFinished.emit()

    def paintEvent(self, event):
        if not (self._hover or self._dragging):
            return
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        col = QColor(t.accent_hi if self._dragging else t.border_strong)
        col.setAlpha(210 if self._dragging else 150)
        p.setPen(Qt.NoPen)
        p.setBrush(col)
        h = min(68.0, self.height() * 0.25)
        p.drawRoundedRect(QRectF((self.width() - 3.0) / 2.0, (self.height() - h) / 2.0, 3.0, h), 1.5, 1.5)
        p.end()


# --------------------------------------------------------------------------
# covers
# --------------------------------------------------------------------------

class HeroCover(QWidget):
    """Large square album art centered in the Now Playing panel."""

    def __init__(self, parent=None):
        super().__init__(parent)
        self._cover = None
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Expanding)
        self.setMinimumSize(180, 180)
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def set_cover(self, pm):
        self._cover = pm
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        side = max(10.0, min(self.width(), self.height()))
        x = (self.width() - side) / 2.0
        y = (self.height() - side) / 2.0
        rect = QRectF(x, y, side, side).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = 16.0
        if self._cover is not None and not self._cover.isNull():
            _paint_cover_pixmap(p, self._cover, rect, rad)
        else:
            _paint_fallback_cover(p, rect, rad, t, big=True)
        path = QPainterPath()
        path.addRoundedRect(rect, rad, rad)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(color_alpha(t.border, 220), 1.0))
        p.drawPath(path)
        p.end()


class MiniCover(QWidget):
    def __init__(self, side=50, parent=None):
        super().__init__(parent)
        self._cover = None
        self.setFixedSize(side, side)
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def set_cover(self, pm):
        self._cover = pm
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = 8.0
        if self._cover is not None and not self._cover.isNull():
            _paint_cover_pixmap(p, self._cover, r, rad)
        else:
            _paint_fallback_cover(p, r, rad, t, big=False)
        path = QPainterPath()
        path.addRoundedRect(r, rad, rad)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(color_alpha(t.border, 200), 1.0))
        p.drawPath(path)
        p.end()


# --------------------------------------------------------------------------
# track list rows
# --------------------------------------------------------------------------

class TrackRow(QWidget):
    playRequested = Signal(str)
    favoriteRequested = Signal(str)
    removeRequested = Signal(str)
    addToPlaylistRequested = Signal(str, str)  # path, playlist_id
    newPlaylistWithTrackRequested = Signal(str)

    def __init__(self, track, scale=1.0, active=False, playing=False,
                 favorite=False, playlists=None, in_playlist=False, parent=None):
        super().__init__(parent)
        self.track = track
        self._scale = max(0.85, min(1.60, float(scale)))
        self._active = bool(active)
        self._playing = bool(playing)
        self._favorite = bool(favorite)
        self._playlists = list(playlists or [])
        self._in_playlist = bool(in_playlist)
        self._hover = False
        self._thumb = None
        self._thumb_loaded = False
        self._thumb_key = os.path.normcase(os.path.abspath(track.path))
        self._phase = 0.0
        if thumb_ready(track.path, 128):
            self._thumb = peek_thumb(track.path, 128)
            self._thumb_loaded = True
        else:
            # Load cover art off the GUI thread; paintEvent only reads the cache.
            request_thumb(track.path, 128)
        self.setFixedHeight(max(44, int(round(52 * self._scale))))
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)
        tip = track.title
        if track.artist:
            tip += "\n" + track.artist
        if track.album:
            tip += "\n" + track.album
        self.setToolTip(tip)

    def set_scale(self, scale):
        s = max(0.85, min(1.60, float(scale)))
        if abs(s - self._scale) > 1e-3:
            self._scale = s
            self.setFixedHeight(max(44, int(round(52 * self._scale))))
            self.update()

    def set_state(self, active, playing=False):
        active = bool(active)
        playing = bool(playing)
        if active != self._active or playing != self._playing:
            self._active = active
            self._playing = playing
            self.update()

    def set_favorite(self, fav):
        self._favorite = bool(fav)

    def set_playlists(self, playlists):
        self._playlists = list(playlists or [])

    def set_phase(self, phase):
        self._phase = phase
        if self._active and self._playing:
            self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.playRequested.emit(self.track.path)

    def contextMenuEvent(self, event):
        menu = styled_menu(self)
        act_play = menu.addAction("Tocar agora")
        act_fav = menu.addAction("Remover dos favoritos" if self._favorite else "Adicionar aos favoritos")
        sub = menu.addMenu("Adicionar à playlist")
        pl_acts = {}
        for pl in self._playlists:
            a = sub.addAction(pl["name"])
            pl_acts[a] = pl["id"]
        if self._playlists:
            sub.addSeparator()
        act_new_pl = sub.addAction("+ Nova playlist...")
        menu.addSeparator()
        act_remove = menu.addAction("Remover desta playlist" if self._in_playlist else "Remover da biblioteca")
        chosen = menu.exec(event.globalPos())
        if chosen is act_play:
            self.playRequested.emit(self.track.path)
        elif chosen is act_fav:
            self.favoriteRequested.emit(self.track.path)
        elif chosen is act_new_pl:
            self.newPlaylistWithTrackRequested.emit(self.track.path)
        elif chosen in pl_acts:
            self.addToPlaylistRequested.emit(self.track.path, pl_acts[chosen])
        elif chosen is act_remove:
            self.removeRequested.emit(self.track.path)

    def refresh_thumb(self):
        """Called on the GUI thread after the async thumbnail loader finishes."""
        if thumb_ready(self.track.path, 128):
            self._thumb = peek_thumb(self.track.path, 128)
            self._thumb_loaded = True
        self.update()

    def _ensure_thumb(self):
        # Backwards-compatible helper: never performs disk I/O.
        if not self._thumb_loaded and thumb_ready(self.track.path, 128):
            self._thumb = peek_thumb(self.track.path, 128)
            self._thumb_loaded = True
        return self._thumb

    def paintEvent(self, event):
        t = _theme.current()
        s = self._scale
        p = QPainter(self)
        try:
            self._paint_row(p, t, s)
        finally:
            if p.isActive():
                p.end()

    def _paint_row(self, p, t, s):
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(0.5, 1.0, -0.5, -1.0)
        if self._active:
            c1 = color_alpha(t.accent, 30 if t.dark else 20)
            c2 = color_alpha(t.accent, 14 if t.dark else 9)
            g = QLinearGradient(r.topLeft(), r.bottomRight())
            g.setColorAt(0.0, c1)
            g.setColorAt(1.0, c2)
            p.setPen(QPen(color_alpha(t.accent, 46 if t.dark else 34), 1.0))
            p.setBrush(QBrush(g))
            p.drawRoundedRect(r, 11, 11)
        elif self._hover:
            c = color_alpha(t.surface_hover, 155 if t.dark else 150)
            p.setPen(Qt.NoPen)
            p.setBrush(c)
            p.drawRoundedRect(r, 11, 11)

        h = self.height()
        cov_side = max(28.0, round(36.0 * s))
        cov_x = 8.0
        cov_y = (h - cov_side) / 2.0
        cov_rect = QRectF(cov_x, cov_y, cov_side, cov_side)
        rad = 6.0

        pm = self._ensure_thumb()
        if pm is not None and not pm.isNull():
            _paint_cover_pixmap(p, pm, cov_rect, rad)
        else:
            _paint_fallback_cover(p, cov_rect, rad, t, big=False)
        cov_path = QPainterPath()
        cov_path.addRoundedRect(cov_rect, rad, rad)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(t.border, 0.8))
        p.drawPath(cov_path)

        if self._active or self._hover:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(0, 0, 0, 145 if self._active else 110))
            p.drawRoundedRect(cov_rect, rad, rad)
            if self._active and self._playing:
                bw = max(2.2, 2.4 * s)
                gap = max(1.6, 1.8 * s)
                tw = 3 * bw + 2 * gap
                bx = cov_rect.center().x() - tw / 2.0
                base_y = cov_rect.center().y() + 5.5 * s
                for i in range(3):
                    val = 0.5 + 0.5 * math.sin(self._phase + i * 1.7 + i * i * 0.25)
                    bh = (3.5 + 8.5 * val) * s
                    p.setBrush(QColor(255, 255, 255))
                    p.drawRoundedRect(QRectF(bx + i * (bw + gap), base_y - bh, bw, bh), bw / 2.0, bw / 2.0)
            else:
                isz = max(13.0, cov_side * 0.44)
                c = cov_rect.center()
                paint_icon(p, "play", QRectF(c.x() - isz / 2.0 + 0.6, c.y() - isz / 2.0, isz, isz),
                           QColor(255, 255, 255), 1.6)

        # columns: Title/Artist | Album (optional when wide) | Duration
        x = cov_rect.right() + max(10.0, 11.0 * s)
        dur_w = max(42.0, 44.0 * s)
        right_edge = self.width() - 10.0
        show_album = self.width() >= 340
        content_w = max(60.0, right_edge - dur_w - 8.0 - x)
        if show_album:
            title_w = max(80.0, content_w * 0.58)
            album_x = x + title_w + 10.0
            album_w = max(40.0, (right_edge - dur_w - 8.0) - album_x)
        else:
            title_w = content_w
            album_x = 0.0
            album_w = 0.0

        tf = _theme.font(12.6 * s, _theme.DEMI if self._active else _theme.MEDIUM)
        af = _theme.font(11.0 * s, _theme.REGULAR)
        tfm = QFontMetricsF(tf)
        afm = QFontMetricsF(af)
        gap_y = max(1.0, 2.0 * s)
        block_h = tfm.height() + gap_y + afm.height()
        top = (h - block_h) / 2.0

        p.setFont(tf)
        p.setPen(t.accent if self._active else t.text)
        title_txt = tfm.elidedText(self.track.title, Qt.ElideRight, title_w)
        p.drawText(QPointF(x, top + tfm.ascent()), title_txt)

        p.setFont(af)
        p.setPen(t.text3)
        artist_txt = afm.elidedText(self.track.display_artist, Qt.ElideRight, title_w)
        p.drawText(QPointF(x, top + tfm.height() + gap_y + afm.ascent()), artist_txt)

        if show_album and album_w > 30:
            albf = _theme.font(11.4 * s, _theme.REGULAR)
            albfm = QFontMetricsF(albf)
            p.setFont(albf)
            p.setPen(t.text3)
            alb_txt = albfm.elidedText(self.track.album or "—", Qt.ElideRight, album_w)
            p.drawText(QPointF(album_x, h / 2.0 + (albfm.ascent() - albfm.descent()) / 2.0), alb_txt)

        if self.track.duration > 0:
            d = int(round(self.track.duration))
            ds = f"{d // 60}:{d % 60:02d}"
            df = _theme.font(11.2 * s, _theme.MEDIUM)
            dfm = QFontMetricsF(df)
            p.setFont(df)
            p.setPen(t.text3)
            p.drawText(QPointF(right_edge - dfm.horizontalAdvance(ds),
                               h / 2.0 + (dfm.ascent() - dfm.descent()) / 2.0), ds)


class TrackListView(QWidget):
    playRequested = Signal(str)
    favoriteRequested = Signal(str)
    removeRequested = Signal(str)
    addToPlaylistRequested = Signal(str, str)
    newPlaylistWithTrackRequested = Signal(str)

    def __init__(self, scale=1.0, parent=None):
        super().__init__(parent)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self._layout = QVBoxLayout(self)
        self._layout.setContentsMargins(0, 0, 4, 6)
        self._layout.setSpacing(2)
        self._layout.addStretch(1)
        self.rows = []
        self._scale = max(0.85, min(1.60, float(scale)))
        self._active_key = ""
        self._playing = False
        self._filter = ""
        self._fav_keys = set()
        self._playlists = []
        self._in_playlist = False
        self._rows_by_key = {}
        self._thumb_bus = thumb_bus()
        self._thumb_bus.ready.connect(self._on_thumb_ready)

    def _on_thumb_ready(self, path_key, size):
        if int(size) != 128:
            return
        for row in self._rows_by_key.get(str(path_key), ()):
            try:
                row.refresh_thumb()
            except RuntimeError:
                pass

    def set_scale(self, scale):
        self._scale = max(0.85, min(1.60, float(scale)))
        for row in self.rows:
            row.set_scale(self._scale)
        self.updateGeometry()

    def set_meta(self, fav_keys, playlists, in_playlist=False):
        self._fav_keys = set(fav_keys)
        self._playlists = list(playlists)
        self._in_playlist = bool(in_playlist)
        for row in self.rows:
            nk = os.path.normcase(os.path.abspath(row.track.path))
            row.set_favorite(nk in self._fav_keys)
            row.set_playlists(self._playlists)
            row._in_playlist = self._in_playlist

    def set_tracks(self, tracks, fav_keys=None, playlists=None, in_playlist=False):
        if fav_keys is not None:
            self._fav_keys = set(fav_keys)
        if playlists is not None:
            self._playlists = list(playlists)
        self._in_playlist = bool(in_playlist)

        self.setUpdatesEnabled(False)
        try:
            for i in range(self._layout.count() - 1, -1, -1):
                it = self._layout.takeAt(i)
                w = it.widget()
                if w is not None:
                    w.hide()
                    w.setParent(None)
                    w.deleteLater()
            self.rows = []
            self._rows_by_key = {}
            for tr in tracks:
                nk = os.path.normcase(os.path.abspath(tr.path))
                row = TrackRow(
                    tr,
                    scale=self._scale,
                    active=(nk == self._active_key),
                    playing=self._playing,
                    favorite=(nk in self._fav_keys),
                    playlists=self._playlists,
                    in_playlist=self._in_playlist,
                )
                row.playRequested.connect(self.playRequested)
                row.favoriteRequested.connect(self.favoriteRequested)
                row.removeRequested.connect(self.removeRequested)
                row.addToPlaylistRequested.connect(self.addToPlaylistRequested)
                row.newPlaylistWithTrackRequested.connect(self.newPlaylistWithTrackRequested)
                self._layout.addWidget(row)
                self.rows.append(row)
                self._rows_by_key.setdefault(nk, []).append(row)
            self._layout.addStretch(1)
            self._apply_filter()
        finally:
            self.setUpdatesEnabled(True)

    def set_filter(self, text):
        self._filter = (text or "").strip().lower()
        self._apply_filter()

    def _matches(self, tr):
        if not self._filter:
            return True
        hay = f"{tr.title} {tr.artist} {tr.album} {os.path.basename(tr.path)}".lower()
        return all(tok in hay for tok in self._filter.split())

    def _apply_filter(self):
        for row in self.rows:
            row.setVisible(self._matches(row.track))

    def visible_count(self):
        return sum(1 for r in self.rows if self._matches(r.track))

    def set_active(self, track_key, playing=False):
        self._active_key = track_key or ""
        self._playing = bool(playing)
        for row in self.rows:
            nk = os.path.normcase(os.path.abspath(row.track.path))
            row.set_state(nk == self._active_key, self._playing)

    def set_phase(self, phase):
        for row in self.rows:
            if row._active and row._playing:
                row.set_phase(phase)
                return

    def row_for_key(self, track_key):
        for row in self.rows:
            if os.path.normcase(os.path.abspath(row.track.path)) == track_key:
                return row
        return None


# --------------------------------------------------------------------------
# lyrics panel (left-aligned, accent-highlighted active line)
# --------------------------------------------------------------------------

class SyncedLyrics(QWidget):
    lineActivated = Signal(float)

    def __init__(self, parent=None):
        super().__init__(parent)
        self._times = []
        self._texts = []
        self._active = -1
        self._hover = -1
        self._layout_rows = []
        self._scroll = 0.0
        self._target = 0.0
        self._content_h = 0.0
        self._pad_x = 18.0
        self._anim = QVariantAnimation(self)
        self._anim.setDuration(300)
        self._anim.setEasingCurve(QEasingCurve.OutCubic)
        self._anim.valueChanged.connect(self._on_anim)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setMouseTracking(True)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Expanding)

    def set_lyrics(self, lyrics):
        self._anim.stop()
        self._times = [t for t, _ in (lyrics.lines if lyrics else [])]
        self._texts = [s for _, s in (lyrics.lines if lyrics else [])]
        self._active = -1
        self._hover = -1
        self._scroll = 0.0
        self._target = 0.0
        self._relayout()
        self.update()

    def set_position(self, seconds):
        if not self._times:
            return
        idx = bisect.bisect_right(self._times, float(seconds) + 0.08) - 1
        if idx == self._active:
            return
        self._active = idx
        self._relayout()
        self._scroll_to(idx)
        self.update()

    def _on_anim(self, val):
        self._scroll = float(val)
        self.update()

    def _scroll_to(self, idx, immediate=False):
        if not self._layout_rows or idx < 0:
            self._target = 0.0
        else:
            y, h, _ = self._layout_rows[min(idx, len(self._layout_rows) - 1)]
            view_h = float(self.height())
            max_s = max(0.0, self._content_h - view_h)
            self._target = max(0.0, min(max_s, y + h / 2.0 - view_h * 0.44))
        if immediate or abs(self._target - self._scroll) < 1.0:
            self._anim.stop()
            self._scroll = self._target
        else:
            self._anim.stop()
            self._anim.setStartValue(self._scroll)
            self._anim.setEndValue(self._target)
            self._anim.start()

    def _relayout(self):
        self._layout_rows = []
        w = max(80.0, self.width() - self._pad_x * 2.0)
        y = 14.0
        for i, txt in enumerate(self._texts):
            is_act = (i == self._active)
            f = _theme.font(15.0 if is_act else 14.0, _theme.DEMI if is_act else _theme.REGULAR)
            fm = QFontMetricsF(f)
            if not txt.strip():
                self._layout_rows.append((y, 14.0, f))
                y += 14.0
                continue
            br = fm.boundingRect(QRectF(0, 0, w, 4000), Qt.AlignLeft | Qt.TextWordWrap, txt)
            h = max(fm.height(), br.height())
            self._layout_rows.append((y, h, f))
            y += h + (18.0 if is_act else 16.0)
        self._content_h = y + 18.0

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self._relayout()
        self._scroll_to(self._active, immediate=True)

    def _hit(self, py):
        y = py + self._scroll
        for i, (ry, rh, _) in enumerate(self._layout_rows):
            if ry - 6.0 <= y <= ry + rh + 6.0 and self._texts[i].strip():
                return i
        return -1

    def mouseMoveEvent(self, event):
        idx = self._hit(event.position().y())
        if idx != self._hover:
            self._hover = idx
            self.setCursor(Qt.PointingHandCursor if idx >= 0 else Qt.ArrowCursor)
            self.update()

    def leaveEvent(self, event):
        self._hover = -1
        self.setCursor(Qt.ArrowCursor)
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            idx = self._hit(event.position().y())
            if 0 <= idx < len(self._times):
                self.lineActivated.emit(self._times[idx])

    def wheelEvent(self, event):
        self._anim.stop()
        max_s = max(0.0, self._content_h - self.height())
        delta = event.angleDelta().y()
        self._scroll = max(0.0, min(max_s, self._scroll - delta * 0.55))
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setClipRect(self.rect())
        w = max(80.0, self.width() - self._pad_x * 2.0)
        vh = float(self.height())
        for i, ((ry, rh, f), txt) in enumerate(zip(self._layout_rows, self._texts)):
            if not txt.strip():
                continue
            sy = ry - self._scroll
            if sy + rh < -30 or sy > vh + 30:
                continue
            is_act = (i == self._active)
            is_hov = (i == self._hover)
            p.setFont(f)
            if is_act:
                col = QColor(t.accent_hi if t.dark else t.accent)
            elif is_hov:
                col = QColor(t.text)
            else:
                col = QColor(t.text2)
                dist = abs(i - self._active) if self._active >= 0 else 2
                col.setAlpha(205 if dist <= 2 else (155 if dist <= 5 else 118))
            p.setPen(col)
            p.drawText(QRectF(self._pad_x, sy, w, rh + 6.0),
                       Qt.AlignLeft | Qt.AlignVCenter | Qt.TextWordWrap, txt)
        p.end()


class PlainLyrics(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self._scroll = QScrollArea()
        self._scroll.setProperty("scrollable", True)
        self._scroll.setWidgetResizable(True)
        self._scroll.setFrameShape(QFrame.NoFrame)
        self._scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self._scroll.viewport().setAutoFillBackground(False)
        self._lbl = QLabel("")
        self._lbl.setProperty("role", "text2")
        self._lbl.setWordWrap(True)
        self._lbl.setAlignment(Qt.AlignLeft | Qt.AlignTop)
        self._lbl.setContentsMargins(18, 12, 18, 18)
        self._lbl.setTextFormat(Qt.RichText)
        self._lbl.setStyleSheet("background:transparent;")
        self._scroll.setWidget(self._lbl)
        lay.addWidget(self._scroll)

    def set_lyrics(self, lyrics):
        text = (lyrics.plain if lyrics else "").strip()
        lines = [html.escape(ln) if ln.strip() else "&nbsp;" for ln in text.splitlines()]
        self._lbl.setFont(_theme.font(14, _theme.REGULAR))
        self._lbl.setText("<div style='line-height:170%;'>" + "<br>".join(lines) + "</div>")
        self._scroll.verticalScrollBar().setValue(0)

    def refresh_theme(self):
        self._lbl.style().unpolish(self._lbl)
        self._lbl.style().polish(self._lbl)
        self._lbl.update()


class EmptyLyrics(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(24, 24, 24, 24)
        lay.addStretch(1)
        self._icon = QLabel("")
        self._icon.setFixedSize(44, 44)
        lay.addWidget(self._icon, 0, Qt.AlignHCenter)
        lay.addSpacing(10)
        self._title = make_label("Nenhuma letra encontrada", 14, _theme.DEMI, "text2")
        self._title.setWordWrap(True)
        self._title.setAlignment(Qt.AlignHCenter)
        lay.addWidget(self._title)
        lay.addSpacing(6)
        self._hint = make_label(
            "Coloque um arquivo .lrc na mesma pasta da música para exibir a letra sincronizada aqui.",
            12, _theme.REGULAR, "text3"
        )
        self._hint.setWordWrap(True)
        self._hint.setAlignment(Qt.AlignHCenter)
        lay.addWidget(self._hint)
        lay.addStretch(1)

    def paintEvent(self, event):
        super().paintEvent(event)
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        c = self._icon.geometry().center()
        paint_icon(p, "lyrics", QRectF(c.x() - 18, c.y() - 18, 36, 36), t.text3, 1.5)
        p.end()


class LyricsPanel(SurfaceCard):
    closeRequested = Signal()
    lineActivated = Signal(float)

    def __init__(self, parent=None):
        super().__init__(radius=18, parent=parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(0)

        head = QHBoxLayout()
        head.setContentsMargins(18, 14, 12, 12)
        self.title = make_label("Letras", 14.5, _theme.DEMI, "text")
        head.addWidget(self.title)
        head.addStretch(1)
        self.close_btn = IconButton("close", 28, 14, "Fechar painel de letras")
        self.close_btn.clicked.connect(self.closeRequested)
        head.addWidget(self.close_btn)
        lay.addLayout(head)
        lay.addWidget(HLine())

        self._synced = SyncedLyrics()
        self._synced.lineActivated.connect(self.lineActivated)
        self._plain = PlainLyrics()
        self._empty = EmptyLyrics()
        self._mode = "empty"

        lay.addWidget(self._synced, 1)
        lay.addWidget(self._plain, 1)
        lay.addWidget(self._empty, 1)
        self._show_mode("empty")

    def _show_mode(self, mode):
        self._mode = mode
        self._synced.setVisible(mode == "synced")
        self._plain.setVisible(mode == "plain")
        self._empty.setVisible(mode == "empty")

    def set_lyrics(self, lyrics):
        if lyrics is not None and lyrics.synced:
            self._synced.set_lyrics(lyrics)
            self._show_mode("synced")
        elif lyrics is not None and (lyrics.plain or "").strip():
            self._plain.set_lyrics(lyrics)
            self._show_mode("plain")
        else:
            self._show_mode("empty")

    def refresh_theme(self):
        self._plain.refresh_theme()
        self._synced.update()
        self._empty.update()

    def set_position(self, seconds):
        if self._mode == "synced":
            self._synced.set_position(seconds)


# --------------------------------------------------------------------------
# equalizer & settings widgets
# --------------------------------------------------------------------------

class ChipButton(QWidget):
    clicked = Signal()

    def __init__(self, text, height=28, parent=None):
        super().__init__(parent)
        self._text = text
        self._active = False
        self._hover = False
        self._font = _theme.font(11.5, _theme.DEMI)
        self.setFixedHeight(height)
        self.setMinimumWidth(int(QFontMetricsF(self._font).horizontalAdvance(text)) + 14)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)

    def set_active(self, on):
        on = bool(on)
        if on != self._active:
            self._active = on
            self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = r.height() / 2.0
        if self._active:
            g = QLinearGradient(r.topLeft(), r.bottomLeft())
            g.setColorAt(0.0, _theme.mix(t.accent, t.accent_hi, 0.4))
            g.setColorAt(1.0, t.accent)
            p.setPen(Qt.NoPen)
            p.setBrush(QBrush(g))
            p.drawRoundedRect(r, rad, rad)
            fg = t.on_accent
        else:
            paint_glass_panel(p, self, r, rad, t, alt=True, hover=self._hover, border=True,
                              glass=False, mul=0.80)
            fg = t.text if self._hover else t.text2
        fm = QFontMetricsF(self._font)
        p.setFont(self._font)
        p.setPen(fg)
        p.drawText(QPointF((self.width() - fm.horizontalAdvance(self._text)) / 2.0,
                           self.height() / 2.0 + (fm.ascent() - fm.descent()) / 2.0), self._text)
        p.end()


class BandSlider(QWidget):
    valueChanged = Signal(float)

    def __init__(self, label, parent=None):
        super().__init__(parent)
        self._label = label
        self._db = 0.0
        self._drag = False
        self._hover = False
        self.setFixedWidth(48)
        self.setFixedHeight(160)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)

    def value(self):
        return self._db

    def set_value(self, db):
        db = max(EQ_MIN_DB, min(EQ_MAX_DB, float(db)))
        if abs(db - self._db) > 1e-3:
            self._db = db
            self.update()

    def _y_to_db(self, y):
        top, bot = 24.0, self.height() - 26.0
        ratio = 1.0 - max(0.0, min(1.0, (y - top) / max(1.0, bot - top)))
        return round((EQ_MIN_DB + ratio * (EQ_MAX_DB - EQ_MIN_DB)) * 2.0) / 2.0

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._drag = True
            self._db = self._y_to_db(event.position().y())
            self.valueChanged.emit(self._db)
            self.update()

    def mouseMoveEvent(self, event):
        if self._drag:
            self._db = self._y_to_db(event.position().y())
            self.valueChanged.emit(self._db)
            self.update()

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._drag = False
            self.update()

    def mouseDoubleClickEvent(self, event):
        self._db = 0.0
        self.valueChanged.emit(0.0)
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        cx = self.width() / 2.0
        top, bot = 24.0, self.height() - 26.0
        mid = (top + bot) / 2.0
        db_txt = f"{self._db:+.0f}" if abs(self._db) >= 0.5 else "0"
        vf = _theme.font(10.5, _theme.DEMI)
        vfm = QFontMetricsF(vf)
        p.setFont(vf)
        p.setPen(t.accent_hi if abs(self._db) >= 0.5 else t.text3)
        p.drawText(QPointF(cx - vfm.horizontalAdvance(db_txt) / 2.0, 14.0), db_txt)

        p.setPen(Qt.NoPen)
        p.setBrush(t.track_idle)
        p.drawRoundedRect(QRectF(cx - 2.0, top, 4.0, bot - top), 2.0, 2.0)

        ratio = (self._db - EQ_MIN_DB) / (EQ_MAX_DB - EQ_MIN_DB)
        ky = bot - ratio * (bot - top)
        p.setBrush(t.accent_hi if (self._hover or self._drag) else t.accent)
        fy0, fy1 = min(mid, ky), max(mid, ky)
        if fy1 - fy0 > 1.0:
            p.drawRoundedRect(QRectF(cx - 2.0, fy0, 4.0, fy1 - fy0), 2.0, 2.0)
        p.setBrush(t.accent_hi if self._drag else t.accent)
        p.drawEllipse(QPointF(cx, ky), 6.5, 6.5)
        p.setBrush(QColor(255, 255, 255, 225))
        p.drawEllipse(QPointF(cx, ky), 2.6, 2.6)

        lf = _theme.font(11, _theme.MEDIUM)
        lfm = QFontMetricsF(lf)
        p.setFont(lf)
        p.setPen(t.text2)
        p.drawText(QPointF(cx - lfm.horizontalAdvance(self._label) / 2.0, self.height() - 6.0), self._label)
        p.end()


class EQWidget(QWidget):
    changed = Signal(str, list)

    def __init__(self, parent=None):
        super().__init__(parent)
        self._preset = "flat"
        self._gains = [0.0] * 5
        self._syncing = False
        self._chips = {}
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(12)

        grid = QGridLayout()
        grid.setSpacing(6)
        for idx, (key, label, _) in enumerate(EQ_PRESETS):
            chip = ChipButton(label)
            chip.clicked.connect(lambda k=key: self._pick_preset(k))
            grid.addWidget(chip, idx // 3, idx % 3)
            self._chips[key] = chip
        lay.addLayout(grid)

        brow = QHBoxLayout()
        brow.setSpacing(4)
        brow.addStretch(1)
        self._sliders = []
        for i, lbl in enumerate(EQ_BAND_LABELS):
            sl = BandSlider(lbl)
            sl.valueChanged.connect(lambda val, idx=i: self._on_band(idx, val))
            brow.addWidget(sl)
            self._sliders.append(sl)
        brow.addStretch(1)
        lay.addLayout(brow)

    def set_state(self, preset, gains):
        self._syncing = True
        self._preset = preset if preset in self._chips else "custom"
        self._gains = clamp_gains(gains)
        for k, chip in self._chips.items():
            chip.set_active(k == self._preset)
        for sl, g in zip(self._sliders, self._gains):
            sl.set_value(g)
        self._syncing = False

    def _pick_preset(self, key):
        if key == "custom":
            self._preset = "custom"
            for k, chip in self._chips.items():
                chip.set_active(k == "custom")
            self.changed.emit(self._preset, list(self._gains))
            return
        self.set_state(key, EQ_PRESET_GAINS[key])
        self.changed.emit(self._preset, list(self._gains))

    def _on_band(self, idx, val):
        if self._syncing:
            return
        self._gains[idx] = float(val)
        self._preset = "custom"
        for k, chip in self._chips.items():
            chip.set_active(k == "custom")
        self.changed.emit(self._preset, list(self._gains))


class EQPopup(SurfaceCard):
    changed = Signal(str, list)
    closeRequested = Signal()

    def __init__(self, parent=None):
        super().__init__(radius=18, alt=False, border=True, parent=parent)
        self.setFixedWidth(404)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(16, 14, 16, 14)
        lay.setSpacing(10)
        head = QHBoxLayout()
        head.addWidget(make_label("Equalizador", 14.5, _theme.DEMI, "text"))
        head.addStretch(1)
        btn_reset = PillButton("Zerar", height=26)
        btn_reset.clicked.connect(self._reset)
        head.addWidget(btn_reset)
        btn_close = IconButton("close", 26, 13, "Fechar")
        btn_close.clicked.connect(self.closeRequested)
        head.addWidget(btn_close)
        lay.addLayout(head)
        self.eq = EQWidget()
        self.eq.changed.connect(self.changed)
        lay.addWidget(self.eq)

    def _reset(self):
        self.eq._pick_preset("flat")

    def set_state(self, preset, gains):
        self.eq.set_state(preset, gains)


class ColorSwatch(QWidget):
    picked = Signal(str)
    customRequested = Signal()

    def __init__(self, hex_color, tooltip="", custom=False, parent=None):
        super().__init__(parent)
        self._hex = hex_color
        self._custom = custom
        self._active = False
        self._hover = False
        self.setFixedSize(26, 26)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        if tooltip:
            self.setToolTip(tooltip)

    def set_active(self, on):
        on = bool(on)
        if on != self._active:
            self._active = on
            self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            if self._custom:
                self.customRequested.emit()
            else:
                self.picked.emit(self._hex)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        cx, cy = self.width() / 2.0, self.height() / 2.0
        if self._active:
            p.setPen(QPen(t.text, 1.8))
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(QPointF(cx, cy), 11.5, 11.5)
        r = 8.5 if self._hover else 7.8
        if self._custom:
            p.setPen(QPen(t.border_strong, 1.2))
            g = QLinearGradient(cx - r, cy - r, cx + r, cy + r)
            g.setColorAt(0.0, QColor("#A8A8AE"))
            g.setColorAt(0.5, QColor("#5A5A62"))
            g.setColorAt(1.0, QColor("#E8E8EC"))
            p.setBrush(g)
            p.drawEllipse(QPointF(cx, cy), r, r)
            paint_icon(p, "plus", QRectF(cx - 5, cy - 5, 10, 10), QColor(255, 255, 255), 2.2)
        elif _theme.is_neutral_accent(self._hex):
            p.setPen(QPen(color_alpha(t.border_strong, 200), 1.0))
            p.setBrush(QColor("#F4F4F5"))
            p.drawEllipse(QPointF(cx, cy), r, r)
            p.save()
            clip = QPainterPath()
            clip.addEllipse(QPointF(cx, cy), r, r)
            p.setClipPath(clip)
            p.setPen(Qt.NoPen)
            p.setBrush(QColor("#18181B"))
            p.drawPie(QRectF(cx - r, cy - r, r * 2, r * 2), 180 * 16, 180 * 16)
            p.restore()
            if self._active:
                paint_icon(p, "check", QRectF(cx - 5, cy - 5, 10, 10), QColor(0, 0, 0), 3.6)
                paint_icon(p, "check", QRectF(cx - 5, cy - 5, 10, 10), QColor(255, 255, 255), 1.9)
        else:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(self._hex))
            p.drawEllipse(QPointF(cx, cy), r, r)
            if self._active:
                fg = QColor(18, 18, 20) if _theme.luminance(self._hex) > 0.6 else QColor(255, 255, 255)
                paint_icon(p, "check", QRectF(cx - 5, cy - 5, 10, 10), fg, 2.3)
        p.end()


class PlaylistCard(SurfaceCard):
    clicked = Signal(str)
    renameRequested = Signal(str)
    deleteRequested = Signal(str)

    def __init__(self, pid, name, count, builtin=False, cover=None, parent=None):
        super().__init__(radius=16, alt=True, border=True, parent=parent)
        self.pid = pid
        self._hover = False
        self._cover = cover
        self.setFixedHeight(78)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)

        lay = QHBoxLayout(self)
        lay.setContentsMargins(12, 10, 12, 10)
        lay.setSpacing(12)

        cov = MiniCover(50)
        cov.set_cover(cover)
        lay.addWidget(cov)

        col = QVBoxLayout()
        col.setSpacing(2)
        col.addStretch(1)
        col.addWidget(ElidedLabel(name, 14, _theme.DEMI, "text"))
        cnt = "1 música" if count == 1 else f"{count} músicas"
        col.addWidget(make_label(cnt, 11.5, _theme.REGULAR, "text3"))
        col.addStretch(1)
        lay.addLayout(col, 1)

        if not builtin:
            btn_ren = IconButton("edit", 28, 14, "Renomear playlist")
            btn_ren.clicked.connect(lambda: self.renameRequested.emit(pid))
            btn_del = IconButton("trash", 28, 14, "Excluir playlist", danger_hover=True)
            btn_del.clicked.connect(lambda: self.deleteRequested.emit(pid))
            lay.addWidget(btn_ren)
            lay.addWidget(btn_del)

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.clicked.emit(self.pid)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        paint_glass_panel(p, self, r, self._radius, t, alt=True, hover=self._hover,
                          border=True, accent=self._hover)
        p.end()
