"""Color palette and typography for Lumen. Dark and light liquid-glass themes."""

from dataclasses import dataclass, replace
from PySide6.QtGui import QColor, QFont, QFontDatabase

FONT_FAMILY = "Segoe UI"


def c(r, g, b, a=255):
    return QColor(r, g, b, a)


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


DARK = Theme(
    name="dark",
    dark=True,
    text=c(255, 255, 255),
    text2=c(255, 255, 255, 172),
    text3=c(255, 255, 255, 112),
    accent=c(255, 59, 92),
    accent_hi=c(255, 122, 144),
    accent2=c(255, 45, 85),
    glass_top=c(16, 18, 36, 104),
    glass_bot=c(16, 18, 36, 60),
    glass_hi_top=c(255, 255, 255, 24),
    glass_hi_bot=c(255, 255, 255, 5),
    pop_top=c(20, 22, 42, 196),
    pop_bot=c(20, 22, 42, 160),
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
    veil_top=c(6, 8, 20, 72),
    veil_bot=c(6, 8, 20, 128),
    shadow_alpha=0.46,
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
    glass_top=c(255, 255, 255, 164),
    glass_bot=c(255, 255, 255, 108),
    glass_hi_top=c(255, 255, 255, 96),
    glass_hi_bot=c(255, 255, 255, 18),
    pop_top=c(255, 255, 255, 226),
    pop_bot=c(255, 255, 255, 198),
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
    veil_top=c(250, 250, 255, 76),
    veil_bot=c(242, 242, 252, 118),
    shadow_alpha=0.20,
    scroll_handle="rgba(0,0,0,0.22)",
    menu_bg="#f4f5fa",
)

_current = DARK


def current():
    return _current


def set_theme(name):
    global _current
    _current = DARK if name == "dark" else LIGHT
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
