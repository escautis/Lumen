"""Fedra Music color palette and typography.

The default look is monochrome (black & white): graphite glass surfaces on
dark mode and clean white glass on light mode. Colored accents remain available
from Settings as an optional touch.
"""

from dataclasses import dataclass, replace

from PySide6.QtGui import QColor, QFont, QFontDatabase

DEFAULT_ACCENT = "#F2F2F3"

ACCENT_PRESETS = [
    ("Preto e branco", DEFAULT_ACCENT),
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


def color_alpha(color, alpha):
    out = QColor(color)
    out.setAlpha(max(0, min(255, int(round(alpha)))))
    return out


def is_neutral_accent(value):
    """True for grayscale accents (the default black & white identity)."""
    qc = QColor(normalize_accent(value))
    if not qc.isValid():
        return True
    return (max(qc.red(), qc.green(), qc.blue()) - min(qc.red(), qc.green(), qc.blue())) <= 20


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
    window_bg=c(9, 9, 11),
    surface=c(20, 20, 22),
    surface_alt=c(27, 27, 30),
    surface_hover=c(34, 34, 37),
    surface_active=c(43, 43, 47),
    bar_bg=c(12, 12, 14),
    input_bg=c(28, 28, 31),
    border=c(42, 42, 46),
    border_strong=c(64, 64, 69),
    text=c(245, 245, 246),
    text2=c(182, 182, 187),
    text3=c(124, 124, 131),
    accent=QColor(DEFAULT_ACCENT),
    accent_hi=c(255, 255, 255),
    accent_soft=c(255, 255, 255, 36),
    on_accent=c(17, 17, 19),
    play_bg=c(245, 245, 246),
    play_fg=c(17, 17, 19),
    track_idle=c(48, 48, 52),
    menu_bg="#19191C",
    scroll_thumb=c(70, 70, 76),
    scroll_hover=c(104, 104, 112),
    danger=c(240, 100, 104),
)

LIGHT = Theme(
    name="light",
    dark=False,
    window_bg=c(244, 244, 245),
    surface=c(255, 255, 255),
    surface_alt=c(246, 246, 247),
    surface_hover=c(237, 237, 239),
    surface_active=c(226, 226, 229),
    bar_bg=c(250, 250, 250),
    input_bg=c(240, 240, 242),
    border=c(223, 223, 226),
    border_strong=c(198, 198, 202),
    text=c(20, 20, 22),
    text2=c(86, 86, 92),
    text3=c(134, 134, 141),
    accent=QColor(DEFAULT_ACCENT),
    accent_hi=c(48, 48, 52),
    accent_soft=c(0, 0, 0, 22),
    on_accent=c(255, 255, 255),
    play_bg=c(22, 22, 24),
    play_fg=c(250, 250, 250),
    track_idle=c(216, 216, 219),
    menu_bg="#FFFFFF",
    scroll_thumb=c(196, 196, 200),
    scroll_hover=c(152, 152, 158),
    danger=c(208, 58, 62),
)


def _derive(base, accent_hex):
    acc = QColor(normalize_accent(accent_hex))
    if is_neutral_accent(accent_hex):
        if base.dark:
            acc = QColor("#F2F2F3")
            acc_hi = QColor("#FFFFFF")
            acc_soft = QColor(255, 255, 255, 38)
            on_acc = QColor(17, 17, 19)
        else:
            acc = QColor("#17171A")
            acc_hi = QColor("#303034")
            acc_soft = QColor(0, 0, 0, 24)
            on_acc = QColor(255, 255, 255)
        return replace(base, accent=acc, accent_hi=acc_hi, accent_soft=acc_soft, on_accent=on_acc)
    if not base.dark and luminance(acc) > 0.62:
        acc = mix(acc, QColor(22, 22, 26), 0.34)
    acc_hi = mix(acc, QColor(255, 255, 255), 0.24 if base.dark else 0.12)
    acc_soft = QColor(acc.red(), acc.green(), acc.blue(), 44 if base.dark else 28)
    on_acc = QColor(18, 18, 20) if luminance(acc) > 0.66 else QColor(255, 255, 255)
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
