"""Color palette and typography for Lumen. Dark and light liquid-glass themes."""

from dataclasses import dataclass, field, replace
from PySide6.QtGui import QColor, QFont, QFontDatabase

FONT_FAMILY = "Segoe UI"
DEFAULT_TINT = 0.20
MAX_TINT = 0.60

# (label, hex) - empty hex means the theme's native accent (rose)
ACCENT_PRESETS = (
    ("Rosa", ""),
    ("Laranja", "#ff8a1f"),
    ("Amarelo", "#f2b705"),
    ("Verde", "#2fbf71"),
    ("Azul", "#2f8bff"),
    ("Roxo", "#a259f7"),
    ("Ciano", "#17b8d4"),
)


def c(r, g, b, a=255):
    return QColor(r, g, b, a)


def mix(a, b, k):
    """Blend two colors (b at weight k)."""
    a, b = QColor(a), QColor(b)
    k = max(0.0, min(1.0, float(k)))
    return QColor(
        int(round(a.red() + (b.red() - a.red()) * k)),
        int(round(a.green() + (b.green() - a.green()) * k)),
        int(round(a.blue() + (b.blue() - a.blue()) * k)),
        int(round(a.alpha() + (b.alpha() - a.alpha()) * k)),
    )


def luminance(color):
    q = QColor(color)

    def lin(v):
        v = v / 255.0
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

    return 0.2126 * lin(q.red()) + 0.7152 * lin(q.green()) + 0.0722 * lin(q.blue())


@dataclass(frozen=True)
class Theme:
    name: str
    dark: bool
    text: QColor
    text2: QColor
    text3: QColor
    accent: QColor
    accent_hi: QColor
    accent2: QColor
    glass_top: QColor
    glass_bot: QColor
    glass_hi_top: QColor
    glass_hi_bot: QColor
    pop_top: QColor
    pop_bot: QColor
    border_a: QColor
    border_b: QColor
    chip: QColor
    chip_hover: QColor
    chip_active: QColor
    track_hover: QColor
    track_active: QColor
    field_bg: QColor
    field_border: QColor
    slider_bg: QColor
    knob: QColor
    seg_bg: QColor
    seg_sel: QColor
    seg_sel_text: QColor
    close_hover: QColor
    veil_top: QColor
    veil_bot: QColor
    shadow_alpha: float
    scroll_handle: str
    menu_bg: str
    tint: float = DEFAULT_TINT
    on_accent: QColor = field(default_factory=lambda: QColor(255, 255, 255))


DARK = Theme(
    name="dark",
    dark=True,
    text=c(255, 255, 255),
    text2=c(255, 255, 255, 172),
    text3=c(255, 255, 255, 112),
    accent=c(255, 59, 92),
    accent_hi=c(255, 122, 144),
    accent2=c(255, 45, 85),
    # lower glass alpha so the wallpaper photo shows through more
    glass_top=c(16, 18, 36, 58),
    glass_bot=c(16, 18, 36, 30),
    glass_hi_top=c(255, 255, 255, 22),
    glass_hi_bot=c(255, 255, 255, 4),
    pop_top=c(18, 20, 38, 168),
    pop_bot=c(18, 20, 38, 132),
    border_a=c(255, 255, 255, 128),
    border_b=c(255, 255, 255, 24),
    chip=c(255, 255, 255, 22),
    chip_hover=c(255, 255, 255, 46),
    chip_active=c(255, 255, 255, 66),
    track_hover=c(255, 255, 255, 20),
    track_active=c(255, 255, 255, 42),
    field_bg=c(0, 0, 0, 70),
    field_border=c(255, 255, 255, 30),
    slider_bg=c(255, 255, 255, 44),
    knob=c(255, 255, 255),
    seg_bg=c(0, 0, 0, 74),
    seg_sel=c(255, 255, 255, 58),
    seg_sel_text=c(255, 255, 255),
    close_hover=c(255, 59, 48, 235),
    veil_top=c(6, 8, 20, 44),
    veil_bot=c(6, 8, 20, 74),
    shadow_alpha=0.52,
    scroll_handle="rgba(255,255,255,0.24)",
    menu_bg="#1d2036",
)

LIGHT = Theme(
    name="light",
    dark=False,
    text=c(22, 23, 30),
    text2=c(22, 23, 30, 164),
    text3=c(22, 23, 30, 112),
    accent=c(255, 55, 95),
    accent_hi=c(255, 106, 132),
    accent2=c(255, 45, 85),
    glass_top=c(255, 255, 255, 110),
    glass_bot=c(255, 255, 255, 64),
    glass_hi_top=c(255, 255, 255, 84),
    glass_hi_bot=c(255, 255, 255, 16),
    pop_top=c(255, 255, 255, 204),
    pop_bot=c(255, 255, 255, 170),
    border_a=c(255, 255, 255, 240),
    border_b=c(255, 255, 255, 96),
    chip=c(255, 255, 255, 112),
    chip_hover=c(255, 255, 255, 170),
    chip_active=c(255, 255, 255, 205),
    track_hover=c(255, 255, 255, 100),
    track_active=c(255, 255, 255, 158),
    field_bg=c(255, 255, 255, 128),
    field_border=c(255, 255, 255, 185),
    slider_bg=c(0, 0, 0, 32),
    knob=c(255, 255, 255),
    seg_bg=c(0, 0, 0, 30),
    seg_sel=c(255, 255, 255, 240),
    seg_sel_text=c(22, 23, 30),
    close_hover=c(255, 59, 48, 235),
    veil_top=c(250, 250, 255, 122),
    veil_bot=c(242, 242, 252, 54),
    shadow_alpha=0.24,
    scroll_handle="rgba(0,0,0,0.22)",
    menu_bg="#f4f5fa",
)


def normalize_accent(value):
    """Return '#rrggbb' or '' when the value is empty / invalid."""
    if not value:
        return ""
    s = str(value).strip()
    if not s.startswith("#"):
        s = "#" + s
    if len(s) == 4:
        s = "#" + "".join(ch * 2 for ch in s[1:])
    q = QColor(s)
    if not q.isValid():
        return ""
    return "#%02x%02x%02x" % (q.red(), q.green(), q.blue())


def native_accent(theme_name):
    return QColor(DARK.accent if theme_name != "light" else LIGHT.accent)


def _derive(base, accent_hex, tint):
    if accent_hex:
        acc = QColor(accent_hex)
        hi = mix(acc, QColor(255, 255, 255), 0.30 if base.dark else 0.24)
        lo = mix(acc, QColor(0, 0, 0), 0.16)
    else:
        acc, hi, lo = QColor(base.accent), QColor(base.accent_hi), QColor(base.accent2)
    mid = mix(hi, lo, 0.5)
    on = QColor(18, 19, 26) if luminance(mid) > 0.56 else QColor(255, 255, 255)
    border_a = QColor(acc)
    border_a.setAlpha(max(0, min(255, int(round(255 * tint)))))
    border_b = QColor(acc)
    border_b.setAlpha(max(0, min(255, int(round(255 * tint * 0.38)))))
    return replace(base, accent=acc, accent_hi=hi, accent2=lo, tint=tint, on_accent=on,
                   border_a=border_a, border_b=border_b)


_current = _derive(DARK, "", DEFAULT_TINT)
_theme_name = "dark"
_accent_hex = ""
_border_tint = DEFAULT_TINT
_revision = 0


def current():
    return _current


def revision():
    return _revision


def accent_hex():
    return _accent_hex


def border_tint():
    return _border_tint


def set_theme(name, accent=None, tint=None):
    """Apply theme name plus optional custom accent (#hex or '') and glass border tint."""
    global _current, _theme_name, _accent_hex, _border_tint, _revision
    name = "dark" if name == "dark" else "light"
    acc = normalize_accent(accent if accent is not None else "")
    try:
        tv = DEFAULT_TINT if tint is None else float(tint)
    except Exception:
        tv = DEFAULT_TINT
    tv = max(0.0, min(MAX_TINT, tv))
    changed = (name != _theme_name or acc != _accent_hex or abs(tv - _border_tint) > 1e-4)
    _theme_name, _accent_hex, _border_tint = name, acc, tv
    if changed or _current.name != name:
        _current = _derive(DARK if name == "dark" else LIGHT, acc, tv)
        _revision += 1
    return _current


def font(size, weight=QFont.Weight.Normal, spacing=None):
    f = QFont(FONT_FAMILY)
    f.setPixelSize(int(round(size)))
    f.setWeight(weight)
    if spacing is not None:
        f.setLetterSpacing(QFont.AbsoluteSpacing, spacing)
    f.setHintingPreference(QFont.PreferNoHinting)
    return f


def init_fonts():
    global FONT_FAMILY
    fams = set(QFontDatabase.families())
    for cand in ("Segoe UI Variable Display", "Segoe UI Variable Text", "Segoe UI", "Inter", "Arial"):
        if cand in fams:
            FONT_FAMILY = cand
            break


MEDIUM = QFont.Weight.Medium
DEMI = QFont.Weight.DemiBold
BOLD = QFont.Weight.Bold
REGULAR = QFont.Weight.Normal
