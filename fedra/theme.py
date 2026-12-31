"""Fedra Music color palette and typography.

Default dark theme uses matte obsidian surfaces with electric violet accents.
An optional clean light theme is also available from Settings.
"""

from dataclasses import dataclass, replace

from PySide6.QtGui import QColor, QFont, QFontDatabase

DEFAULT_ACCENT = "#8E72F2"

ACCENT_PRESETS = [
    ("Violeta", "#8E72F2"),
    ("Lavanda", "#B197FC"),
    ("Azul", "#5B9DF8"),
    ("Ciano", "#38BDF8"),
    ("Verde", "#3DD598"),
    ("Rosa", "#F472B6"),
    ("Coral", "#FB7185"),
    ("Âmbar", "#F5B14C"),
]


def c(r, g, b, a=255):
    return QColor(int(r), int(g), int(b), int(a))


def mix(a, b, k):
    k = max(0.0, min(1.0, float(k)))
    return QColor(
        int(round(a.red() + (b.red() - a.red()) * k)),
        int(round(a.green() + (b.green() - a.green()) * k)),
        int(round(a.blue() + (b.blue() - a.blue()) * k)),
        int(round(a.alpha() + (b.alpha() - a.alpha()) * k)),
    )


def luminance(color):
    qc = QColor(color)
    return 0.2126 * qc.redF() + 0.7152 * qc.greenF() + 0.0722 * qc.blueF()


def normalize_accent(value):
    s = str(value or "").strip()
    if not s:
        return DEFAULT_ACCENT
    qc = QColor(s)
    return qc.name().upper() if qc.isValid() else DEFAULT_ACCENT


@dataclass(frozen=True)
class Theme:
    name: str
    dark: bool
    window_bg: QColor
    surface: QColor
    surface_alt: QColor
    surface_hover: QColor
    surface_active: QColor
    bar_bg: QColor
    input_bg: QColor
    border: QColor
    border_strong: QColor
    text: QColor
    text2: QColor
    text3: QColor
    accent: QColor
    accent_hi: QColor
    accent_soft: QColor
    on_accent: QColor
    play_bg: QColor
    play_fg: QColor
    track_idle: QColor
    menu_bg: str
    scroll_thumb: QColor
    scroll_hover: QColor
    danger: QColor


DARK = Theme(
    name="dark",
    dark=True,
    window_bg=c(12, 11, 16),
    surface=c(21, 20, 27),
    surface_alt=c(27, 25, 34),
    surface_hover=c(33, 31, 42),
    surface_active=c(42, 39, 54),
    bar_bg=c(14, 13, 19),
    input_bg=c(27, 26, 34),
    border=c(40, 38, 50),
    border_strong=c(58, 55, 72),
    text=c(242, 241, 247),
    text2=c(176, 172, 189),
    text3=c(116, 112, 132),
    accent=QColor(DEFAULT_ACCENT),
    accent_hi=c(174, 152, 252),
    accent_soft=c(142, 114, 242, 42),
    on_accent=c(255, 255, 255),
    play_bg=c(244, 243, 248),
    play_fg=c(18, 16, 24),
    track_idle=c(46, 44, 58),
    menu_bg="#1B1923",
    scroll_thumb=c(64, 60, 78),
    scroll_hover=c(96, 90, 118),
    danger=c(239, 98, 115),
)

LIGHT = Theme(
    name="light",
    dark=False,
    window_bg=c(243, 242, 247),
    surface=c(255, 255, 255),
    surface_alt=c(245, 244, 250),
    surface_hover=c(236, 234, 245),
    surface_active=c(227, 223, 242),
    bar_bg=c(250, 249, 253),
    input_bg=c(238, 236, 244),
    border=c(220, 217, 230),
    border_strong=c(195, 190, 210),
    text=c(24, 22, 32),
    text2=c(84, 79, 102),
    text3=c(132, 127, 150),
    accent=c(109, 74, 226),
    accent_hi=c(136, 104, 240),
    accent_soft=c(109, 74, 226, 28),
    on_accent=c(255, 255, 255),
    play_bg=c(22, 20, 30),
    play_fg=c(248, 247, 252),
    track_idle=c(212, 208, 224),
    menu_bg="#FFFFFF",
    scroll_thumb=c(190, 185, 208),
    scroll_hover=c(150, 142, 178),
    danger=c(212, 54, 76),
)


def _derive(base, accent_hex):
    acc = QColor(normalize_accent(accent_hex))
    if not base.dark and luminance(acc) > 0.62:
        acc = mix(acc, QColor(36, 28, 70), 0.34)
    acc_hi = mix(acc, QColor(255, 255, 255), 0.24 if base.dark else 0.12)
    acc_soft = QColor(acc.red(), acc.green(), acc.blue(), 44 if base.dark else 28)
    on_acc = QColor(18, 16, 24) if luminance(acc) > 0.66 else QColor(255, 255, 255)
    return replace(base, accent=acc, accent_hi=acc_hi, accent_soft=acc_soft, on_accent=on_acc)


_current = _derive(DARK, DEFAULT_ACCENT)
_accent_hex = DEFAULT_ACCENT
_revision = 0


def current():
    return _current


def revision():
    return _revision


def accent_hex():
    return _accent_hex


def set_theme(name, accent=None):
    global _current, _accent_hex, _revision
    if name not in ("dark", "light"):
        name = "dark"
    if accent is not None:
        _accent_hex = normalize_accent(accent)
    base = DARK if name == "dark" else LIGHT
    _current = _derive(base, _accent_hex)
    _revision += 1
    return _current


_FAMILY = "Segoe UI"
REGULAR = QFont.Weight.Normal
MEDIUM = QFont.Weight.Medium
DEMI = QFont.Weight.DemiBold
BOLD = QFont.Weight.Bold


def init_fonts():
    global _FAMILY
    families = set(QFontDatabase.families())
    for cand in ("Segoe UI Variable Text", "Segoe UI Variable", "Inter", "Segoe UI"):
        if cand in families:
            _FAMILY = cand
            return


def font(size, weight=REGULAR, spacing=None):
    f = QFont(_FAMILY)
    f.setPixelSize(max(9, int(round(size))))
    f.setWeight(weight)
    f.setHintingPreference(QFont.HintingPreference.PreferNoHinting)
    if spacing is not None:
        f.setLetterSpacing(QFont.SpacingType.AbsoluteSpacing, float(spacing))
    return f
