"""Background photo + frosted glass backdrop support.

The window paints a cover-fitted photo behind the glass panels. Panels ask this
module for the blurred version of the photo underneath their own rectangle, so
the result is a real frosted/translucent glass ("liquid glass") look without
any GPU shader or expensive per-frame blur.
"""

from PySide6.QtCore import QPoint, QRectF, Qt
from PySide6.QtGui import QColor, QImage, QImageReader, QLinearGradient, QPainter, QPixmap

MAX_PHOTO_SIDE = 2400
MAX_BLUR_SIDE = 1400


def _clamp01(value, default=0.0):
    try:
        return max(0.0, min(1.0, float(value)))
    except Exception:
        return float(default)


def _draw_cover(painter, target, pix):
    """Draw pixmap covering target rect, preserving aspect (center crop)."""
    tw, th = target.width(), target.height()
    pw, ph = pix.width(), pix.height()
    if tw <= 0 or th <= 0 or pw <= 0 or ph <= 0:
        return
    scale = max(tw / float(pw), th / float(ph))
    sw = tw / scale
    sh = th / scale
    sx = max(0.0, (pw - sw) / 2.0)
    sy = max(0.0, (ph - sh) / 2.0)
    painter.drawPixmap(target, pix, QRectF(sx, sy, sw, sh))


def _blur_pixmap(pix, radius=24.0):
    """Gaussian-like blur for the frosted panels (Pillow when available)."""
    try:
        from PIL import Image, ImageFilter

        img = pix.toImage().convertToFormat(QImage.Format.Format_RGBA8888)
        w, h = img.width(), img.height()
        bpl = img.bytesPerLine()
        raw = bytes(img.constBits())
        if bpl != w * 4:
            raw = b"".join(raw[y * bpl:y * bpl + w * 4] for y in range(h))
        pil = Image.frombuffer("RGBA", (w, h), raw, "raw", "RGBA", 0, 1).copy()
        pil = pil.filter(ImageFilter.GaussianBlur(radius=float(radius)))
        data = pil.tobytes()
        qimg = QImage(data, w, h, w * 4, QImage.Format.Format_RGBA8888).copy()
        out = QPixmap.fromImage(qimg)
        if not out.isNull():
            return out
    except Exception:
        pass
    try:
        w, h = max(1, pix.width()), max(1, pix.height())
        k = 14
        small = pix.scaled(max(1, w // k), max(1, h // k), Qt.AspectRatioMode.IgnoreAspectRatio,
                           Qt.TransformationMode.SmoothTransformation)
        return small.scaled(w, h, Qt.AspectRatioMode.IgnoreAspectRatio,
                            Qt.TransformationMode.SmoothTransformation)
    except Exception:
        return pix


class Backdrop:
    def __init__(self):
        self._photo = None
        self._blur = None
        self._photo_path = ""
        self._fit = None
        self._fit_size = (0, 0)
        self._photo_opacity = 0.55
        self._surface_opacity = 0.80
        self._error = ""

    # ------------------------------------------------------------ state
    @property
    def photo_path(self):
        return self._photo_path

    @property
    def error(self):
        return self._error

    def has_photo(self):
        return self._photo is not None and not self._photo.isNull()

    def has_glass_photo(self):
        return self.has_photo() and self._photo_opacity > 0.004 and self._surface_opacity < 0.995

    def photo_opacity(self):
        return self._photo_opacity

    def surface_opacity(self):
        return self._surface_opacity

    def set_photo(self, path):
        """Load a background photo from disk. Returns True on success."""
        self._error = ""
        self._photo = None
        self._blur = None
        self._photo_path = ""
        self._invalidate_fit()
        if not path:
            return False
        try:
            reader = QImageReader(str(path))
            reader.setAutoTransform(True)
            size = reader.size()
            if size.isValid() and max(size.width(), size.height()) > MAX_PHOTO_SIDE:
                scaled = size.scaled(MAX_PHOTO_SIDE, MAX_PHOTO_SIDE, Qt.AspectRatioMode.KeepAspectRatio)
                reader.setScaledSize(scaled)
            img = reader.read()
            if img.isNull():
                self._error = str(reader.errorString() or "Imagem inválida")
                return False
            pm = QPixmap.fromImage(img)
            blur_base = pm
            if max(pm.width(), pm.height()) > MAX_BLUR_SIDE:
                blur_base = pm.scaled(MAX_BLUR_SIDE, MAX_BLUR_SIDE, Qt.AspectRatioMode.KeepAspectRatio,
                                      Qt.TransformationMode.SmoothTransformation)
            self._photo = pm
            self._blur = _blur_pixmap(blur_base, 24.0)
            self._photo_path = str(path)
            return True
        except Exception as exc:
            self._error = str(exc)
            self._photo = None
            self._blur = None
            self._photo_path = ""
            return False

    def set_photo_opacity(self, value):
        self._photo_opacity = _clamp01(value, 0.55)

    def set_surface_opacity(self, value):
        new = _clamp01(value, 0.80)
        if abs(new - self._surface_opacity) > 1e-4:
            self._surface_opacity = new

    def configure(self, photo_path="", photo_opacity=0.55, surface_opacity=0.80):
        self.set_photo_opacity(photo_opacity)
        self.set_surface_opacity(surface_opacity)
        if photo_path:
            self.set_photo(photo_path)
        else:
            self.set_photo("")

    # ------------------------------------------------------------ painting
    def paint_window(self, painter, rect, theme):
        """Fill base color then draw the cover-fitted photo + legibility veil."""
        r = QRectF(rect)
        painter.fillRect(r, theme.window_bg)
        if not self.has_photo() or self._photo_opacity <= 0.004:
            return
        painter.save()
        painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
        painter.setOpacity(self._photo_opacity)
        _draw_cover(painter, r, self._photo)
        painter.setOpacity(1.0)

        # Soft theme veil so text stays readable even at 100% photo opacity.
        grad = QLinearGradient(0.0, r.top(), 0.0, r.bottom())
        if theme.dark:
            top, mid, bot = QColor(5, 5, 7, 92), QColor(5, 5, 7, 44), QColor(5, 5, 7, 128)
        else:
            top, mid, bot = QColor(248, 248, 250, 78), QColor(248, 248, 250, 34), QColor(248, 248, 250, 108)
        grad.setColorAt(0.0, top)
        grad.setColorAt(0.45, mid)
        grad.setColorAt(1.0, bot)
        painter.fillRect(r, grad)
        painter.restore()

    def _invalidate_fit(self):
        self._fit = None
        self._fit_size = (0, 0)

    def _glass_fit(self, size):
        w, h = int(size.width()), int(size.height())
        if self._blur is None or self._blur.isNull() or w <= 0 or h <= 0:
            return None
        if self._fit is not None and self._fit_size == (w, h):
            return self._fit
        scaled = self._blur.scaled(w, h, Qt.AspectRatioMode.KeepAspectRatioByExpanding,
                                   Qt.TransformationMode.SmoothTransformation)
        sw, sh = scaled.width(), scaled.height()
        x = max(0, (sw - w) // 2)
        y = max(0, (sh - h) // 2)
        self._fit = scaled.copy(x, y, min(w, sw), min(h, sh))
        self._fit_size = (w, h)
        return self._fit

    def paint_glass(self, painter, widget, target_rect, clip_path, theme, tint_color, alpha):
        """Paint frosted backdrop under a translucent panel (call before tint)."""
        if alpha >= 0.994 or not self.has_glass_photo():
            return
        try:
            window = widget.window()
            if window is None:
                return
            fit = self._glass_fit(window.size())
            if fit is None or fit.isNull():
                return
            pt = widget.mapTo(window, QPoint(0, 0))
            src = QRectF(float(pt.x()), float(pt.y()), float(widget.width()), float(widget.height()))
            painter.save()
            painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform, True)
            painter.setClipPath(clip_path, Qt.ClipOperation.IntersectClip)
            painter.drawPixmap(QRectF(target_rect), fit, src)
            painter.restore()
        except Exception:
            pass


backdrop = Backdrop()
