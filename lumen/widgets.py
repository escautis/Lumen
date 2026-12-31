"""Hand-painted liquid-glass widgets and small building blocks."""

import math
import os
from collections import OrderedDict

from PySide6.QtCore import QEvent, QPoint, QPointF, QRect, QRectF, QSize, Qt, Signal
from PySide6.QtGui import (QBrush, QColor, QFont, QFontMetricsF, QLinearGradient, QPainter,
                           QPainterPath, QPalette, QPen, QPixmap, QRadialGradient)
from PySide6.QtWidgets import (QFrame, QHBoxLayout, QLabel, QLineEdit, QMenu, QScrollArea,
                               QSizePolicy, QVBoxLayout, QWidget)

from . import theme as _theme
from .backdrop import load_photo
from .icons import paint_icon


# --------------------------------------------------------------------------
# helpers
# --------------------------------------------------------------------------

def rgba(color):
    c = QColor(color)
    return f"rgba({c.red()},{c.green()},{c.blue()},{c.alpha()})"


def draw_soft_shadow(p, rect, radius, spread=18, dy=8, alpha=0.4, steps=10):
    p.save()
    p.setBrush(Qt.NoBrush)
    alpha = max(0.01, min(0.95, alpha))
    per = 1.0 - (1.0 - alpha) ** (1.0 / steps)
    col = QColor(0, 0, 0, int(255 * per))
    r = QRectF(rect).translated(0, dy)
    for k in range(steps):
        wpen = 2.0 + (spread * 2.0) * (k / max(1, steps - 1))
        pen = QPen(col, wpen)
        pen.setJoinStyle(Qt.RoundJoin)
        p.setPen(pen)
        path = QPainterPath()
        path.addRoundedRect(r, radius, radius)
        p.drawPath(path)
    p.restore()


def _scroll_qss(t):
    v = (f"QScrollBar:vertical{{background:transparent;width:6px;margin:2px 0 2px 0;}}"
         f"QScrollBar::handle:vertical{{background:{t.scroll_handle};border-radius:3px;min-height:28px;}}"
         f"QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical{{height:0;background:transparent;}}"
         f"QScrollBar::add-page:vertical,QScrollBar::sub-page:vertical{{background:transparent;}}")
    hbar = (f"QScrollBar:horizontal{{background:transparent;height:6px;margin:0 2px 0 2px;}}"
            f"QScrollBar::handle:horizontal{{background:{t.scroll_handle};border-radius:3px;min-width:28px;}}"
            f"QScrollBar::add-line:horizontal,QScrollBar::sub-line:horizontal{{width:0;background:transparent;}}"
            f"QScrollBar::add-page:horizontal,QScrollBar::sub-page:horizontal{{background:transparent;}}")
    return v + hbar


def apply_theme(root):
    t = _theme.current()
    for lab in root.findChildren(QLabel):
        role = lab.property("role")
        if role == "badge":
            lab.setStyleSheet(
                f"color:{rgba(t.text2)};background:{rgba(t.chip)};border-radius:9px;padding:3px 9px;")
        elif role and hasattr(t, role):
            lab.setStyleSheet(f"color:{rgba(getattr(t, role))};background:transparent;")
    for edit in root.findChildren(QLineEdit):
        if edit.property("search"):
            edit.setStyleSheet(
                f"QLineEdit{{background:transparent;border:none;color:{rgba(t.text)};"
                f"selection-background-color:{rgba(t.accent)};selection-color:#ffffff;}}")
            pal = edit.palette()
            pal.setColor(QPalette.PlaceholderText, t.text3)
            edit.setPalette(pal)
    for sa in root.findChildren(QScrollArea):
        if sa.property("scrollable"):
            sa.setStyleSheet("QScrollArea{background:transparent;border:none;}"
                             "QScrollArea>QWidget>QWidget{background:transparent;}"
                             "QWidget#qt_scrollarea_viewport{background:transparent;}")
            sa.verticalScrollBar().setStyleSheet(_scroll_qss(t))
            sa.horizontalScrollBar().setStyleSheet(_scroll_qss(t))
    root.update()
    for w in root.findChildren(QWidget):
        w.update()


def make_label(text, size, weight=_theme.REGULAR, role="text", spacing=None):
    lab = QLabel(text)
    lab.setFont(_theme.font(size, weight, spacing))
    lab.setProperty("role", role)
    lab.setAttribute(Qt.WA_TranslucentBackground, True)
    return lab


# --------------------------------------------------------------------------
# glass panel
# --------------------------------------------------------------------------

class GlassPanel(QWidget):
    def __init__(self, backdrop, radius=28, popover=False, shadow=True, parent=None):
        super().__init__(parent)
        self.backdrop = backdrop
        self.radius = radius
        self.popover = popover
        self.shadow = shadow
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def paintEvent(self, event):
        t = _theme.current()
        bd = self.backdrop
        blur = bd.blur
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        path = QPainterPath()
        path.addRoundedRect(r, self.radius, self.radius)
        p.save()
        p.setClipPath(path)
        w, h = self.width(), self.height()
        if not blur.isNull() and bd._size[0] > 0:
            win = self.window()
            tl = self.mapTo(win, QPoint(0, 0))
            sx = blur.width() / float(bd._size[0])
            sy = blur.height() / float(bd._size[1])
            src = QRectF(tl.x() * sx, tl.y() * sy, w * sx, h * sy)
            p.drawPixmap(QRectF(0, 0, w, h), blur, src)
        g = QLinearGradient(0, 0, 0, h)
        g.setColorAt(0.0, t.pop_top if self.popover else t.glass_top)
        g.setColorAt(1.0, t.pop_bot if self.popover else t.glass_bot)
        p.fillRect(QRectF(0, 0, w, h), g)
        g2 = QLinearGradient(0, 0, w, h)
        g2.setColorAt(0.0, t.glass_hi_top)
        g2.setColorAt(0.5, QColor(255, 255, 255, 0))
        g2.setColorAt(1.0, t.glass_hi_bot)
        p.fillRect(QRectF(0, 0, w, h), g2)
        p.restore()
        bg = QLinearGradient(0, 0, w, h)
        bg.setColorAt(0.0, t.border_a)
        bg.setColorAt(1.0, t.border_b)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QBrush(bg), 1.2))
        p.drawPath(path)
        p.end()


# --------------------------------------------------------------------------
# buttons
# --------------------------------------------------------------------------

class IconButton(QWidget):
    clicked = Signal()

    def __init__(self, icon, size=36, icon_size=18, tooltip="", danger=False, bg=False,
                 soft=False, icon_weight=1.8, parent=None):
        super().__init__(parent)
        self._icon = icon
        self._icon_size = icon_size
        self._danger = danger
        self._bg = bg
        self._soft = soft
        self._weight = icon_weight
        self._hover = False
        self._down = False
        self._active = False
        self._enabled = True
        self.setFixedSize(size, size)
        self.setCursor(Qt.PointingHandCursor)
        self.setToolTip(tooltip)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)

    def set_active(self, on):
        self._active = bool(on)
        self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if on else Qt.ArrowCursor)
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
        if event.button() == Qt.LeftButton and self._down:
            self._down = False
            self.update()
            if self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(1, 1, -1, -1)
        rad = r.width() / 2.0
        col = None
        if self._active and self._enabled:
            col = QColor(t.accent)
            col.setAlpha(78 if not self._hover else 100)
        elif self._hover and self._enabled:
            col = QColor(t.close_hover) if self._danger else QColor(t.chip_hover)
        elif self._bg:
            col = QColor(t.chip)
        if col is not None:
            if self._down and self._enabled:
                col = col.darker(112)
            p.setPen(Qt.NoPen)
            p.setBrush(col)
            p.drawRoundedRect(r, rad, rad)
        if not self._enabled:
            ic = QColor(t.text3)
            ic.setAlpha(95)
        elif self._danger and self._hover:
            ic = QColor(255, 255, 255)
        elif self._active and self._enabled:
            ic = QColor(t.accent_hi if t.dark else t.accent)
        elif self._soft and not self._hover and not self._bg:
            ic = QColor(t.text2)
        else:
            ic = QColor(t.text)
        half = self._icon_size / 2.0
        c = r.center()
        paint_icon(p, self._icon, QRectF(c.x() - half, c.y() - half, self._icon_size, self._icon_size),
                   ic, self._weight)
        p.end()


class PillButton(QWidget):
    clicked = Signal()

    def __init__(self, text, icon=None, style="primary", height=40, icon_size=15, font_size=13,
                 expand=False, parent=None):
        super().__init__(parent)
        self._text = text
        self._icon = icon
        self._style = style
        self._icon_size = icon_size
        self._font = _theme.font(font_size, _theme.DEMI)
        self._hover = False
        self._down = False
        self._enabled = True
        self.setFixedHeight(height)
        fm = QFontMetricsF(self._font)
        pad = 18 if style == "primary" else 15
        content = fm.horizontalAdvance(text) + ((icon_size + 7) if icon else 0)
        self._min_w = int(content + pad * 2)
        self.setMinimumWidth(self._min_w)
        if expand:
            self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
        else:
            self.setSizePolicy(QSizePolicy.Fixed, QSizePolicy.Fixed)
            self.setFixedWidth(self._min_w)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if on else Qt.ArrowCursor)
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
        if event.button() == Qt.LeftButton and self._down:
            self._down = False
            self.update()
            if self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = r.height() / 2.0
        path = QPainterPath()
        path.addRoundedRect(r, rad, rad)
        if self._style == "primary":
            g = QLinearGradient(0, r.top(), 0, r.bottom())
            g.setColorAt(0.0, QColor(t.accent_hi))
            g.setColorAt(1.0, QColor(t.accent2))
            p.fillPath(path, g)
            if self._hover and self._enabled:
                p.fillPath(path, QColor(255, 255, 255, 26))
            if self._down and self._enabled:
                p.fillPath(path, QColor(0, 0, 0, 28))
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(255, 255, 255, 70), 1.0))
            p.drawPath(path)
            fg = QColor(255, 255, 255)
            dots = QColor(255, 255, 255, 90)
        else:
            base = QColor(t.chip)
            if self._hover and self._enabled:
                base = QColor(t.chip_hover)
            if self._down and self._enabled:
                base = QColor(t.chip_active)
            p.fillPath(path, base)
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(t.border_b.red(), t.border_b.green(), t.border_b.blue(), 70), 1.0))
            p.drawPath(path)
            fg = QColor(t.text)
            dots = QColor(t.text3)
        if not self._enabled:
            fg.setAlpha(95)
            dots.setAlpha(60)
        fm = QFontMetricsF(self._font)
        tw = fm.horizontalAdvance(self._text)
        iw = (self._icon_size + 7) if self._icon else 0
        total = tw + iw
        x = (self.width() - total) / 2.0
        cy = self.height() / 2.0
        if self._icon:
            paint_icon(p, self._icon, QRectF(x, cy - self._icon_size / 2.0, self._icon_size, self._icon_size),
                       fg, 2.0)
        p.setFont(self._font)
        p.setPen(fg)
        tx = x + iw
        baseline = cy + (fm.ascent() - fm.descent()) / 2.0
        p.drawText(QPointF(tx, baseline), self._text)
        p.end()


class PlayButton(QWidget):
    clicked = Signal()

    def __init__(self, size=54, parent=None):
        super().__init__(parent)
        self._size = size
        self._playing = False
        self._hover = False
        self._down = False
        self._enabled = True
        self.setFixedSize(size, size)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)

    def set_playing(self, on):
        if self._playing != bool(on):
            self._playing = bool(on)
            self.update()

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if on else Qt.ArrowCursor)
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
        if event.button() == Qt.LeftButton and self._down:
            self._down = False
            self.update()
            if self._enabled and self.rect().contains(event.position().toPoint()):
                self.clicked.emit()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(3, 3, -3, -3)
        rad = r.width() / 2.0
        if not self._enabled:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(t.text3))
            p.setOpacity(0.6)
            p.drawEllipse(r)
            p.setOpacity(1.0)
        else:
            g = QLinearGradient(0, r.top(), 0, r.bottom())
            g.setColorAt(0.0, QColor(t.accent_hi))
            g.setColorAt(1.0, QColor(t.accent2))
            p.setPen(Qt.NoPen)
            p.setBrush(QBrush(g))
            p.drawEllipse(r)
            if self._hover:
                p.setBrush(QColor(255, 255, 255, 24))
                p.drawEllipse(r)
            if self._down:
                p.setBrush(QColor(0, 0, 0, 30))
                p.drawEllipse(r)
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(255, 255, 255, 80), 1.1))
            p.drawEllipse(r.adjusted(0.5, 0.5, -0.5, -0.5))
        ic_size = self._size * 0.42
        c = r.center()
        dx = 1.5 if not self._playing else 0.0
        paint_icon(p, "pause" if self._playing else "play",
                   QRectF(c.x() - ic_size / 2.0 + dx, c.y() - ic_size / 2.0, ic_size, ic_size),
                   QColor(255, 255, 255), 2.0)
        p.end()


# --------------------------------------------------------------------------
# sliders and segmented control
# --------------------------------------------------------------------------

class GlassSlider(QWidget):
    valueChanged = Signal(float)
    pressed = Signal()
    released = Signal()

    def __init__(self, use_accent=True, height=22, track_h=5, knob_r=6.5, expand_knob=False,
                 parent=None):
        super().__init__(parent)
        self._value = 0.0
        self._hover = False
        self._drag = False
        self._enabled = True
        self._use_accent = use_accent
        self._track_h = track_h
        self._knob_r = knob_r
        self._expand = expand_knob
        self._pad = knob_r + (5.0 if expand_knob else 2.0)
        self.setFixedHeight(height)
        self.setMouseTracking(True)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)

    def value(self):
        return self._value

    def set_value(self, v, emit=False):
        v = max(0.0, min(1.0, float(v)))
        if abs(v - self._value) > 1e-6:
            self._value = v
            self.update()
            if emit:
                self.valueChanged.emit(v)

    def set_enabled(self, on):
        self._enabled = bool(on)
        self.setCursor(Qt.PointingHandCursor if on else Qt.ArrowCursor)
        self.setEnabled(on)
        self.update()

    def _from_x(self, x, emit=True):
        span = max(1.0, self.width() - 2 * self._pad)
        v = max(0.0, min(1.0, (x - self._pad) / span))
        if abs(v - self._value) > 1e-6:
            self._value = v
            self.update()
            if emit:
                self.valueChanged.emit(v)

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and self._enabled:
            self._drag = True
            self.pressed.emit()
            self._from_x(event.position().x())
            self.update()

    def mouseMoveEvent(self, event):
        if self._drag and self._enabled:
            self._from_x(event.position().x())
        else:
            self.setCursor(Qt.PointingHandCursor)

    def mouseReleaseEvent(self, event):
        if event.button() == Qt.LeftButton and self._drag:
            self._drag = False
            self.released.emit()
            self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        cy = self.height() / 2.0
        x0 = self._pad
        x1 = self.width() - self._pad
        span = max(1.0, x1 - x0)
        th = self._track_h
        track = QRectF(x0, cy - th / 2.0, span, th)
        bg = QColor(t.slider_bg)
        if not self._enabled:
            bg.setAlpha(int(bg.alpha() * 0.5))
        p.setPen(Qt.NoPen)
        p.setBrush(bg)
        p.drawRoundedRect(track, th / 2.0, th / 2.0)
        fw = span * self._value
        if fw > 0.5:
            fill = QRectF(x0, cy - th / 2.0, fw, th)
            if self._use_accent and self._enabled:
                g = QLinearGradient(x0, 0, x1, 0)
                g.setColorAt(0.0, QColor(t.accent2))
                g.setColorAt(1.0, QColor(t.accent_hi))
                p.setBrush(QBrush(g))
            else:
                col = QColor(t.text)
                col.setAlpha(215 if self._enabled else 90)
                p.setBrush(col)
            p.drawRoundedRect(fill, th / 2.0, th / 2.0)
        kr = self._knob_r
        if self._expand:
            kr = self._knob_r + (2.4 if (self._hover or self._drag) else 0.9)
        else:
            kr = self._knob_r + (2.0 if (self._hover or self._drag) else 0.0)
        cx = x0 + span * self._value
        if not self._enabled:
            kn = QColor(t.knob)
            kn.setAlpha(120)
        else:
            kn = QColor(t.knob)
        # soft halo
        if self._enabled:
            halo = QColor(0, 0, 0, 46)
            p.setPen(Qt.NoPen)
            p.setBrush(halo)
            p.drawEllipse(QPointF(cx, cy + 1.0), kr + 1.4, kr + 1.4)
        p.setBrush(kn)
        if t.dark:
            p.setPen(Qt.NoPen)
        else:
            p.setPen(QPen(QColor(0, 0, 0, 34), 1.0))
        p.drawEllipse(QPointF(cx, cy), kr, kr)
        p.end()


class SegmentedControl(QWidget):
    changed = Signal(int)

    def __init__(self, options, width=170, height=32, parent=None):
        super().__init__(parent)
        self._options = list(options)
        self._index = 0
        self._hover = -1
        self.setFixedSize(width, height)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)

    def index(self):
        return self._index

    def set_index(self, idx, emit=False):
        idx = max(0, min(len(self._options) - 1, int(idx)))
        if idx != self._index:
            self._index = idx
            self.update()
            if emit:
                self.changed.emit(idx)

    def _seg_at(self, x):
        w = self.width()
        return max(0, min(len(self._options) - 1, int(x / (w / float(len(self._options))))))

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            idx = self._seg_at(event.position().x())
            if idx != self._index:
                self._index = idx
                self.update()
                self.changed.emit(idx)

    def mouseMoveEvent(self, event):
        h = self._seg_at(event.position().x())
        if h != self._hover:
            self._hover = h
            self.update()

    def leaveEvent(self, event):
        self._hover = -1
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = r.height() / 2.0
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(t.seg_bg))
        p.drawRoundedRect(r, rad, rad)
        n = len(self._options)
        segw = (r.width() - 4.0) / n
        sel = QRectF(r.left() + 2.0 + self._index * segw, r.top() + 2.0, segw, r.height() - 4.0)
        p.setBrush(QColor(t.seg_sel))
        p.drawRoundedRect(sel, sel.height() / 2.0, sel.height() / 2.0)
        for i, label in enumerate(self._options):
            selected = i == self._index
            f = _theme.font(12, _theme.DEMI if selected else _theme.MEDIUM)
            p.setFont(f)
            fm = QFontMetricsF(f)
            col = QColor(t.seg_sel_text) if selected else QColor(t.text2 if i == self._hover else t.text3)
            p.setPen(col)
            x = r.left() + 2.0 + i * segw + (segw - fm.horizontalAdvance(label)) / 2.0
            y = r.center().y() + (fm.ascent() - fm.descent()) / 2.0
            p.drawText(QPointF(x, y), label)
        p.end()


# --------------------------------------------------------------------------
# text helpers
# --------------------------------------------------------------------------

class ElidedLabel(QLabel):
    def __init__(self, text="", size=13, weight=_theme.REGULAR, role="text",
                 align=Qt.AlignLeft, parent=None):
        super().__init__(text, parent)
        self._align = align
        self._role = role
        self.setFont(_theme.font(size, weight))
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)

    def set_role(self, role):
        self._role = role
        self.update()

    def sizeHint(self):
        fm = QFontMetricsF(self.font())
        return QSize(int(fm.horizontalAdvance(self.text())) + 6, int(fm.height()) + 2)

    def minimumSizeHint(self):
        fm = QFontMetricsF(self.font())
        return QSize(0, int(fm.height()) + 2)

    def paintEvent(self, event):
        t = _theme.current()
        col = QColor(getattr(t, self._role, t.text))
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setFont(self.font())
        p.setPen(col)
        fm = QFontMetricsF(self.font())
        avail = max(0.0, self.width() - 1.0)
        s = fm.elidedText(self.text(), Qt.ElideRight, avail)
        tw = fm.horizontalAdvance(s)
        if self._align & Qt.AlignHCenter:
            x = (self.width() - tw) / 2.0
        elif self._align & Qt.AlignRight:
            x = self.width() - tw
        else:
            x = 0.0
        y = (self.height() + fm.ascent() - fm.descent()) / 2.0
        p.drawText(QPointF(x, y), s)
        p.end()


class HLine(QWidget):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setFixedHeight(1)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.fillRect(self.rect(), QColor(t.border_b.red(), t.border_b.green(), t.border_b.blue(), 46))
        p.end()


# --------------------------------------------------------------------------
# search field
# --------------------------------------------------------------------------

class SearchBox(QWidget):
    textChanged = Signal(str)

    def __init__(self, placeholder="Buscar na biblioteca", parent=None):
        super().__init__(parent)
        self.setFixedHeight(38)
        self._focused = False
        self.edit = QLineEdit(self)
        self.edit.setProperty("search", True)
        self.edit.setPlaceholderText(placeholder)
        self.edit.setFont(_theme.font(13, _theme.REGULAR))
        self.edit.setFocusPolicy(Qt.ClickFocus)
        self.edit.setFrame(False)
        self.edit.setAttribute(Qt.WA_MacShowFocusRect, False)
        self.edit.installEventFilter(self)
        self.edit.textChanged.connect(self._on_text)
        self.clear_btn = IconButton("x", 22, 11, "Limpar busca", soft=True)
        self.clear_btn.clicked.connect(self._clear)
        self.clear_btn.hide()

    def _on_text(self, text):
        self.clear_btn.setVisible(bool(text))
        self.textChanged.emit(text)
        self.update()

    def _clear(self):
        self.edit.clear()
        self.edit.setFocus()

    def text(self):
        return self.edit.text()

    def eventFilter(self, obj, event):
        if obj is self.edit:
            if event.type() == QEvent.FocusIn:
                self._focused = True
                self.update()
            elif event.type() == QEvent.FocusOut:
                self._focused = False
                self.update()
            elif event.type() == QEvent.KeyPress and event.key() == Qt.Key_Escape:
                self.edit.clearFocus()
                return True
        return super().eventFilter(obj, event)

    def resizeEvent(self, event):
        self.edit.setGeometry(37, 0, max(10, self.width() - 37 - 34), self.height())
        self.clear_btn.move(self.width() - 29, (self.height() - 22) // 2)

    def mousePressEvent(self, event):
        self.edit.setFocus()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(t.field_bg))
        p.drawRoundedRect(r, 14, 14)
        if self._focused:
            ec = QColor(t.accent)
            ec.setAlpha(190)
        else:
            ec = QColor(t.field_border)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(ec, 1.2))
        p.drawRoundedRect(r, 14, 14)
        icon_col = QColor(t.accent) if self._focused else QColor(t.text3)
        paint_icon(p, "search", QRectF(12, (self.height() - 16) / 2.0, 16, 16), icon_col, 1.9)
        p.end()


# --------------------------------------------------------------------------
# cover art
# --------------------------------------------------------------------------

def _paint_cover_placeholder(p, rect, radius, t, big=True):
    path = QPainterPath()
    path.addRoundedRect(rect, radius, radius)
    p.save()
    p.setClipPath(path)
    g = QLinearGradient(rect.topLeft(), rect.bottomRight())
    if t.dark:
        g.setColorAt(0.0, QColor(48, 62, 122))
        g.setColorAt(0.5, QColor(92, 44, 104))
        g.setColorAt(1.0, QColor(27, 31, 66))
    else:
        g.setColorAt(0.0, QColor(196, 212, 250))
        g.setColorAt(0.5, QColor(242, 208, 228))
        g.setColorAt(1.0, QColor(214, 206, 246))
    p.fillRect(rect, g)
    rg = QRadialGradient(QPointF(rect.left() + rect.width() * 0.22, rect.top() + rect.height() * 0.18),
                         rect.width() * 0.65)
    rg.setColorAt(0.0, QColor(255, 255, 255, 64 if t.dark else 120))
    rg.setColorAt(1.0, QColor(255, 255, 255, 0))
    p.fillRect(rect, rg)
    ic = QColor(255, 255, 255, 220) if t.dark else QColor(60, 50, 100, 160)
    isz = rect.width() * (0.4 if big else 0.5)
    c = rect.center()
    paint_icon(p, "note", QRectF(c.x() - isz / 2.0, c.y() - isz / 2.0, isz, isz), ic,
               1.25 if big else 1.7)
    p.restore()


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


class CoverArt(QWidget):
    def __init__(self, art=272, pad=14, parent=None):
        super().__init__(parent)
        self._art = art
        self._pad = pad
        self._pad_top = 8
        self._pad_bottom = 24
        self._cover = None
        self.setFixedSize(art + 2 * pad, art + self._pad_top + self._pad_bottom)

    def set_cover(self, pm):
        self._cover = pm
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        art = QRectF(self._pad, self._pad_top, self._art, self._art)
        radius = self._art * 0.105
        draw_soft_shadow(p, art, radius, spread=18, dy=10, alpha=min(0.55, t.shadow_alpha + 0.04), steps=10)
        path = QPainterPath()
        path.addRoundedRect(art, radius, radius)
        if self._cover is not None and not self._cover.isNull():
            p.save()
            p.setClipPath(path)
            dpr = max(1.0, float(self.devicePixelRatioF()))
            w, h = art.width(), art.height()
            scaled = self._cover.scaled(max(1, int(round(w * dpr))), max(1, int(round(h * dpr))),
                                        Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
            scaled.setDevicePixelRatio(dpr)
            sw, sh = scaled.width() / dpr, scaled.height() / dpr
            x = art.left() - (sw - w) / 2.0
            y = art.top() - (sh - h) / 2.0
            p.drawPixmap(QPointF(x, y), scaled)
            p.restore()
        else:
            _paint_cover_placeholder(p, art, radius, t, big=True)
        # gloss
        p.save()
        p.setClipPath(path)
        gg = QLinearGradient(art.topLeft(), art.bottomLeft())
        gg.setColorAt(0.0, QColor(255, 255, 255, 46 if t.dark else 90))
        gg.setColorAt(0.38, QColor(255, 255, 255, 6))
        gg.setColorAt(0.62, QColor(255, 255, 255, 0))
        gg.setColorAt(1.0, QColor(255, 255, 255, 20 if t.dark else 34))
        p.fillRect(art, gg)
        p.restore()
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QColor(255, 255, 255, 58 if t.dark else 170), 1.2))
        p.drawPath(path)
        p.end()


class MiniCover(QWidget):
    def __init__(self, side=42, parent=None):
        super().__init__(parent)
        self._side = side
        self._cover = None
        self.setFixedSize(side, side)

    def set_cover(self, pm):
        self._cover = pm
        self.update()

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        radius = 11.0
        if self._cover is not None and not self._cover.isNull():
            _paint_cover_pixmap(p, self._cover, r, radius)
        else:
            _paint_cover_placeholder(p, r, radius, t, big=False)
        path = QPainterPath()
        path.addRoundedRect(r, radius, radius)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QColor(255, 255, 255, 66 if t.dark else 150), 1.0))
        p.drawPath(path)
        p.end()


# --------------------------------------------------------------------------
# playlist
# --------------------------------------------------------------------------

class TrackItem(QWidget):
    playRequested = Signal(int)
    removeRequested = Signal(int)

    def __init__(self, index, track, number, parent=None):
        super().__init__(parent)
        self.index = index
        self.track = track
        self.number = number
        self._active = False
        self._hover = False
        self._phase = 0.0
        self.setFixedHeight(56)
        self.setCursor(Qt.PointingHandCursor)
        self.setAttribute(Qt.WA_Hover, True)
        self.setFocusPolicy(Qt.NoFocus)
        tip = track.title
        if track.artist:
            tip += "\n" + track.artist
        self.setToolTip(tip)

    def set_active(self, on):
        on = bool(on)
        if on != self._active:
            self._active = on
            self.update()

    def set_phase(self, phase):
        self._phase = phase
        if self._active:
            self.update()

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.playRequested.emit(self.index)

    def contextMenuEvent(self, event):
        t = _theme.current()
        menu = QMenu(self)
        menu.setFont(_theme.font(12.5, _theme.MEDIUM))
        menu.setStyleSheet(
            f"QMenu{{background:{t.menu_bg};color:{rgba(t.text)};border:1px solid {rgba(t.border_b)};"
            f"border-radius:10px;padding:5px;}}"
            f"QMenu::item{{padding:7px 20px 7px 14px;border-radius:7px;}}"
            f"QMenu::item:selected{{background:{rgba(t.accent)};color:#ffffff;}}")
        act_play = menu.addAction("Tocar agora")
        act_remove = menu.addAction("Remover da biblioteca")
        chosen = menu.exec(event.globalPos())
        if chosen is act_play:
            self.playRequested.emit(self.index)
        elif chosen is act_remove:
            self.removeRequested.emit(self.index)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.0, 1.0, 0.0, -1.0)
        if self._active:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(t.track_active))
            p.drawRoundedRect(r, 14, 14)
        elif self._hover:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor(t.track_hover))
            p.drawRoundedRect(r, 14, 14)
        h = self.height()
        # leading number or equalizer
        if self._active:
            bw, gap = 2.8, 2.4
            total = 4 * bw + 3 * gap
            bx = 21.0 - total / 2.0
            base_y = h / 2.0 + 8.0
            for i in range(4):
                val = 0.5 + 0.5 * math.sin(self._phase + i * 1.35 + i * i * 0.22)
                bh = 4.0 + 12.0 * val
                p.setPen(Qt.NoPen)
                p.setBrush(QColor(t.accent_hi if t.dark else t.accent))
                p.drawRoundedRect(QRectF(bx + i * (bw + gap), base_y - bh, bw, bh), 1.4, 1.4)
        else:
            f = _theme.font(11.5, _theme.MEDIUM)
            p.setFont(f)
            p.setPen(QColor(t.text3))
            fm = QFontMetricsF(f)
            s = str(self.number)
            p.drawText(QPointF(21.0 - fm.horizontalAdvance(s) / 2.0,
                               h / 2.0 + (fm.ascent() - fm.descent()) / 2.0), s)
        # text block
        x = 44.0
        dur_w = 46.0
        avail = max(10.0, self.width() - x - dur_w - 12.0)
        top = h / 2.0 - 16.0
        tf = _theme.font(13, _theme.DEMI if self._active else _theme.MEDIUM)
        af = _theme.font(11.5, _theme.REGULAR)
        p.setFont(tf)
        p.setPen(QColor(t.text))
        tfm = QFontMetricsF(tf)
        title = tfm.elidedText(self.track.title, Qt.ElideRight, avail)
        p.drawText(QPointF(x, top + tfm.ascent()), title)
        afm = QFontMetricsF(af)
        p.setFont(af)
        p.setPen(QColor(t.text3))
        artist = afm.elidedText(self.track.display_artist, Qt.ElideRight, avail)
        p.drawText(QPointF(x, top + 19.0 + afm.ascent()), artist)
        # duration
        if self.track.duration > 0:
            d = int(round(self.track.duration))
            ds = f"{d // 60}:{d % 60:02d}"
            df = _theme.font(11, _theme.MEDIUM)
            dfm = QFontMetricsF(df)
            p.setFont(df)
            p.setPen(QColor(t.text3))
            p.drawText(QPointF(self.width() - 12.0 - dfm.horizontalAdvance(ds),
                               h / 2.0 + (dfm.ascent() - dfm.descent()) / 2.0), ds)
        p.end()


class PlaylistView(QWidget):
    playRequested = Signal(int)
    removeRequested = Signal(int)

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self._layout = QVBoxLayout(self)
        self._layout.setContentsMargins(0, 0, 4, 6)
        self._layout.setSpacing(2)
        self._layout.addStretch(1)
        self.items = []
        self._tracks = []
        self._active = -1
        self._filter = ""

    def set_tracks(self, tracks):
        while self._layout.count():
            it = self._layout.takeAt(0)
            w = it.widget()
            if w is not None:
                w.setParent(None)
                w.deleteLater()
        self.items = []
        self._tracks = list(tracks)
        for i, tr in enumerate(self._tracks):
            item = TrackItem(i, tr, i + 1)
            item.playRequested.connect(self.playRequested)
            item.removeRequested.connect(self.removeRequested)
            self._layout.addWidget(item)
            self.items.append(item)
        self._layout.addStretch(1)
        self._apply_filter()

    def set_filter(self, text):
        self._filter = (text or "").strip().lower()
        self._apply_filter()

    def _matches(self, tr):
        if not self._filter:
            return True
        hay = f"{tr.title} {tr.artist} {tr.album} {os.path.basename(tr.path)}".lower()
        return all(tok in hay for tok in self._filter.split())

    def _apply_filter(self):
        n = 0
        for item in self.items:
            vis = self._matches(item.track)
            item.setVisible(vis)
            if vis:
                n += 1
                if item.number != n:
                    item.number = n
                    item.update()

    def visible_count(self):
        return sum(1 for it in self.items if self._matches(it.track))

    def set_active(self, index, playing=True):
        self._active = index
        for i, item in enumerate(self.items):
            item.set_active(i == index)

    def active_index(self):
        return self._active

    def set_phase(self, phase):
        if 0 <= self._active < len(self.items):
            self.items[self._active].set_phase(phase)


# --------------------------------------------------------------------------
# appearance panel pieces
# --------------------------------------------------------------------------

class ThumbTile(QWidget):
    picked = Signal(int)
    removeRequested = Signal(int)

    def __init__(self, path, index, active=False, parent=None):
        super().__init__(parent)
        self.index = index
        self._active = active
        self._hover = False
        self._badge_hover = False
        self.setFixedSize(64, 64)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)
        src = load_photo(path, max_side=200)
        self._pm = None
        if src is not None and not src.isNull():
            s = src.scaled(128, 128, Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
            x = max(0, (s.width() - 128) // 2)
            y = max(0, (s.height() - 128) // 2)
            self._pm = s.copy(x, y, 128, 128)

    def _in_badge(self, pos):
        return (pos.x() - (self.width() - 10)) ** 2 + (pos.y() - 10) ** 2 <= 121

    def enterEvent(self, event):
        self._hover = True
        self.update()

    def leaveEvent(self, event):
        self._hover = False
        self._badge_hover = False
        self.update()

    def mouseMoveEvent(self, event):
        b = self._in_badge(event.position())
        if b != self._badge_hover:
            self._badge_hover = b
            self.update()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            if self._in_badge(event.position()):
                self.removeRequested.emit(self.index)
            else:
                self.picked.emit(self.index)

    def paintEvent(self, event):
        t = _theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(3, 3, -3, -3)
        radius = 14.0
        path = QPainterPath()
        path.addRoundedRect(r, radius, radius)
        if self._pm is not None:
            p.save()
            p.setClipPath(path)
            p.drawPixmap(QRectF(r.left(), r.top(), r.width(), r.height()), self._pm,
                         QRectF(0, 0, 128, 128))
            if self._hover and not self._badge_hover:
                p.fillRect(r, QColor(255, 255, 255, 26))
            p.restore()
        else:
            _paint_cover_placeholder(p, r, radius, t, big=False)
        if self._active:
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(t.accent_hi), 2.4))
            p.drawRoundedRect(r.adjusted(1.2, 1.2, -1.2, -1.2), radius - 1.2, radius - 1.2)
            p.setPen(QPen(QColor(255, 255, 255, 70), 1.0))
            p.drawRoundedRect(r, radius, radius)
        else:
            p.setBrush(Qt.NoBrush)
            p.setPen(QPen(QColor(255, 255, 255, 120 if self._hover else 70), 1.2))
            p.drawRoundedRect(r, radius, radius)
        # remove badge
        bc = QPointF(self.width() - 10.0, 10.0)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(20, 20, 28, 220 if self._badge_hover else 160))
        p.drawEllipse(bc, 9.0, 9.0)
        paint_icon(p, "x", QRectF(bc.x() - 5.0, bc.y() - 5.0, 10, 10), QColor(255, 255, 255), 2.6)
        p.end()


class AddTile(QWidget):
    clicked = Signal()

    def __init__(self, parent=None):
        super().__init__(parent)
        self._hover = False
        self.setFixedSize(64, 64)
        self.setCursor(Qt.PointingHandCursor)
        self.setToolTip("Adicionar fotos")
        self.setFocusPolicy(Qt.NoFocus)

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
        r = QRectF(self.rect()).adjusted(3, 3, -3, -3)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(t.chip_hover if self._hover else t.chip))
        p.drawRoundedRect(r, 14, 14)
        pen = QPen(QColor(t.text2 if self._hover else t.text3), 1.4)
        pen.setStyle(Qt.CustomDashLine)
        pen.setDashPattern([3.0, 3.0])
        p.setBrush(Qt.NoBrush)
        p.setPen(pen)
        p.drawRoundedRect(r.adjusted(0.7, 0.7, -0.7, -0.7), 13.3, 13.3)
        c = r.center()
        paint_icon(p, "plus", QRectF(c.x() - 10, c.y() - 10, 20, 20),
                   QColor(t.text if self._hover else t.text2), 2.0)
        p.end()


class AppearancePanel(GlassPanel):
    addRequested = Signal()
    removeRequested = Signal(int)
    clearRequested = Signal()
    pickRequested = Signal(int)
    opacityChanged = Signal(float)
    themePicked = Signal(str)
    closeRequested = Signal()

    def __init__(self, backdrop, parent=None):
        super().__init__(backdrop, radius=24, popover=True, shadow=True, parent=parent)
        self._photos = []
        self._tiles = []
        self._syncing = False
        self.setFixedWidth(352)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(20, 16, 20, 18)
        lay.setSpacing(10)

        head = QHBoxLayout()
        head.setSpacing(6)
        title = make_label("Personalizar", 15.5, _theme.DEMI, "text")
        head.addWidget(title)
        head.addStretch(1)
        close_btn = IconButton("x", 28, 11, "Fechar", soft=True, icon_weight=2.0)
        close_btn.clicked.connect(self.closeRequested)
        head.addWidget(close_btn)
        lay.addLayout(head)
        lay.addSpacing(2)

        row = QHBoxLayout()
        row.setSpacing(6)
        row.addWidget(make_label("Fotos de fundo", 12.5, _theme.DEMI, "text2"))
        row.addStretch(1)
        self._count = make_label("", 11.5, _theme.REGULAR, "text3")
        row.addWidget(self._count)
        lay.addLayout(row)

        self._scroll = QScrollArea(self)
        self._scroll.setProperty("scrollable", True)
        self._scroll.setFrameShape(QFrame.NoFrame)
        self._scroll.setWidgetResizable(False)
        self._scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self._scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        self._scroll.setFixedHeight(80)
        self._scroll.viewport().setAutoFillBackground(False)
        self._scroll.setAttribute(Qt.WA_TranslucentBackground, True)
        self._strip = QWidget()
        self._strip.setAttribute(Qt.WA_TranslucentBackground, True)
        self._strip_lay = QHBoxLayout(self._strip)
        self._strip_lay.setContentsMargins(0, 0, 0, 6)
        self._strip_lay.setSpacing(8)
        self._strip_lay.setAlignment(Qt.AlignLeft | Qt.AlignTop)
        self._scroll.setWidget(self._strip)
        lay.addWidget(self._scroll)

        brow = QHBoxLayout()
        brow.setSpacing(8)
        self._pick_btn = PillButton("Escolher fotos", icon="photo", style="glass", height=36,
                                    icon_size=15, font_size=12.5)
        self._pick_btn.clicked.connect(self.addRequested)
        brow.addWidget(self._pick_btn)
        self._clear_btn = PillButton("Remover todas", icon="trash", style="glass", height=36,
                                     icon_size=14, font_size=12.5)
        self._clear_btn.clicked.connect(self.clearRequested)
        brow.addWidget(self._clear_btn)
        brow.addStretch(1)
        lay.addLayout(brow)
        lay.addSpacing(4)

        orow = QHBoxLayout()
        orow.setSpacing(8)
        orow.addWidget(make_label("Opacidade da foto", 12.5, _theme.MEDIUM, "text2"))
        orow.addStretch(1)
        self._opacity_val = make_label("55%", 12.5, _theme.DEMI, "text")
        orow.addWidget(self._opacity_val)
        lay.addLayout(orow)
        self._opacity_slider = GlassSlider(use_accent=True, height=26, track_h=6, knob_r=7.5,
                                           expand_knob=True)
        self._opacity_slider.valueChanged.connect(self._on_opacity)
        lay.addWidget(self._opacity_slider)
        lay.addWidget(HLine())
        lay.addSpacing(2)

        trow = QHBoxLayout()
        trow.setSpacing(8)
        trow.addWidget(make_label("Tema", 12.5, _theme.MEDIUM, "text2"))
        trow.addStretch(1)
        self._seg = SegmentedControl(["Escuro", "Claro"], width=164, height=32)
        self._seg.changed.connect(self._on_seg)
        trow.addWidget(self._seg)
        lay.addLayout(trow)
        self._hint = make_label("As fotos alternam sozinhas a cada 45 s.", 11, _theme.REGULAR, "text3")
        lay.addSpacing(2)
        lay.addWidget(self._hint)
        self.set_opacity(0.55)
        self._refresh_controls()

    # -- state setters ---------------------------------------------------
    def set_photos(self, photos, index):
        self._photos = list(photos)
        while self._strip_lay.count():
            it = self._strip_lay.takeAt(0)
            w = it.widget()
            if w is not None:
                w.setParent(None)
                w.deleteLater()
        self._tiles = []
        add = AddTile()
        add.clicked.connect(self.addRequested)
        self._strip_lay.addWidget(add)
        for i, path in enumerate(self._photos):
            tile = ThumbTile(path, i, active=(i == index))
            tile.picked.connect(self.pickRequested)
            tile.removeRequested.connect(self.removeRequested)
            self._strip_lay.addWidget(tile)
            self._tiles.append(tile)
        self._strip.adjustSize()
        self._strip.setFixedWidth(max(312, 64 * (1 + len(self._photos)) + 8 * len(self._photos)))
        self._count.setText("" if not self._photos else
                            ("1 foto" if len(self._photos) == 1 else f"{len(self._photos)} fotos"))
        self._hint.setText("As fotos alternam sozinhas a cada 45 s." if len(self._photos) > 1 else
                           "Escolha uma foto para decorar o fundo.")
        self._refresh_controls()

    def set_active_photo(self, index):
        for i, tile in enumerate(self._tiles):
            act = (i == index)
            if tile._active != act:
                tile._active = act
                tile.update()

    def set_opacity(self, value):
        self._syncing = True
        self._opacity_slider.set_value(value)
        self._opacity_val.setText(f"{int(round(value * 100))}%")
        self._syncing = False

    def set_theme_name(self, name):
        self._seg.set_index(0 if name == "dark" else 1)

    def _refresh_controls(self):
        has = bool(self._photos)
        self._clear_btn.set_enabled(has)
        self._opacity_slider.set_enabled(has)

    def _on_opacity(self, value):
        self._opacity_val.setText(f"{int(round(value * 100))}%")
        if not self._syncing:
            self.opacityChanged.emit(float(value))

    def _on_seg(self, idx):
        self.themePicked.emit("dark" if idx == 0 else "light")
