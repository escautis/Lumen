"""Lumen - offline music player with translucent blurred UI."""

import ctypes
import os
import random
import sys
import time

from PySide6.QtCore import (QEvent, QPoint, QPointF, QRectF, QSize, Qt, QThread, QTimer, QUrl, Signal)
from PySide6.QtGui import (QBrush, QColor, QCursor, QGuiApplication, QIcon, QLinearGradient, QPainter,
                           QPainterPath, QPen, QPixmap)
from PySide6.QtMultimedia import QMediaPlayer
from PySide6.QtWidgets import (QApplication, QFileDialog, QFrame, QHBoxLayout, QLabel, QLineEdit,
                               QMenu, QSizePolicy, QScrollArea, QStackedLayout, QSystemTrayIcon,
                               QVBoxLayout, QWidget)

from lumen import APP_NAME, theme
from lumen.audio import (AudioEngine, EQ_PRESET_GAINS, EQ_PRESET_KEYS, EQ_PRESET_LABELS,
                         FILTER_DELAY_MS, clamp_gains)
from lumen.backdrop import Backdrop
from lumen.icons import paint_icon
from lumen.library import AUDIO_EXTS, IMAGE_EXTS, SORT_MODES, Store, cover_for, lyrics_for, read_track
from lumen.widgets import (AppearancePanel, ElidedLabel, EQPanel, GlassPanel, GlassSlider, IconButton,
                           LyricsStage, MiniCover, PillButton, PlayButton, PlaylistView, SearchBox,
                           SidebarResizeHandle, apply_theme, draw_soft_shadow, make_label, rgba)


def resource_path(rel):
    base = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
    return os.path.join(base, rel)


def fmt_time(seconds):
    s = max(0, int(seconds))
    if s >= 3600:
        return f"{s // 3600}:{(s % 3600) // 60:02d}:{s % 60:02d}"
    return f"{s // 60}:{s % 60:02d}"


def norm_key(path):
    return os.path.normcase(os.path.abspath(path))


class ScanWorker(QThread):
    done = Signal(list)

    def __init__(self, paths, parent=None):
        super().__init__(parent)
        self._paths = list(paths)

    def run(self):
        out = []
        for p in self._paths:
            try:
                out.append(read_track(p))
            except Exception:
                pass
        self.done.emit(out)


class BrandMark(QWidget):
    def __init__(self, side=26, parent=None):
        super().__init__(parent)
        self._side = side
        self.setFixedSize(side, side)

    def paintEvent(self, event):
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = self._side * 0.3
        path = QPainterPath()
        path.addRoundedRect(r, rad, rad)
        g = QLinearGradient(r.topLeft(), r.bottomRight())
        g.setColorAt(0.0, QColor(t.accent_hi))
        g.setColorAt(1.0, QColor(t.accent2))
        p.fillPath(path, g)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QColor(255, 255, 255, 80), 1.0))
        p.drawPath(path)
        s = self._side * 0.62
        c = r.center()
        paint_icon(p, "note", QRectF(c.x() - s / 2, c.y() - s / 2, s, s), QColor(255, 255, 255), 2.0)
        p.end()


class EmptyGlyph(QWidget):
    def __init__(self, icon="note", side=68, parent=None):
        super().__init__(parent)
        self._icon = icon
        self._side = side
        self.setFixedSize(side, side)

    def paintEvent(self, event):
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(2, 2, -2, -2)
        p.setPen(QPen(QColor(t.border_b.red(), t.border_b.green(), t.border_b.blue(), 90), 1.1))
        p.setBrush(QColor(t.chip))
        p.drawEllipse(r)
        s = self._side * 0.4
        c = r.center()
        paint_icon(p, self._icon, QRectF(c.x() - s / 2, c.y() - s / 2, s, s), QColor(t.text2), 1.8)
        p.end()


class TitleBar(QWidget):
    def __init__(self, win, parent=None):
        super().__init__(parent)
        self._win = win
        self._manual = False
        self._press_gp = QPoint()
        self._press_wp = QPoint()
        self.setFixedHeight(44)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(8, 0, 0, 0)
        lay.setSpacing(4)
        lay.addWidget(BrandMark(26))
        lay.addSpacing(4)
        lay.addWidget(make_label(APP_NAME, 15.5, theme.DEMI, "text"))
        lay.addSpacing(4)
        lay.addWidget(make_label("OFFLINE", 9.5, theme.DEMI, "text3", spacing=1.4))
        lay.addStretch(1)
        self.btn_custom = IconButton("sliders", 36, 17, "Personalizar fundo e tema", soft=True)
        self.btn_theme = IconButton("moon", 36, 17, "Alternar tema", soft=True)
        self.btn_min = IconButton("minimize", 36, 16, "Minimizar", soft=True)
        self.btn_close = IconButton("close", 36, 16, "Fechar", danger=True, soft=True)
        for b in (self.btn_custom, self.btn_theme, self.btn_min, self.btn_close):
            lay.addWidget(b)
        self.btn_custom.clicked.connect(win.toggle_panel)
        self.btn_theme.clicked.connect(win.toggle_theme)
        self.btn_min.clicked.connect(win.showMinimized)
        self.btn_close.clicked.connect(win.close)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            wh = self._win.windowHandle()
            if wh is not None:
                try:
                    if wh.startSystemMove():
                        self._manual = False
                        return
                except Exception:
                    pass
            self._manual = True
            self._press_gp = event.globalPosition().toPoint()
            self._press_wp = self._win.frameGeometry().topLeft()
        else:
            super().mousePressEvent(event)

    def mouseMoveEvent(self, event):
        if self._manual and (event.buttons() & Qt.LeftButton):
            delta = event.globalPosition().toPoint() - self._press_gp
            self._win.move(self._press_wp + delta)

    def mouseReleaseEvent(self, event):
        self._manual = False
        super().mouseReleaseEvent(event)

    def mouseDoubleClickEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._win.toggle_max()


class MainWindow(QWidget):
    def __init__(self, store, state):
        super().__init__()
        self.store = store
        self.state = state
        self.theme_name = state["theme"]
        self.accent_color = theme.normalize_accent(state.get("accent_color", ""))
        try:
            self.border_tint = max(0.0, min(theme.MAX_TINT, float(state.get("border_tint", theme.DEFAULT_TINT))))
        except Exception:
            self.border_tint = theme.DEFAULT_TINT
        theme.set_theme(self.theme_name, self.accent_color, self.border_tint)

        self.tracks = []
        for p in state["tracks"]:
            try:
                self.tracks.append(read_track(p))
            except Exception:
                pass
        self._paths_seen = {norm_key(t.path) for t in self.tracks}
        self._add_order = {norm_key(t.path): i for i, t in enumerate(self.tracks)}
        self.sort_mode = state.get("sort_mode", "added")
        if self.sort_mode not in SORT_MODES:
            self.sort_mode = "added"
        self.list_scale = float(state.get("list_scale", 1.15))
        self.sidebar_width = int(state.get("sidebar_width", 390))

        self.current = -1
        self.volume = float(state["volume"])
        self.muted = bool(state["muted"])
        self.shuffle = bool(state["shuffle"])
        self.repeat = state["repeat"]
        self.opacity = float(state["opacity"])
        self.photos = list(state["photos"])
        self.photo_index = int(state["photo_index"]) if self.photos else 0
        self.eq_preset = state.get("eq_preset", "flat")
        self.eq_gains = clamp_gains(state.get("eq_gains"))
        self.close_to_tray = bool(state.get("close_to_tray", True))
        self._quitting = False
        self._shutdown_done = False
        self._tray = None
        self._tray_menu = None
        self._tray_toggle_act = None
        self._tray_track_acts = []
        self.tray_hint_shown = bool(state.get("tray_hint_shown", False))

        self.shuffle_queue = []
        self.history = []
        self._seeking = False
        self._phase = 0.0
        self._pending_paths = []
        self._worker = None

        self.setWindowFlags(Qt.FramelessWindowHint | Qt.Window)
        self.setAttribute(Qt.WA_TranslucentBackground, True)
        self.setAcceptDrops(True)
        self.setMouseTracking(True)
        self.setMinimumSize(1040, 660)
        self.setWindowTitle(APP_NAME)
        icon_file = resource_path(os.path.join("assets", "icon.ico"))
        if os.path.exists(icon_file):
            self.setWindowIcon(QIcon(icon_file))

        w, h = 1180, 740
        try:
            sw, sh = state.get("size") or [1180, 740]
            w = max(1040, min(4000, int(sw)))
            h = max(660, min(3000, int(sh)))
        except Exception:
            pass
        self.resize(w, h)

        self.backdrop = Backdrop(self)
        self.backdrop.theme_name = self.theme_name
        self.backdrop.opacity = self.opacity
        self.backdrop.changed.connect(self._on_backdrop)
        self._resize_backdrop_timer = QTimer(self)
        self._resize_backdrop_timer.setSingleShot(True)
        self._resize_backdrop_timer.setInterval(30)
        self._resize_backdrop_timer.timeout.connect(self._render_backdrop_after_resize)
        self._restore_timer = QTimer(self)
        self._restore_timer.setSingleShot(True)
        self._restore_timer.setInterval(0)
        self._restore_timer.timeout.connect(self._refresh_after_restore)

        self._build_ui()
        self._eq_timer = QTimer(self)
        self._eq_timer.setInterval(90)
        self._eq_timer.timeout.connect(self._eq_tick)
        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(350)
        self._save_timer.timeout.connect(self._save)

        self._init_player()
        self._init_backdrop()
        self._apply_theme(save=False)
        self._init_tray()
        self._sync_window_chrome()
        if self.sort_mode != "added":
            self._sort_tracks(refresh_ui=False)
        self._refresh_library_ui()
        self._apply_state_to_controls()
        self._restore_last_track()

        app = QApplication.instance()
        if app is not None:
            app.installEventFilter(self)

    # ------------------------------------------------------------------ UI
    def _build_ui(self):
        self.root_layout = QVBoxLayout(self)
        self.root_layout.setContentsMargins(16, 12, 16, 16)
        self.root_layout.setSpacing(6)

        self.titlebar = TitleBar(self, self)
        self.root_layout.addWidget(self.titlebar)

        self.content_layout = QHBoxLayout()
        self.content_layout.setContentsMargins(0, 0, 0, 0)
        self.content_layout.setSpacing(4)
        self.root_layout.addLayout(self.content_layout, 1)

        self._build_sidebar()
        self.content_layout.addWidget(self.sidebar)

        self.sidebar_handle = SidebarResizeHandle(self)
        self.sidebar_handle.dragged.connect(self._on_sidebar_drag)
        self.sidebar_handle.dragFinished.connect(self._save)
        self.content_layout.addWidget(self.sidebar_handle)

        right = QVBoxLayout()
        right.setContentsMargins(0, 0, 0, 0)
        right.setSpacing(14)
        self.content_layout.addLayout(right, 1)
        self._build_now_card(right)
        self._build_dock(right)

        self.panel = AppearancePanel(self.backdrop, self)
        self.panel.hide()
        self.panel.addRequested.connect(self.pick_photos)
        self.panel.removeRequested.connect(self.remove_photo)
        self.panel.clearRequested.connect(self.clear_photos)
        self.panel.pickRequested.connect(self.pick_photo)
        self.panel.opacityChanged.connect(self._on_opacity_changed)
        self.panel.themePicked.connect(self.set_theme_name)
        self.panel.closeBehaviorPicked.connect(self.set_close_to_tray)
        self.panel.accentPicked.connect(self.set_accent_color)
        self.panel.borderTintChanged.connect(self.set_border_tint)
        self.panel.closeRequested.connect(self.hide_panel)

        self.eq_panel = EQPanel(self.backdrop, self)
        self.eq_panel.hide()
        self.eq_panel.changed.connect(self._on_eq_changed)
        self.eq_panel.closeRequested.connect(self.hide_eq_panel)

    def _build_sidebar(self):
        self.sidebar = GlassPanel(self.backdrop, radius=28)
        self.sidebar.setFixedWidth(self._clamped_sidebar_width(self.sidebar_width))
        sb = QVBoxLayout(self.sidebar)
        sb.setContentsMargins(16, 18, 12, 16)
        sb.setSpacing(10)

        head = QHBoxLayout()
        head.setContentsMargins(4, 0, 6, 0)
        head.addWidget(make_label("Biblioteca", 20, theme.DEMI, "text"))
        head.addStretch(1)
        self.count_label = make_label("0 faixas", 11.5, theme.MEDIUM, "text3")
        head.addWidget(self.count_label, 0, Qt.AlignBottom)
        sb.addLayout(head)

        search_row = QHBoxLayout()
        search_row.setContentsMargins(0, 0, 2, 0)
        search_row.setSpacing(6)
        self.search = SearchBox("Buscar músicas ou artistas")
        self.search.textChanged.connect(self._on_search)
        self.sort_btn = IconButton("sort", 36, 16, "Ordenar músicas", bg=True)
        self.sort_btn.clicked.connect(self._show_sort_menu)
        self.scale_btn = IconButton("scale", 36, 16, "Tamanho e escala da lista", bg=True)
        self.scale_btn.clicked.connect(self._show_scale_menu)
        search_row.addWidget(self.search, 1)
        search_row.addWidget(self.sort_btn)
        search_row.addWidget(self.scale_btn)
        sb.addLayout(search_row)

        self.stack_host = QWidget()
        self.stack_host.setAttribute(Qt.WA_TranslucentBackground, True)
        self.stack = QStackedLayout(self.stack_host)
        self.stack.setContentsMargins(0, 0, 0, 0)

        self.scroll = QScrollArea()
        self.scroll.setProperty("scrollable", True)
        self.scroll.setWidgetResizable(True)
        self.scroll.setFrameShape(QFrame.NoFrame)
        self.scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.scroll.setVerticalScrollBarPolicy(Qt.ScrollBarAsNeeded)
        self.scroll.setAttribute(Qt.WA_TranslucentBackground, True)
        self.scroll.viewport().setAutoFillBackground(False)
        self.playlist = PlaylistView(scale=self.list_scale)
        self.playlist.playRequested.connect(self._on_item_play)
        self.playlist.removeRequested.connect(self.remove_track)
        self.scroll.setWidget(self.playlist)
        self.stack.addWidget(self.scroll)

        empty_page = QWidget()
        empty_page.setAttribute(Qt.WA_TranslucentBackground, True)
        el = QVBoxLayout(empty_page)
        el.setContentsMargins(16, 16, 16, 16)
        el.setSpacing(0)
        el.addStretch(1)
        el.addWidget(EmptyGlyph("note", 68), 0, Qt.AlignHCenter)
        el.addSpacing(12)
        self.empty_label = QLabel("")
        self.empty_label.setFont(theme.font(12.5, theme.REGULAR))
        self.empty_label.setProperty("role", "text3")
        self.empty_label.setAlignment(Qt.AlignHCenter | Qt.AlignTop)
        self.empty_label.setWordWrap(True)
        self.empty_label.setAttribute(Qt.WA_TranslucentBackground, True)
        el.addWidget(self.empty_label)
        el.addStretch(1)
        self.stack.addWidget(empty_page)
        sb.addWidget(self.stack_host, 1)

        bottom = QHBoxLayout()
        bottom.setContentsMargins(2, 4, 6, 0)
        bottom.setSpacing(8)
        self.add_btn = PillButton("Adicionar", icon="plus", style="primary", height=40, expand=True)
        self.add_btn.clicked.connect(self.pick_files)
        self.folder_btn = IconButton("folder", 40, 18, "Adicionar pasta", bg=True)
        self.folder_btn.clicked.connect(self.pick_folder)
        bottom.addWidget(self.add_btn, 1)
        bottom.addWidget(self.folder_btn)
        sb.addLayout(bottom)

    def _build_now_card(self, right):
        self.now_card = GlassPanel(self.backdrop, radius=28)
        nl = QVBoxLayout(self.now_card)
        nl.setContentsMargins(24, 16, 24, 10)
        nl.setSpacing(0)

        top = QHBoxLayout()
        top.setContentsMargins(2, 0, 2, 0)
        self.now_tag = make_label("Tocando agora", 11.5, theme.DEMI, "text3", spacing=0.3)
        top.addWidget(self.now_tag)
        top.addStretch(1)
        self.fmt_badge = make_label("", 9.5, theme.DEMI, "badge")
        self.fmt_badge.hide()
        top.addWidget(self.fmt_badge)
        nl.addLayout(top)

        nl.addStretch(1)
        self.stage = LyricsStage()
        self.stage.lineActivated.connect(self._seek_to_seconds)
        self.cover = self.stage.cover
        nl.addWidget(self.stage, 0)
        nl.addSpacing(8)
        self.title_lbl = ElidedLabel("Nada tocando", 26, theme.DEMI, "text", Qt.AlignHCenter)
        self.title_lbl.setFixedHeight(36)
        nl.addWidget(self.title_lbl)
        self.artist_lbl = ElidedLabel("Adicione músicas à sua biblioteca", 15, theme.MEDIUM, "text2",
                                      Qt.AlignHCenter)
        self.artist_lbl.setFixedHeight(24)
        nl.addWidget(self.artist_lbl)
        self.album_lbl = ElidedLabel("Arraste arquivos ou pastas para esta janela", 12, theme.REGULAR,
                                     "text3", Qt.AlignHCenter)
        self.album_lbl.setFixedHeight(20)
        nl.addWidget(self.album_lbl)
        nl.addStretch(1)
        right.addWidget(self.now_card, 1)

    def _build_dock(self, right):
        self.dock = GlassPanel(self.backdrop, radius=28)
        self.dock.setFixedHeight(112)
        dl = QVBoxLayout(self.dock)
        dl.setContentsMargins(20, 12, 20, 12)
        dl.setSpacing(4)

        seek_row = QHBoxLayout()
        seek_row.setSpacing(10)
        self.pos_lbl = make_label("0:00", 11.5, theme.MEDIUM, "text3")
        self.pos_lbl.setFixedWidth(44)
        self.pos_lbl.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        self.seek = GlassSlider(use_accent=True, height=22, track_h=4.5, knob_r=5.5)
        self.dur_lbl = make_label("0:00", 11.5, theme.MEDIUM, "text3")
        self.dur_lbl.setFixedWidth(44)
        self.dur_lbl.setAlignment(Qt.AlignLeft | Qt.AlignVCenter)
        seek_row.addWidget(self.pos_lbl)
        seek_row.addWidget(self.seek, 1)
        seek_row.addWidget(self.dur_lbl)
        dl.addLayout(seek_row)

        row = QHBoxLayout()
        row.setContentsMargins(0, 0, 0, 0)
        row.setSpacing(8)

        left = QWidget()
        lh = QHBoxLayout(left)
        lh.setContentsMargins(0, 0, 0, 0)
        lh.setSpacing(10)
        self.mini_cover = MiniCover(42)
        lh.addWidget(self.mini_cover)
        col = QVBoxLayout()
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(0)
        col.addStretch(1)
        self.mini_title = ElidedLabel("Nada tocando", 12.5, theme.DEMI, "text")
        self.mini_title.setFixedHeight(18)
        self.mini_artist = ElidedLabel("Sua biblioteca offline", 11.5, theme.REGULAR, "text3")
        self.mini_artist.setFixedHeight(16)
        col.addWidget(self.mini_title)
        col.addWidget(self.mini_artist)
        col.addStretch(1)
        lh.addLayout(col, 1)
        row.addWidget(left, 1)

        ctrl = QWidget()
        ch = QHBoxLayout(ctrl)
        ch.setContentsMargins(0, 0, 0, 0)
        ch.setSpacing(2)
        self.btn_shuffle = IconButton("shuffle", 36, 18, "Modo aleatório (S)", soft=True)
        self.btn_prev = IconButton("prev", 40, 20, "Faixa anterior")
        self.btn_play = PlayButton(54)
        self.btn_play.setToolTip("Tocar / pausar (Espaço)")
        self.btn_next = IconButton("next", 40, 20, "Próxima faixa")
        self.btn_repeat = IconButton("repeat", 36, 18, "Repetir", soft=True)
        for b in (self.btn_shuffle, self.btn_prev, self.btn_play, self.btn_next, self.btn_repeat):
            ch.addWidget(b)
        ctrl.setFixedWidth(214)
        row.addWidget(ctrl, 0)

        right_box = QWidget()
        rh = QHBoxLayout(right_box)
        rh.setContentsMargins(0, 0, 0, 0)
        rh.setSpacing(2)
        rh.addStretch(1)
        self.btn_eq = IconButton("eq", 34, 18, "Equalizador (E)", soft=True)
        self.btn_vol = IconButton("vol", 34, 18, "Silenciar (M)", soft=True)
        self.vol_slider = GlassSlider(use_accent=True, height=22, track_h=4.5, knob_r=6.0)
        self.vol_slider.setFixedWidth(82)
        self.vol_pct = make_label("80%", 11.5, theme.MEDIUM, "text3")
        self.vol_pct.setFixedWidth(38)
        self.vol_pct.setAlignment(Qt.AlignLeft | Qt.AlignVCenter)
        rh.addWidget(self.btn_eq)
        rh.addWidget(self.btn_vol)
        rh.addWidget(self.vol_slider)
        rh.addWidget(self.vol_pct)
        row.addWidget(right_box, 1)
        dl.addLayout(row)
        right.addWidget(self.dock, 0)

        self.btn_shuffle.clicked.connect(self.toggle_shuffle)
        self.btn_prev.clicked.connect(self.prev_track)
        self.btn_play.clicked.connect(self.toggle_play)
        self.btn_next.clicked.connect(lambda: self.next_track(auto=False))
        self.btn_repeat.clicked.connect(self.cycle_repeat)
        self.btn_eq.clicked.connect(self.toggle_eq_panel)
        self.btn_vol.clicked.connect(self.toggle_mute)
        self.seek.pressed.connect(self._seek_pressed)
        self.seek.valueChanged.connect(self._seek_moved)
        self.seek.released.connect(self._seek_released)
        self.vol_slider.valueChanged.connect(self._on_volume)
        self.dur_lbl.setText("0:00")

    # ------------------------------------------------------------- player
    def _init_player(self):
        self.engine = AudioEngine(self)
        self.player = self.engine.player
        self.engine.set_volume(self.volume)
        self.engine.set_muted(self.muted)
        self.engine.set_eq(self.eq_gains)
        self.player.positionChanged.connect(self._on_position)
        self.player.durationChanged.connect(self._on_duration)
        self.player.playbackStateChanged.connect(self._on_playback_state)
        self.player.mediaStatusChanged.connect(self._on_media_status)
        self.player.errorOccurred.connect(self._on_error)

    def _init_backdrop(self):
        self.backdrop.set_photos(self.photos, self.photo_index, animate=False)
        self.backdrop.indexChanged.connect(self._on_photo_index_changed)
        self.panel.set_photos(self.photos, self.photo_index)
        self.panel.set_opacity(self.opacity)
        self.panel.set_theme_name(self.theme_name)
        self.panel.set_close_to_tray(self.close_to_tray)
        self.panel.set_accent(self.accent_color)
        self.panel.set_border_tint(self.border_tint)

    def _apply_state_to_controls(self):
        self.vol_slider.set_value(self.volume)
        self.btn_shuffle.set_active(self.shuffle)
        self.btn_repeat.set_active(self.repeat != "off")
        self.btn_repeat._icon = "repeat_one" if self.repeat == "one" else "repeat"
        self.btn_repeat.setToolTip({"off": "Repetir: desligado",
                                    "all": "Repetir: todas",
                                    "one": "Repetir: uma faixa"}[self.repeat])
        self._update_vol_icon()
        self._update_volume_label()
        self._update_eq_button()
        self.panel.set_close_to_tray(self.close_to_tray)
        self.titlebar.btn_close.setToolTip("Fechar para bandeja" if self.close_to_tray
                                           else "Fechar")
        self.btn_shuffle.setToolTip("Modo aleatório (S) · ligado" if self.shuffle
                                    else "Modo aleatório (S) · desligado")
        self.seek.set_enabled(False)

    def _refresh_library_ui(self):
        self.playlist.set_tracks(self.tracks)
        self.playlist.set_filter(self.search.text())
        self.playlist.set_active(self.current, True)
        self._update_count()
        self._update_controls_enabled()

    def _update_count(self):
        n = len(self.tracks)
        if self._worker is None and not self._pending_paths:
            self.count_label.setText("1 faixa" if n == 1 else f"{n} faixas")
        self._update_empty_state()

    def _update_empty_state(self):
        if not self.tracks:
            self.empty_label.setText(
                "Sua biblioteca está vazia.\nAdicione músicas ou arraste arquivos e pastas para cá.")
            self.stack.setCurrentIndex(1)
        elif self.playlist.visible_count() == 0:
            self.empty_label.setText("Nenhuma música encontrada\npara essa busca.")
            self.stack.setCurrentIndex(1)
        else:
            self.stack.setCurrentIndex(0)

    def _restore_last_track(self):
        last = self.state.get("last_track")
        if not last or not self.tracks:
            self._show_nothing_playing()
            return
        key = norm_key(last)
        for i, tr in enumerate(self.tracks):
            if norm_key(tr.path) == key:
                self._play_index(i, record=False, autoplay=False)
                return
        self._show_nothing_playing()

    def _show_nothing_playing(self):
        self.current = -1
        self.title_lbl.setText("Nada tocando")
        self.artist_lbl.setText("Adicione músicas à sua biblioteca" if not self.tracks
                                else "Escolha uma faixa na biblioteca")
        self.album_lbl.setText("Arraste arquivos ou pastas para esta janela")
        self.mini_title.setText("Nada tocando")
        self.mini_artist.setText("Sua biblioteca offline")
        self.fmt_badge.hide()
        self.stage.set_track(None, None)
        self.mini_cover.set_cover(None)
        self.pos_lbl.setText("0:00")
        self.dur_lbl.setText("0:00")
        self.seek.set_value(0)
        self.seek.set_enabled(False)
        self.playlist.set_active(-1, True)
        self.setWindowTitle(APP_NAME)
        self._update_tray_tooltip()
        self._update_controls_enabled()

    def _update_controls_enabled(self):
        has = bool(self.tracks)
        self.btn_play.set_enabled(has)
        self.btn_prev.set_enabled(has)
        self.btn_next.set_enabled(has)
        self.btn_shuffle.set_enabled(has)
        self.btn_repeat.set_enabled(has)
        self.seek.set_enabled(has and self.current >= 0)
        for act in getattr(self, "_tray_track_acts", []):
            act.setEnabled(has)

    def _play_index(self, idx, record=True, autoplay=True):
        if idx < 0 or idx >= len(self.tracks):
            return
        if record and self.current >= 0 and self.current != idx:
            if not self.history or self.history[-1] != self.current:
                self.history.append(self.current)
            if len(self.history) > 400:
                self.history = self.history[-300:]
        self.current = idx
        tr = self.tracks[idx]
        if self.shuffle and idx in self.shuffle_queue:
            self.shuffle_queue.remove(idx)
        pm = cover_for(tr.path)
        self.stage.set_track(pm, lyrics_for(tr.path))
        self.stage.set_position(0.0)
        self.mini_cover.set_cover(pm)
        self.title_lbl.setText(tr.title)
        self.artist_lbl.setText(tr.display_artist)
        self.album_lbl.setText(tr.album or "")
        self.fmt_badge.setText(tr.kind)
        self.fmt_badge.show()
        self.mini_title.setText(tr.title)
        self.mini_artist.setText(tr.display_artist)
        self.setWindowTitle(f"{tr.title} · {tr.display_artist} — {APP_NAME}")
        self.pos_lbl.setText("0:00")
        self.seek.set_value(0)
        self.dur_lbl.setText(fmt_time(tr.duration) if tr.duration > 0 else "0:00")
        self.engine.flush()
        self.player.setSource(QUrl.fromLocalFile(tr.path))
        self.engine.set_muted(self.muted)
        self.engine.set_volume(self.volume)
        self.engine.set_eq(self.eq_gains)
        self.playlist.set_active(idx, True)
        self.seek.set_enabled(True)
        self._ensure_visible(idx)
        self.state["last_track"] = tr.path
        self._update_tray_tooltip()
        if autoplay:
            self.player.play()
        self._save()

    def _ensure_visible(self, idx):
        def go():
            if 0 <= idx < len(self.playlist.items) and self.stack.currentIndex() == 0:
                self.scroll.ensureWidgetVisible(self.playlist.items[idx], 0, 32)
        QTimer.singleShot(0, go)

    def _on_item_play(self, idx):
        self._play_index(idx, record=True, autoplay=True)

    def toggle_play(self):
        if not self.tracks:
            return
        if self.player.playbackState() == QMediaPlayer.PlaybackState.PlayingState:
            self.player.pause()
            return
        if self.current < 0:
            self._play_index(0, record=False, autoplay=True)
            return
        if self.player.mediaStatus() == QMediaPlayer.MediaStatus.EndOfMedia:
            self.engine.flush()
            self.player.setPosition(0)
        self.player.play()

    def _refill_shuffle(self):
        n = len(self.tracks)
        others = [i for i in range(n) if i != self.current]
        random.shuffle(others)
        self.shuffle_queue = others

    def next_track(self, auto=False):
        n = len(self.tracks)
        if n == 0:
            return
        if self.current < 0:
            self._play_index(0, record=False)
            return
        if self.shuffle:
            if not self.shuffle_queue:
                self._refill_shuffle()
            if not self.shuffle_queue:
                if self.repeat == "all":
                    self.engine.flush()
                    self.player.setPosition(0)
                    self._update_lyrics(0)
                    self.player.play()
                return
            nxt = self.shuffle_queue.pop(0)
            if 0 <= nxt < n and nxt != self.current:
                self._play_index(nxt, record=True)
            elif self.shuffle_queue:
                self.next_track(auto=auto)
            return
        if self.current + 1 < n:
            self._play_index(self.current + 1, record=True)
        elif self.repeat == "all":
            self._play_index(0, record=True)

    def _restart_current(self):
        self.engine.flush()
        self.player.setPosition(0)
        self._update_lyrics(0)

    def prev_track(self):
        n = len(self.tracks)
        if n == 0:
            return
        if self.current < 0:
            self._play_index(0, record=False)
            return
        if self.player.position() > 3500:
            self._restart_current()
            return
        if self.shuffle:
            while self.history:
                prev = self.history.pop()
                if 0 <= prev < n and prev != self.current:
                    self._play_index(prev, record=False)
                    return
            self._restart_current()
            return
        if self.current - 1 >= 0:
            self._play_index(self.current - 1, record=False)
        elif self.repeat == "all":
            self._play_index(n - 1, record=False)
        else:
            self._restart_current()

    def toggle_shuffle(self):
        if not self.tracks:
            return
        self.shuffle = not self.shuffle
        self.btn_shuffle.set_active(self.shuffle)
        self.btn_shuffle.setToolTip("Modo aleatório (S) · ligado" if self.shuffle
                                    else "Modo aleatório (S) · desligado")
        if self.shuffle:
            self._refill_shuffle()
        else:
            self.shuffle_queue = []
        self._save()

    def cycle_repeat(self):
        if not self.tracks:
            return
        order = ["off", "all", "one"]
        self.repeat = order[(order.index(self.repeat) + 1) % len(order)]
        self.btn_repeat.set_active(self.repeat != "off")
        self.btn_repeat._icon = "repeat_one" if self.repeat == "one" else "repeat"
        self.btn_repeat.setToolTip({"off": "Repetir: desligado",
                                    "all": "Repetir: todas",
                                    "one": "Repetir: uma faixa"}[self.repeat])
        self.btn_repeat.update()
        self._save()

    # ------------------------------------------------------ player signals
    def _on_position(self, ms):
        if self._seeking:
            return
        self.pos_lbl.setText(fmt_time(ms / 1000.0))
        dur = self.player.duration()
        if dur > 0:
            self.seek.set_value(ms / float(dur))
        self._update_lyrics(ms)

    def _on_duration(self, ms):
        if ms <= 0:
            return
        self.dur_lbl.setText(fmt_time(ms / 1000.0))
        if 0 <= self.current < len(self.tracks):
            tr = self.tracks[self.current]
            if abs(tr.duration - ms / 1000.0) > 0.5:
                tr.duration = ms / 1000.0
                if 0 <= self.current < len(self.playlist.items):
                    self.playlist.items[self.current].update()
        self.seek.set_value(self.player.position() / float(ms))

    def _on_playback_state(self, state):
        playing = state == QMediaPlayer.PlaybackState.PlayingState
        self.btn_play.set_playing(playing)
        if self._tray_toggle_act is not None:
            self._tray_toggle_act.setText("Pausar" if playing else "Tocar")
        if playing:
            if not self._eq_timer.isActive():
                self._eq_timer.start()
        else:
            self._eq_timer.stop()
            self.playlist.set_phase(self._phase)

    def _on_media_status(self, status):
        if status == QMediaPlayer.MediaStatus.EndOfMedia:
            self._handle_end()

    def _handle_end(self):
        if self.current < 0:
            return
        if self.repeat == "one":
            self.engine.flush()
            self.player.setPosition(0)
            self._update_lyrics(0)
            self.player.play()
            return
        self.next_track(auto=True)

    def _on_error(self, err, msg):
        if err == QMediaPlayer.Error.NoError:
            return
        if self.player.source().isEmpty():
            return
        self.album_lbl.setText("Não foi possível reproduzir esta faixa")
        self.mini_artist.setText("Formato não suportado ou arquivo inválido")

    def _eq_tick(self):
        self._phase += 0.55
        self.playlist.set_phase(self._phase)
        self._update_lyrics()

    def _update_lyrics(self, ms=None):
        if not hasattr(self, "stage") or self.current < 0:
            return
        if ms is None:
            ms = self.player.position()
        heard = max(0.0, float(ms) - self.engine.buffered_ms() - FILTER_DELAY_MS)
        self.stage.set_position(heard / 1000.0)

    def _seek_to_seconds(self, seconds):
        dur = self.player.duration()
        if self.current < 0 or dur <= 0:
            return
        target = int(max(0.0, min(dur / 1000.0, float(seconds))) * 1000.0)
        self.player.setPosition(target)
        self.engine.flush()
        self._update_lyrics(target)

    def _seek_pressed(self):
        self._seeking = True

    def _seek_moved(self, value):
        if self._seeking:
            dur = self.player.duration()
            if dur > 0:
                self.pos_lbl.setText(fmt_time(dur * value / 1000.0))
                self._update_lyrics(int(dur * value))

    def _seek_released(self):
        self._seeking = False
        dur = self.player.duration()
        if dur > 0:
            target = int(dur * self.seek.value())
            self.player.setPosition(target)
            self.engine.flush()
            self._update_lyrics(target)

    def _nudge(self, delta_ms):
        dur = self.player.duration()
        if self.current < 0 or dur <= 0:
            return
        pos = max(0, min(dur, self.player.position() + delta_ms))
        self.player.setPosition(pos)
        self.engine.flush()
        self._update_lyrics(pos)

    def _on_volume(self, value):
        self.volume = float(value)
        if self.muted and value > 0.001:
            self.muted = False
            self.engine.set_muted(False)
        self.engine.set_volume(self.volume)
        self._update_vol_icon()
        self._update_volume_label()
        self._schedule_save()

    def _change_volume(self, delta):
        nv = max(0.0, min(1.0, self.volume + delta))
        if self.muted and nv > 0.001:
            self.muted = False
            self.engine.set_muted(False)
        self.vol_slider.set_value(nv)
        self._on_volume(nv)
        self._save()

    def _update_volume_label(self):
        pct = int(round(self.volume * 100))
        self.vol_pct.setText("mudo" if self.muted else f"{pct}%")
        self.vol_slider.setToolTip(f"Volume: {pct}% (M para silenciar)")

    def _update_vol_icon(self):
        if self.muted or self.volume <= 0.001:
            ic = "vol_mute"
        elif self.volume < 0.5:
            ic = "vol_low"
        else:
            ic = "vol"
        self.btn_vol._icon = ic
        self.btn_vol.setToolTip("Ativar som (M)" if self.muted else "Silenciar (M)")
        self.btn_vol.update()

    def toggle_mute(self):
        self.muted = not self.muted
        self.engine.set_muted(self.muted)
        self._update_vol_icon()
        self._update_volume_label()
        self._save()

    # ------------------------------------------------------ library actions
    def _audio_filter(self):
        exts = " ".join("*" + e for e in sorted(AUDIO_EXTS))
        return f"Arquivos de áudio ({exts});;Todos os arquivos (*.*)"

    def pick_files(self):
        if self._worker is not None:
            return
        files, _ = QFileDialog.getOpenFileNames(self, "Adicionar músicas", "", self._audio_filter())
        if files:
            self.add_paths(files)

    def pick_folder(self):
        if self._worker is not None:
            return
        folder = QFileDialog.getExistingDirectory(self, "Adicionar pasta")
        if folder:
            self.add_paths([folder])

    def add_paths(self, paths):
        files = []
        for p in paths:
            if os.path.isdir(p):
                for root_dir, dirs, names in os.walk(p):
                    dirs.sort()
                    names.sort()
                    for n in names:
                        if os.path.splitext(n)[1].lower() in AUDIO_EXTS:
                            files.append(os.path.join(root_dir, n))
            elif os.path.isfile(p) and os.path.splitext(p)[1].lower() in AUDIO_EXTS:
                files.append(p)
        new_files = []
        for f in files:
            k = norm_key(f)
            if k not in self._paths_seen:
                self._paths_seen.add(k)
                new_files.append(f)
        if not new_files:
            return
        self._pending_paths.extend(new_files)
        self._start_scan_if_idle()

    def _start_scan_if_idle(self):
        if self._worker is not None or not self._pending_paths:
            return
        batch = self._pending_paths
        self._pending_paths = []
        self.add_btn.set_enabled(False)
        self.folder_btn.set_enabled(False)
        self.count_label.setText("Lendo metadados...")
        self._worker = ScanWorker(batch, self)
        self._worker.done.connect(self._on_scan_done)
        self._worker.finished.connect(self._worker.deleteLater)
        self._worker.start()

    def _on_scan_done(self, new_tracks):
        self._worker = None
        if new_tracks:
            for tr in new_tracks:
                nk = norm_key(tr.path)
                if nk not in self._add_order:
                    self._add_order[nk] = len(self._add_order)
            self.tracks.extend(new_tracks)
            if self.sort_mode != "added":
                self._sort_tracks(refresh_ui=False)
            self.playlist.set_tracks(self.tracks)
            self.playlist.set_filter(self.search.text())
            self.playlist.set_active(self.current, True)
            if self.shuffle:
                self._refill_shuffle()
            self._save()
        if self._pending_paths:
            self.count_label.setText("Lendo metadados...")
            self._start_scan_if_idle()
        else:
            self.add_btn.set_enabled(True)
            self.folder_btn.set_enabled(True)
            self.count_label.setText("1 faixa" if len(self.tracks) == 1 else f"{len(self.tracks)} faixas")
        self._update_empty_state()
        self._update_controls_enabled()
        self._ensure_visible(self.current)

    def remove_track(self, index):
        if not (0 <= index < len(self.tracks)):
            return
        tr = self.tracks[index]
        was_current = index == self.current
        if was_current:
            self.engine.flush()
            self.player.stop()
            self.player.setSource(QUrl())
        self.tracks.pop(index)
        self._paths_seen.discard(norm_key(tr.path))
        if self.current > index:
            self.current -= 1
        elif was_current:
            self.current = -1
        self.history = [i - 1 if i > index else i for i in self.history if i != index]
        new_q = []
        for i in self.shuffle_queue:
            if i == index:
                continue
            new_q.append(i - 1 if i > index else i)
        self.shuffle_queue = new_q
        self.playlist.set_tracks(self.tracks)
        self.playlist.set_filter(self.search.text())
        if self.current >= 0:
            self.playlist.set_active(self.current, True)
            self._ensure_visible(self.current)
        else:
            self._show_nothing_playing()
        self._update_count()
        self._update_controls_enabled()
        self._save()

    def _on_search(self, text):
        self.playlist.set_filter(text)
        self._update_empty_state()
        self._ensure_visible(self.current)

    def _clamped_sidebar_width(self, w):
        max_w = max(360, min(680, self.width() - 460))
        return max(300, min(max_w, int(w)))

    def _on_sidebar_drag(self, dx):
        new_w = self._clamped_sidebar_width(self.sidebar.width() + dx)
        if new_w != self.sidebar.width():
            self.sidebar_width = new_w
            self.sidebar.setFixedWidth(new_w)
            self.backdrop.update()

    def _styled_menu(self):
        t = theme.current()
        menu = QMenu(self)
        menu.setFont(theme.font(12.5, theme.MEDIUM))
        menu.setStyleSheet(
            f"QMenu{{background:{t.menu_bg};color:{rgba(t.text)};border:1px solid {rgba(t.border_b)};"
            f"border-radius:12px;padding:6px;}}"
            f"QMenu::item{{padding:7px 22px 7px 14px;border-radius:8px;}}"
            f"QMenu::item:selected{{background:{rgba(t.accent)};color:{rgba(t.on_accent)};}}"
            f"QMenu::separator{{height:1px;background:{rgba(t.border)};margin:5px 8px;}}")
        return menu

    def _sort_tracks(self, refresh_ui=True):
        if not self.tracks:
            return
        cur_key = norm_key(self.tracks[self.current].path) if 0 <= self.current < len(self.tracks) else None
        hist_keys = [norm_key(self.tracks[i].path) for i in self.history if 0 <= i < len(self.tracks)]
        q_keys = [norm_key(self.tracks[i].path) for i in self.shuffle_queue if 0 <= i < len(self.tracks)]

        mode = self.sort_mode
        reverse = mode.endswith("_desc")
        if mode == "added":
            self.tracks.sort(key=lambda tr: self._add_order.get(norm_key(tr.path), 10**9))
        elif mode.startswith("title_"):
            self.tracks.sort(key=lambda tr: (tr.title.casefold(), tr.display_artist.casefold()), reverse=reverse)
        elif mode.startswith("artist_"):
            self.tracks.sort(key=lambda tr: (tr.display_artist.casefold(), tr.album.casefold(), tr.title.casefold()),
                             reverse=reverse)
        elif mode.startswith("album_"):
            self.tracks.sort(key=lambda tr: ((tr.album or "\uffff").casefold(), tr.title.casefold()), reverse=reverse)
        elif mode.startswith("duration_"):
            self.tracks.sort(key=lambda tr: (float(tr.duration or 0.0), tr.title.casefold()), reverse=reverse)

        idx_map = {norm_key(tr.path): i for i, tr in enumerate(self.tracks)}
        self.current = idx_map.get(cur_key, -1) if cur_key else -1
        self.history = [idx_map[k] for k in hist_keys if k in idx_map]
        self.shuffle_queue = [idx_map[k] for k in q_keys if k in idx_map]
        if refresh_ui:
            self._refresh_library_ui()
            if self.current >= 0:
                self._ensure_visible(self.current)

    def set_sort_mode(self, mode):
        if mode not in SORT_MODES or mode == self.sort_mode:
            return
        self.sort_mode = mode
        self._sort_tracks(refresh_ui=True)
        self._save()

    def _show_sort_menu(self):
        menu = self._styled_menu()
        options = [
            ("added", "Ordem adicionada"),
            None,
            ("title_asc", "Título (A–Z)"),
            ("title_desc", "Título (Z–A)"),
            ("artist_asc", "Artista (A–Z)"),
            ("artist_desc", "Artista (Z–A)"),
            ("album_asc", "Álbum (A–Z)"),
            ("album_desc", "Álbum (Z–A)"),
            None,
            ("duration_asc", "Duração (menor → maior)"),
            ("duration_desc", "Duração (maior → menor)"),
        ]
        actions = {}
        for item in options:
            if item is None:
                menu.addSeparator()
                continue
            key, label = item
            prefix = "✓  " if self.sort_mode == key else "    "
            act = menu.addAction(prefix + label)
            actions[act] = key
        chosen = menu.exec(self.sort_btn.mapToGlobal(QPoint(0, self.sort_btn.height() + 6)))
        if chosen in actions:
            self.set_sort_mode(actions[chosen])

    def set_list_scale(self, scale):
        s = max(0.85, min(1.60, round(float(scale), 2)))
        if abs(s - self.list_scale) < 1e-3:
            return
        self.list_scale = s
        self.playlist.set_scale(s)
        self._save()

    def set_sidebar_width(self, width):
        w = self._clamped_sidebar_width(width)
        if w != self.sidebar_width or w != self.sidebar.width():
            self.sidebar_width = w
            self.sidebar.setFixedWidth(w)
            self.backdrop.update()
            self._save()

    def _show_scale_menu(self):
        menu = self._styled_menu()
        scale_presets = [
            (0.85, "Compacto (85%)"),
            (1.00, "Padrão (100%)"),
            (1.15, "Confortável (115%)"),
            (1.30, "Grande (130%)"),
            (1.50, "Extra grande (150%)"),
        ]
        scale_acts = {}
        for val, label in scale_presets:
            prefix = "✓  " if abs(self.list_scale - val) < 0.04 else "    "
            act = menu.addAction(f"Escala: {prefix}{label}")
            scale_acts[act] = val
        act_plus = menu.addAction("    Aumentar escala (+10%)")
        act_minus = menu.addAction("    Diminuir escala (-10%)")
        menu.addSeparator()
        width_presets = [
            (340, "Coluna estreita (340 px)"),
            (390, "Coluna padrão (390 px)"),
            (460, "Coluna larga (460 px)"),
            (540, "Coluna extra larga (540 px)"),
        ]
        width_acts = {}
        for wval, label in width_presets:
            prefix = "✓  " if abs(self.sidebar_width - wval) <= 15 else "    "
            act = menu.addAction(prefix + label)
            width_acts[act] = wval
        chosen = menu.exec(self.scale_btn.mapToGlobal(QPoint(0, self.scale_btn.height() + 6)))
        if chosen in scale_acts:
            self.set_list_scale(scale_acts[chosen])
        elif chosen is act_plus:
            self.set_list_scale(self.list_scale + 0.10)
        elif chosen is act_minus:
            self.set_list_scale(self.list_scale - 0.10)
        elif chosen in width_acts:
            self.set_sidebar_width(width_acts[chosen])

    # -------------------------------------------------------- photo / theme
    def pick_photos(self):
        files, _ = QFileDialog.getOpenFileNames(
            self, "Escolher fotos de fundo", "",
            "Imagens (*.png *.jpg *.jpeg *.webp *.bmp *.gif);;Todos os arquivos (*.*)")
        if files:
            self._add_photo_files(files)

    def _add_photo_files(self, files):
        added = []
        for f in files:
            if os.path.splitext(f)[1].lower() in IMAGE_EXTS:
                stored = self.store.add_photo(f)
                if stored:
                    added.append(stored)
        if not added:
            return
        had = len(self.photos)
        self.photos.extend(added)
        if had == 0:
            self.photo_index = 0
        self._photos_changed(animate=had == 0)

    def _photos_changed(self, animate):
        if not self.photos:
            self.photo_index = 0
        else:
            self.photo_index = max(0, min(len(self.photos) - 1, self.photo_index))
        self.backdrop.set_photos(self.photos, self.photo_index, animate=animate)
        self.panel.set_photos(self.photos, self.photo_index)
        self.panel.set_opacity(self.opacity)
        self._place_panel()
        self.state["photos"] = list(self.photos)
        self.state["photo_index"] = self.photo_index
        self._save()

    def remove_photo(self, index):
        if not (0 <= index < len(self.photos)):
            return
        path = self.photos.pop(index)
        self.store.remove_photo(path)
        if not self.photos:
            self.photo_index = 0
        elif index < self.photo_index:
            self.photo_index -= 1
        elif index == self.photo_index:
            self.photo_index = min(index, len(self.photos) - 1)
        self._photos_changed(animate=True)

    def clear_photos(self):
        if not self.photos:
            return
        for p in self.photos:
            self.store.remove_photo(p)
        self.photos = []
        self.photo_index = 0
        self._photos_changed(animate=True)

    def pick_photo(self, index):
        if not (0 <= index < len(self.photos)) or index == self.photo_index:
            return
        self.backdrop.set_index(index, animate=True)

    def _on_photo_index_changed(self, index):
        self.photo_index = int(index)
        self.panel.set_active_photo(self.photo_index)
        self.state["photo_index"] = self.photo_index
        self._save()

    def _on_opacity_changed(self, value):
        self.opacity = float(value)
        self.backdrop.set_opacity(self.opacity)
        self.state["opacity"] = self.opacity
        self._schedule_save()

    def toggle_panel(self):
        if self.panel.isVisible():
            self.hide_panel()
        else:
            self.show_panel()

    def show_panel(self):
        if self.eq_panel.isVisible():
            self.hide_eq_panel()
        self.panel.set_photos(self.photos, self.photo_index)
        self.panel.set_opacity(self.opacity)
        self.panel.set_theme_name(self.theme_name)
        self.panel.set_close_to_tray(self.close_to_tray)
        self._place_panel()
        self.panel.show()
        self.panel.raise_()
        self.titlebar.btn_custom.set_active(True)
        self.update()

    def hide_panel(self):
        if self.panel.isVisible():
            self.panel.hide()
        self.titlebar.btn_custom.set_active(False)
        self.update()

    def _place_panel(self):
        self.panel.adjustSize()
        w = self.panel.width()
        h = self.panel.sizeHint().height()
        mx = self.isMaximized()
        x = self.width() - (12 if mx else 16) - w - 6
        y = (6 if mx else 12) + 44 + 2
        self.panel.setGeometry(x, y, w, h)

    # ------------------------------------------------------------ equalizer
    def toggle_eq_panel(self):
        if self.eq_panel.isVisible():
            self.hide_eq_panel()
        else:
            self.show_eq_panel()

    def show_eq_panel(self):
        if self.panel.isVisible():
            self.hide_panel()
        self.eq_panel.set_state(self.eq_preset, self.eq_gains)
        self._place_eq_panel()
        self.eq_panel.show()
        self.eq_panel.raise_()
        self.btn_eq.set_active(True)
        self.update()

    def hide_eq_panel(self):
        if self.eq_panel.isVisible():
            self.eq_panel.hide()
        self.btn_eq.set_active(False)
        self.update()

    def _place_eq_panel(self):
        if not hasattr(self, "eq_panel"):
            return
        self.eq_panel.adjustSize()
        w = self.eq_panel.width()
        h = self.eq_panel.sizeHint().height()
        dl = self.dock.mapTo(self, QPoint(0, 0))
        x = max(8, dl.x() + self.dock.width() - w - 18)
        y = max(52, dl.y() - h - 10)
        self.eq_panel.setGeometry(x, y, w, h)

    def _on_eq_changed(self, preset, gains):
        if preset not in EQ_PRESET_KEYS:
            preset = "custom"
        self.eq_preset = preset
        self.eq_gains = clamp_gains(gains)
        self.engine.set_eq(self.eq_gains)
        self._update_eq_button()
        self._save()

    def _update_eq_button(self):
        if not hasattr(self, "btn_eq"):
            return
        active = (self.eq_preset != "flat") or any(abs(g) > 0.05 for g in self.eq_gains)
        self.btn_eq.set_active(active)
        label = EQ_PRESET_LABELS.get(self.eq_preset, "Personalizado")
        self.btn_eq.setToolTip(f"Equalizador (E) · {label}")
        self.btn_eq.update()

    def toggle_theme(self):
        self.set_theme_name("light" if self.theme_name == "dark" else "dark")

    def set_theme_name(self, name):
        if name not in ("dark", "light") or name == self.theme_name:
            return
        self.theme_name = name
        self._apply_theme(save=True)

    def set_accent_color(self, value):
        val = theme.normalize_accent(value)
        if val == self.accent_color:
            return
        self.accent_color = val
        self._apply_theme(save=True)

    def set_border_tint(self, value):
        try:
            v = max(0.0, min(theme.MAX_TINT, float(value)))
        except Exception:
            return
        if abs(v - self.border_tint) < 1e-4:
            return
        self.border_tint = v
        self._apply_theme(save=False)
        self.state["border_tint"] = self.border_tint
        self._schedule_save()

    def _apply_theme(self, save=True):
        theme.set_theme(self.theme_name, self.accent_color, self.border_tint)
        self.backdrop.set_theme(self.theme_name)
        self.titlebar.btn_theme._icon = "sun" if self.theme_name == "dark" else "moon"
        self.titlebar.btn_theme.setToolTip("Mudar para tema claro" if self.theme_name == "dark"
                                           else "Mudar para tema escuro")
        self.titlebar.btn_theme.update()
        apply_theme(self)
        self.panel.set_theme_name(self.theme_name)
        self.panel.set_accent(self.accent_color)
        self.panel.set_border_tint(self.border_tint)
        self.panel.update()
        if hasattr(self, "eq_panel"):
            self.eq_panel.update()
        if hasattr(self, "stage"):
            self.stage.update()
        self._style_tray_menu()
        self.update()
        if save:
            self.state["theme"] = self.theme_name
            self.state["accent_color"] = self.accent_color
            self.state["border_tint"] = self.border_tint
            self._save()

    # ------------------------------------------------------------------ tray
    def _make_tray_icon(self):
        icon_file = resource_path(os.path.join("assets", "icon.ico"))
        icon = QIcon(icon_file) if os.path.exists(icon_file) else self.windowIcon()
        if icon.isNull():
            pm = QPixmap(64, 64)
            pm.fill(Qt.transparent)
            p = QPainter(pm)
            p.setRenderHint(QPainter.Antialiasing, True)
            t = theme.current()
            g = QLinearGradient(0, 0, 64, 64)
            g.setColorAt(0.0, QColor(t.accent_hi))
            g.setColorAt(1.0, QColor(t.accent2))
            p.setPen(Qt.NoPen)
            p.setBrush(QBrush(g))
            p.drawRoundedRect(QRectF(2, 2, 60, 60), 18, 18)
            paint_icon(p, "note", QRectF(12, 12, 40, 40), QColor(255, 255, 255), 3.0)
            p.end()
            icon = QIcon(pm)
        return icon

    def _style_tray_menu(self):
        menu = getattr(self, "_tray_menu", None)
        if menu is None:
            return
        t = theme.current()
        bg = QColor(t.menu_bg)
        bg.setAlpha(248)
        hover = QColor(t.accent if t.dark else t.chip_hover)
        menu.setStyleSheet(
            f"QMenu{{background:{rgba(bg)};color:{rgba(t.text)};border:1px solid {rgba(t.border_b)};"
            f"border-radius:12px;padding:6px;}}"
            f"QMenu::item{{padding:7px 24px 7px 14px;border-radius:8px;background:transparent;}}"
            f"QMenu::item:selected{{background:{rgba(hover)};color:{rgba(t.on_accent) if t.dark else rgba(t.text)};}}"
            f"QMenu::item:disabled{{color:{rgba(t.text3)};}}"
            f"QMenu::separator{{height:1px;background:{rgba(t.border_b)};margin:5px 8px;}}"
            f"QMenu::indicator{{width:10px;height:10px;border-radius:5px;}}"
            f"QMenu::indicator:unchecked{{background:transparent;border:1px solid {rgba(t.border_b)};}}"
            f"QMenu::indicator:checked{{background:{rgba(t.accent)};border:1px solid {rgba(t.accent_hi)};}}")

    def _init_tray(self):
        if not QSystemTrayIcon.isSystemTrayAvailable():
            self.close_to_tray = False
            self.panel.set_tray_available(False)
            self.state["close_to_tray"] = False
            return
        tray = QSystemTrayIcon(self._make_tray_icon(), self)
        menu = QMenu(self)
        menu.setFont(theme.font(12.5, theme.MEDIUM))
        self._tray_menu = menu
        self._style_tray_menu()

        act_show = menu.addAction("Mostrar Lumen")
        act_show.triggered.connect(self._tray_restore)
        menu.addSeparator()
        self._tray_toggle_act = menu.addAction("Tocar")
        self._tray_toggle_act.triggered.connect(self.toggle_play)
        act_prev = menu.addAction("Anterior")
        act_prev.triggered.connect(self.prev_track)
        act_next = menu.addAction("Próxima")
        act_next.triggered.connect(lambda: self.next_track(auto=False))
        self._tray_track_acts = [self._tray_toggle_act, act_prev, act_next]
        menu.addSeparator()
        act_tray = menu.addAction("Fechar para bandeja")
        act_tray.setCheckable(True)
        act_tray.setChecked(self.close_to_tray)
        act_tray.triggered.connect(self.set_close_to_tray)
        self._tray_toggle_act_check = act_tray
        menu.addAction("Sair").triggered.connect(self._tray_quit)

        tray.setContextMenu(menu)
        tray.activated.connect(self._on_tray_activated)
        self._tray = tray
        self._update_tray_tooltip()
        tray.show()
        self.panel.set_tray_available(True)

    def _on_tray_activated(self, reason):
        if reason in (QSystemTrayIcon.ActivationReason.Trigger, QSystemTrayIcon.ActivationReason.DoubleClick):
            self._tray_restore()

    def _use_native_hide(self):
        try:
            return (sys.platform == "win32"
                    and QGuiApplication.platformName() == "windows"
                    and os.environ.get("QT_QPA_PLATFORM", "windows") in ("", "windows"))
        except Exception:
            return False

    def _hide_to_tray(self):
        """Hide the window without freezing audio or Qt's repaint state.

        Qt's QWidget.hide() on a frameless layered window can block for hundreds
        of milliseconds while holding the GIL, which starves the audio thread.
        ShowWindow(SW_HIDE) does that heavy work with the GIL released. Calling
        QWidget.hide() right after is nearly instant and keeps Qt's window state
        consistent, so a later show() always restores painting and input.
        """
        if self._use_native_hide():
            try:
                hwnd = int(self.winId())
                ctypes.windll.user32.ShowWindow(hwnd, 0)  # SW_HIDE
            except Exception:
                pass
        self.hide()

    def _tray_restore(self):
        if self.isMinimized():
            self.showNormal()
        else:
            self.show()
        self.raise_()
        self.activateWindow()
        self._restore_timer.start()

    def _tray_quit(self):
        self._quitting = True
        if self.isVisible():
            self.close()
        else:
            self._shutdown()
            app = QApplication.instance()
            if app is not None:
                app.quit()

    def set_close_to_tray(self, flag):
        flag = bool(flag) and self._tray is not None
        self.close_to_tray = flag
        self.state["close_to_tray"] = flag
        self.panel.set_close_to_tray(flag)
        act = getattr(self, "_tray_toggle_act_check", None)
        if act is not None:
            act.blockSignals(True)
            act.setChecked(flag)
            act.blockSignals(False)
        self.titlebar.btn_close.setToolTip("Fechar para bandeja" if flag else "Fechar")
        self._save()

    def _update_tray_tooltip(self):
        tray = getattr(self, "_tray", None)
        if tray is None:
            return
        if 0 <= self.current < len(self.tracks):
            tr = self.tracks[self.current]
            tray.setToolTip(f"{APP_NAME} — {tr.title}\n{tr.display_artist}")
        else:
            tray.setToolTip(f"{APP_NAME} — player de música offline")

    # ----------------------------------------------------------- window/UI
    def _on_backdrop(self):
        self.update()
        for panel in self.findChildren(GlassPanel):
            panel.update()

    def _sync_window_chrome(self):
        mx = self.isMaximized()
        self.root_layout.setContentsMargins(*((0, 6, 0, 0) if mx else (16, 12, 16, 16)))
        self.content_layout.setContentsMargins(*((12, 0, 12, 12) if mx else (0, 0, 0, 0)))
        self.titlebar.layout().setContentsMargins(*((18, 0, 8, 0) if mx else (8, 0, 0, 0)))
        self._place_panel()
        self._place_eq_panel()
        self.update()

    def toggle_max(self):
        if self.isMaximized():
            self.showNormal()
        else:
            self.showMaximized()

    def changeEvent(self, event):
        super().changeEvent(event)
        if event.type() == QEvent.WindowStateChange and hasattr(self, "titlebar"):
            self._sync_window_chrome()
            if not self.isMinimized() and self.isVisible() and hasattr(self, "_restore_timer"):
                self._restore_timer.start()

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if hasattr(self, "backdrop"):
            if hasattr(self, "_resize_backdrop_timer") and self.isVisible():
                self._resize_backdrop_timer.start()
            else:
                self.backdrop.render(self.width(), self.height(), self.devicePixelRatioF())
        if hasattr(self, "panel"):
            self._place_panel()
        if hasattr(self, "dock") and hasattr(self, "eq_panel"):
            self._place_eq_panel()
        self.update()

    def _render_backdrop_after_resize(self):
        self.backdrop.render(self.width(), self.height(), self.devicePixelRatioF())
        self._on_backdrop()

    def showEvent(self, event):
        super().showEvent(event)
        QTimer.singleShot(0, self._after_show)

    def _after_show(self):
        if not self.isVisible() or self.isMinimized():
            return
        if hasattr(self, "_resize_backdrop_timer"):
            self._resize_backdrop_timer.stop()
        self.backdrop.render(self.width(), self.height(), self.devicePixelRatioF())
        self._refresh_after_restore()

    def _refresh_after_restore(self):
        """Force a full repaint and re-map after show/restore/minimize.

        On Windows a frameless translucent window can keep a stale snapshot
        after being restored from the taskbar (or after being hidden): Qt's
        WA_Mapped attribute is cleared while minimized/hidden and, when the
        window is brought back by the shell, the backing store may stop
        flushing to the screen. Restoring the attribute and repainting the
        whole window guarantees the interface comes back alive.
        """
        if not self.isVisible() or self.isMinimized():
            return
        if not self.testAttribute(Qt.WA_Mapped):
            self.setAttribute(Qt.WA_Mapped, True)
        self._sync_window_chrome()
        self._place_panel()
        self._place_eq_panel()
        for panel in self.findChildren(GlassPanel):
            panel.update()
        self.update()
        self.repaint()

    def paintEvent(self, event):
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.setRenderHint(QPainter.SmoothPixmapTransform, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        rad = 0.0 if self.isMaximized() else 28.0
        clip = QPainterPath()
        clip.addRoundedRect(r, rad, rad)
        p.save()
        p.setClipPath(clip)
        if not self.backdrop.raw.isNull():
            raw = self.backdrop.raw
            if raw.width() != int(round(self.width() * raw.devicePixelRatio())) or \
                    raw.height() != int(round(self.height() * raw.devicePixelRatio())):
                p.drawPixmap(QRectF(0, 0, self.width(), self.height()), raw, QRectF(raw.rect()))
            else:
                p.drawPixmap(0, 0, raw)
        for panel in (self.sidebar, self.now_card, self.dock, self.panel, self.eq_panel):
            if not panel.isVisible():
                continue
            tl = panel.mapTo(self, QPoint(0, 0))
            rect = QRectF(tl.x(), tl.y(), panel.width(), panel.height())
            if panel is self.panel or panel is self.eq_panel:
                draw_soft_shadow(p, rect, 24, spread=30, dy=12, alpha=0.5, steps=14)
            else:
                draw_soft_shadow(p, rect, panel.radius, spread=18, dy=8,
                                 alpha=t.shadow_alpha, steps=10)
        p.restore()
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QColor(255, 255, 255, 40 if t.dark else 130), 1.0))
        p.drawPath(clip)
        p.end()

    # ---------------------------------------------------------- edge resize
    def _edges_at(self, pos):
        if self.isMaximized():
            return Qt.Edges()
        m = 7
        w, h = self.width(), self.height()
        edges = Qt.Edges()
        if pos.x() <= m:
            edges |= Qt.LeftEdge
        if pos.x() >= w - m:
            edges |= Qt.RightEdge
        if pos.y() <= m:
            edges |= Qt.TopEdge
        if pos.y() >= h - m:
            edges |= Qt.BottomEdge
        return edges

    def mouseMoveEvent(self, event):
        if event.buttons() == Qt.NoButton:
            edges = self._edges_at(event.position().toPoint())
            if (edges & Qt.LeftEdge and edges & Qt.TopEdge) or (edges & Qt.RightEdge and edges & Qt.BottomEdge):
                self.setCursor(Qt.SizeFDiagCursor)
            elif (edges & Qt.RightEdge and edges & Qt.TopEdge) or (edges & Qt.LeftEdge and edges & Qt.BottomEdge):
                self.setCursor(Qt.SizeBDiagCursor)
            elif edges & (Qt.LeftEdge | Qt.RightEdge):
                self.setCursor(Qt.SizeHorCursor)
            elif edges & (Qt.TopEdge | Qt.BottomEdge):
                self.setCursor(Qt.SizeVerCursor)
            else:
                self.unsetCursor()
        super().mouseMoveEvent(event)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            edges = self._edges_at(event.position().toPoint())
            if edges:
                wh = self.windowHandle()
                if wh is not None:
                    try:
                        wh.startSystemResize(edges)
                    except Exception:
                        pass
                return
        super().mousePressEvent(event)

    # ------------------------------------------------------- drag and drop
    def dragEnterEvent(self, event):
        if event.mimeData().hasUrls():
            event.acceptProposedAction()

    def dropEvent(self, event):
        paths = [u.toLocalFile() for u in event.mimeData().urls() if u.isLocalFile()]
        if not paths:
            return
        imgs = [p for p in paths if os.path.isfile(p) and os.path.splitext(p)[1].lower() in IMAGE_EXTS]
        if imgs and len(imgs) == len(paths):
            self._add_photo_files(imgs)
        else:
            self.add_paths(paths)
        event.acceptProposedAction()

    # ------------------------------------------------------- global events
    def eventFilter(self, obj, event):
        et = event.type()
        if et == QEvent.MouseButtonPress:
            if QApplication.activeModalWidget() is not None:
                return super().eventFilter(obj, event)
            gp = event.globalPosition().toPoint()
            if self.panel.isVisible():
                in_panel = self.panel.rect().contains(self.panel.mapFromGlobal(gp))
                b = self.titlebar.btn_custom
                in_btn = b.rect().contains(b.mapFromGlobal(gp))
                if not in_panel and not in_btn:
                    self.hide_panel()
            if self.eq_panel.isVisible():
                in_eq = self.eq_panel.rect().contains(self.eq_panel.mapFromGlobal(gp))
                b = self.btn_eq
                in_btn = b.rect().contains(b.mapFromGlobal(gp))
                if not in_eq and not in_btn:
                    self.hide_eq_panel()
        elif et == QEvent.KeyPress:
            if (not self.isActiveWindow() or QApplication.activePopupWidget() is not None
                    or QApplication.activeModalWidget() not in (None, self)):
                return super().eventFilter(obj, event)
            fw = QApplication.focusWidget()
            if isinstance(fw, QLineEdit):
                return False
            key = event.key()
            mods = event.modifiers()
            ctrl = bool(mods & Qt.ControlModifier)
            shift = bool(mods & Qt.ShiftModifier)
            alt = bool(mods & Qt.AltModifier)
            if key == Qt.Key_Space:
                self.toggle_play()
                return True
            if key == Qt.Key_Left:
                self._nudge(-5000)
                return True
            if key == Qt.Key_Right:
                self._nudge(5000)
                return True
            if key == Qt.Key_Up and not ctrl and not alt:
                self._change_volume(0.05)
                return True
            if key == Qt.Key_Down and not ctrl and not alt:
                self._change_volume(-0.05)
                return True
            if key == Qt.Key_S and not ctrl and not alt:
                self.toggle_shuffle()
                return True
            if key == Qt.Key_M and not ctrl and not alt:
                self.toggle_mute()
                return True
            if key == Qt.Key_E and not ctrl and not alt:
                self.toggle_eq_panel()
                return True
            if key == Qt.Key_Escape:
                if self.panel.isVisible():
                    self.hide_panel()
                    return True
                if self.eq_panel.isVisible():
                    self.hide_eq_panel()
                    return True
            if key == Qt.Key_F and ctrl:
                self.search.edit.setFocus()
                self.search.edit.selectAll()
                return True
            if key == Qt.Key_O and ctrl:
                if shift:
                    self.pick_folder()
                else:
                    self.pick_files()
                return True
        return super().eventFilter(obj, event)

    # --------------------------------------------------------------- state
    def _schedule_save(self):
        self._save_timer.start()

    def _save(self):
        if self._save_timer.isActive():
            self._save_timer.stop()
        self.state["tracks"] = [t.path for t in self.tracks]
        self.state["volume"] = self.volume
        self.state["muted"] = self.muted
        self.state["shuffle"] = self.shuffle
        self.state["repeat"] = self.repeat
        self.state["theme"] = self.theme_name
        self.state["photos"] = list(self.photos)
        self.state["photo_index"] = self.photo_index
        self.state["opacity"] = self.opacity
        self.state["eq_preset"] = self.eq_preset
        self.state["eq_gains"] = [float(g) for g in self.eq_gains]
        self.state["close_to_tray"] = bool(self.close_to_tray)
        self.state["tray_hint_shown"] = bool(self.tray_hint_shown)
        self.state["accent_color"] = self.accent_color
        self.state["border_tint"] = float(self.border_tint)
        self.state["sort_mode"] = self.sort_mode
        self.state["list_scale"] = float(self.list_scale)
        self.state["sidebar_width"] = int(self.sidebar_width)
        self.state["fx"] = 3
        self.state["volume_v2"] = True
        if 0 <= self.current < len(self.tracks):
            self.state["last_track"] = self.tracks[self.current].path
        else:
            self.state["last_track"] = None
        if not self.isMaximized() and not self.isMinimized():
            self.state["size"] = [self.width(), self.height()]
        self.store.save(self.state)

    def _shutdown(self):
        if self._shutdown_done:
            return
        self._shutdown_done = True
        self._save()
        if self._worker is not None:
            try:
                self._worker.wait(1500)
            except Exception:
                pass
        try:
            self.engine.shutdown()
        except Exception:
            pass
        if self._tray is not None:
            try:
                self._tray.hide()
            except Exception:
                pass
        app = QApplication.instance()
        if app is not None:
            app.removeEventFilter(self)

    def closeEvent(self, event):
        can_tray = (self.close_to_tray and self._tray is not None
                    and QSystemTrayIcon.isSystemTrayAvailable())
        if not self._quitting and can_tray:
            event.ignore()
            self._save()
            self._hide_to_tray()
            if not self.tray_hint_shown:
                self.tray_hint_shown = True
                self.state["tray_hint_shown"] = True
                try:
                    self._tray.showMessage(
                        APP_NAME,
                        "O Lumen continua tocando na bandeja. Clique no ícone para reabrir.",
                        QSystemTrayIcon.MessageIcon.Information, 5000)
                except Exception:
                    pass
                self._save()
            return
        self._shutdown()
        event.accept()
        app = QApplication.instance()
        if app is not None:
            QTimer.singleShot(0, app.quit)


def _selftest(out_path):
    """Hidden diagnostic: checks that bundled multimedia plugins can play a local file."""
    import json
    import math
    import struct
    import tempfile
    import wave

    os.environ["QT_QPA_PLATFORM"] = "offscreen"
    QGuiApplication.setHighDpiScaleFactorRoundingPolicy(
        Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    app = QApplication([])
    wav = os.path.join(tempfile.gettempdir(), "lumen_selftest.wav")
    sr = 44100
    with wave.open(wav, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sr)
        frames = bytearray()
        for i in range(sr * 3):
            v = int(0.25 * 32767 * math.sin(2 * math.pi * 330 * i / sr))
            frames += struct.pack("<h", v)
        w.writeframes(bytes(frames))
    engine = AudioEngine()
    engine.set_volume(0.8)
    engine.set_eq(EQ_PRESET_GAINS["rock"])
    player = engine.player
    player.setSource(QUrl.fromLocalFile(wav))
    player.play()
    t0 = time.time()
    max_pos = 0
    sink_active_seen = False
    while time.time() - t0 < 2.5:
        app.processEvents()
        time.sleep(0.02)
        max_pos = max(max_pos, player.position())
        sink_active_seen = sink_active_seen or engine.output_active()
    dur = player.duration()
    res = {
        "state": str(player.playbackState()),
        "max_pos_ms": max_pos,
        "duration_ms": dur,
        "error": str(player.error()),
        "error_string": player.errorString(),
        "engine": "AudioEngine",
        "buffers": int(engine.buffers_received),
        "sink_active": bool(sink_active_seen),
        "buffered_ms": round(engine.buffered_ms(), 1),
    }
    engine.shutdown()
    try:
        os.remove(wav)
    except OSError:
        pass
    ok = ("PlayingState" in res["state"] and max_pos > 300 and dur > 2500
          and res["buffers"] > 0)
    res["ok"] = ok
    try:
        with open(out_path, "w", encoding="utf-8") as f:
            json.dump(res, f)
    except Exception:
        pass
    return 0 if ok else 1


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "--selftest":
        sys.exit(_selftest(sys.argv[2]))
    QGuiApplication.setHighDpiScaleFactorRoundingPolicy(
        Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    QApplication.setApplicationName(APP_NAME)
    QApplication.setOrganizationName(APP_NAME)
    app = QApplication(sys.argv)
    app.setQuitOnLastWindowClosed(False)
    theme.init_fonts()
    icon_file = resource_path(os.path.join("assets", "icon.ico"))
    if os.path.exists(icon_file):
        app.setWindowIcon(QIcon(icon_file))
    store = Store()
    state = store.load()
    win = MainWindow(store, state)
    win.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
