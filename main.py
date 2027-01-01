"""Fedra Music - offline desktop music player with a monochrome liquid-glass UI."""

import ctypes
import os
import random
import sys
import time
import uuid

from PySide6.QtCore import QEvent, QPoint, QRectF, QSize, Qt, QThread, QTimer, QUrl, Signal
from PySide6.QtGui import QColor, QIcon, QImage, QPainter, QPixmap, QGuiApplication
from PySide6.QtMultimedia import QMediaPlayer
from PySide6.QtWidgets import (QApplication, QColorDialog, QFileDialog, QFrame, QHBoxLayout,
                               QInputDialog, QLabel, QLineEdit, QMenu, QMessageBox, QScrollArea,
                               QSizePolicy, QStackedWidget, QSystemTrayIcon, QVBoxLayout, QWidget)

from fedra import APP_NAME, __version__, theme
from fedra.audio import (AudioEngine, EQ_PRESET_GAINS, EQ_PRESET_KEYS, clamp_gains)
from fedra.backdrop import backdrop
from fedra.icons import paint_icon
from fedra.library import (AUDIO_EXTS, IMAGE_EXTS, SORT_MODES, Store, cover_for,
                           lyrics_for, read_track)
from fedra.widgets import (ColorSwatch, EQPopup, EQWidget, ElidedLabel, HeroCover, HLine,
                           IconButton, LyricsPanel, MiniCover, NavItem, PillButton,
                           PlayButton, PlaylistCard, ResizeHandle, SearchBox, SeekSlider,
                           SegmentedControl, SurfaceCard, TrackListView, apply_theme,
                           make_label, paint_glass_panel, rgba, set_default_cover, styled_menu)

FAVORITES_ID = "__favorites__"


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
    """Fedra witch-hat logo icon + app name in the top bar."""

    def __init__(self, parent=None):
        super().__init__(parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 0, 4, 0)
        lay.setSpacing(8)
        self._glyph = QWidget()
        self._glyph.setFixedSize(22, 22)
        lay.addWidget(self._glyph)
        self._title = make_label("Fedra Music", 16, theme.BOLD, "text")
        lay.addWidget(self._title)
        self._glyph.paintEvent = self._paint_glyph

    def _paint_glyph(self, event):
        t = theme.current()
        p = QPainter(self._glyph)
        p.setRenderHint(QPainter.Antialiasing, True)
        paint_icon(p, "hat", QRectF(1, 1, 20, 20), t.accent_hi if t.dark else t.accent, 1.8)
        p.end()

    def refresh(self):
        self._glyph.update()


class TopBar(QWidget):
    def __init__(self, window, parent=None):
        super().__init__(parent)
        self.win = window
        self._drag_pos = None
        self.setFixedHeight(50)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(14, 6, 10, 6)
        lay.setSpacing(10)

        self.brand = BrandMark()
        lay.addWidget(self.brand)
        lay.addSpacing(8)

        self.btn_back = IconButton("chevron_left", 28, 16, "Voltar")
        self.btn_fwd = IconButton("chevron_right", 28, 16, "Avançar")
        lay.addWidget(self.btn_back)
        lay.addWidget(self.btn_fwd)
        lay.addSpacing(4)

        self.search = SearchBox("Buscar músicas, artistas ou álbuns...")
        self.search.setMinimumWidth(220)
        self.search.setMaximumWidth(360)
        self.search.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)
        lay.addWidget(self.search, 1)

        lay.addStretch(2)

        self.btn_min = IconButton("minimize", 32, 13, "Minimizar")
        self.btn_max = IconButton("maximize", 32, 12, "Maximizar")
        self.btn_close = IconButton("close", 32, 13, "Fechar", danger_hover=True)
        lay.addWidget(self.btn_min)
        lay.addWidget(self.btn_max)
        lay.addWidget(self.btn_close)
        self.setAttribute(Qt.WA_TranslucentBackground, True)

    def paintEvent(self, event):
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(8.5, 4.5, -8.5, -4.5)
        paint_glass_panel(p, self, r, 17.0, t, alt=False, border=True, glass=True, mul=0.74)
        p.end()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton and not self.win.isMaximized():
            self._drag_pos = event.globalPosition().toPoint() - self.win.frameGeometry().topLeft()
            event.accept()

    def mouseMoveEvent(self, event):
        if self._drag_pos is not None and (event.buttons() & Qt.LeftButton) and not self.win.isMaximized():
            self.win.move(event.globalPosition().toPoint() - self._drag_pos)
            event.accept()

    def mouseReleaseEvent(self, event):
        self._drag_pos = None

    def mouseDoubleClickEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.win.toggle_maximize()


class MainWindow(QWidget):
    def __init__(self, store, state):
        super().__init__()
        try:
            if sys.getswitchinterval() > 0.0005:
                sys.setswitchinterval(0.0005)
        except Exception:
            pass
        self.store = store
        self.state = state
        self.theme_name = state.get("theme", "dark")
        self.accent_color = theme.normalize_accent(state.get("accent_color", theme.DEFAULT_ACCENT))
        theme.set_theme(self.theme_name, self.accent_color)

        # Monochrome liquid-glass backdrop settings
        self.bg_photo = str(state.get("bg_photo") or "")
        try:
            self.bg_opacity = max(0.0, min(1.0, float(state.get("bg_opacity", 0.55))))
        except Exception:
            self.bg_opacity = 0.55
        try:
            self.surface_opacity = max(0.0, min(1.0, float(state.get("surface_opacity", 0.80))))
        except Exception:
            self.surface_opacity = 0.80
        backdrop.set_photo_opacity(self.bg_opacity)
        backdrop.set_surface_opacity(self.surface_opacity)
        bg_path = self.store.background_path(self.bg_photo)
        if not (bg_path and backdrop.set_photo(bg_path)):
            if self.bg_photo:
                self.bg_photo = ""
                self.state["bg_photo"] = ""
            backdrop.set_photo("")
        self.bg_photo_path = backdrop.photo_path

        # Load default Fedra cover art
        cov_file = resource_path(os.path.join("assets", "default_cover.png"))
        if os.path.exists(cov_file):
            set_default_cover(QPixmap(cov_file))

        # Library & collections
        self.tracks = []
        for p in state.get("tracks") or []:
            try:
                self.tracks.append(read_track(p))
            except Exception:
                pass
        self._track_by_key = {norm_key(t.path): t for t in self.tracks}
        self._add_order = {norm_key(t.path): i for i, t in enumerate(self.tracks)}
        self.favorites = list(state.get("favorites") or [])
        self._fav_keys = {norm_key(p) for p in self.favorites}
        self.playlists = [dict(pl, tracks=list(pl.get("tracks") or []))
                          for pl in (state.get("playlists") or [])]
        self.recent = list(state.get("recent") or [])
        raw_counts = state.get("play_counts")
        self.play_counts = {}
        if isinstance(raw_counts, dict):
            for k, v in raw_counts.items():
                try:
                    n = int(v)
                except Exception:
                    continue
                if isinstance(k, str) and k and n > 0:
                    self.play_counts[k] = n

        # Playback state
        self.queue = list(self.tracks)  # currently active playback list
        self.current_key = ""
        self.volume = float(state.get("volume", 0.8))
        self.muted = bool(state.get("muted", False))
        self.shuffle = bool(state.get("shuffle", False))
        self.repeat = state.get("repeat", "off")
        self.eq_preset = state.get("eq_preset", "flat")
        self.eq_gains = clamp_gains(state.get("eq_gains"))
        self.sort_mode = state.get("sort_mode", "added")
        if self.sort_mode not in SORT_MODES:
            self.sort_mode = "added"
        self.list_scale = float(state.get("list_scale", 1.0))
        self.sidebar_width = int(state.get("sidebar_width", 410))
        self.show_lyrics = bool(state.get("show_lyrics", True))
        self.close_to_tray = bool(state.get("close_to_tray", True))
        self.tray_hint_shown = bool(state.get("tray_hint_shown", False))

        # Navigation state
        self._view = ("library", None)  # (kind, id): library | playlists | playlist | recent | settings
        self._nav_hist = [("library", None)]
        self._nav_idx = 0
        self._zen_mode = False

        # Runtime state
        self.shuffle_queue = []
        self.history = []
        self._seeking = False
        self._phase = 0.0
        self._pending_paths = []
        self._worker = None
        self._quitting = False
        self._shutdown_done = False
        self._tray = None
        self._tray_menu = None
        self._tray_toggle_act = None
        self._tray_track_acts = []
        self._resize_edge = None
        self._resize_origin = None
        self._resize_geom = None
        self._syncing_settings = False

        self.setWindowFlags(Qt.FramelessWindowHint | Qt.Window)
        self.setAttribute(Qt.WA_TranslucentBackground, False)
        self.setAcceptDrops(True)
        self.setMouseTracking(True)
        self.setMinimumSize(1060, 660)
        self.setWindowTitle(APP_NAME)

        icon_file = resource_path(os.path.join("assets", "icon.ico"))
        if os.path.exists(icon_file):
            self.setWindowIcon(QIcon(icon_file))

        w, h = 1320, 780
        try:
            sw, sh = state.get("size") or [1320, 780]
            w = max(1060, min(4000, int(sw)))
            h = max(660, min(3000, int(sh)))
        except Exception:
            pass
        self.resize(w, h)

        self._eq_timer = QTimer(self)
        self._eq_timer.setInterval(95)
        self._eq_timer.timeout.connect(self._eq_tick)
        self._save_timer = QTimer(self)
        self._save_timer.setSingleShot(True)
        self._save_timer.setInterval(350)
        self._save_timer.timeout.connect(self._save)
        self._restore_timer = QTimer(self)
        self._restore_timer.setSingleShot(True)
        self._restore_timer.setInterval(0)
        self._restore_timer.timeout.connect(self._refresh_after_restore)

        self._build_ui()
        self._init_player()
        self._apply_theme(save=False)
        self._init_tray()
        self._apply_state_to_controls()
        self._refresh_sidebar_view()
        self._restore_last_track()

        app = QApplication.instance()
        if app is not None:
            app.installEventFilter(self)

    # ------------------------------------------------------------------ UI
    def _build_ui(self):
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)

        self.topbar = TopBar(self, self)
        self.topbar.btn_min.clicked.connect(self.showMinimized)
        self.topbar.btn_max.clicked.connect(self.toggle_maximize)
        self.topbar.btn_close.clicked.connect(self.close)
        self.topbar.btn_back.clicked.connect(self._nav_back)
        self.topbar.btn_fwd.clicked.connect(self._nav_forward)
        self.topbar.search.textChanged.connect(self._on_search)
        root.addWidget(self.topbar)

        body_host = QWidget()
        body_host.setAttribute(Qt.WA_TranslucentBackground, True)
        self.body_layout = QHBoxLayout(body_host)
        self.body_layout.setContentsMargins(12, 4, 12, 10)
        self.body_layout.setSpacing(0)

        self._build_sidebar()
        self.body_layout.addWidget(self.sidebar)

        self.sidebar_handle = ResizeHandle(self)
        self.sidebar_handle.dragged.connect(self._on_sidebar_drag)
        self.sidebar_handle.dragFinished.connect(self._save)
        self.body_layout.addWidget(self.sidebar_handle)

        self._build_center()
        self.body_layout.addWidget(self.center_card, 1)

        self.lyrics_gap = QWidget()
        self.lyrics_gap.setFixedWidth(10)
        self.lyrics_gap.setAttribute(Qt.WA_TranslucentBackground, True)
        self.body_layout.addWidget(self.lyrics_gap)

        self.lyrics_panel = LyricsPanel(self)
        self.lyrics_panel.setFixedWidth(312)
        self.lyrics_panel.closeRequested.connect(lambda: self.set_lyrics_visible(False))
        self.lyrics_panel.lineActivated.connect(self._on_lyric_clicked)
        self.body_layout.addWidget(self.lyrics_panel)

        root.addWidget(body_host, 1)

        self._build_dock()
        self.dock_wrap = QWidget(self)
        self.dock_wrap.setAttribute(Qt.WA_TranslucentBackground, True)
        dw = QVBoxLayout(self.dock_wrap)
        dw.setContentsMargins(12, 2, 12, 12)
        dw.setSpacing(0)
        dw.addWidget(self.dock)
        root.addWidget(self.dock_wrap)

        self.eq_popup = EQPopup(self)
        self.eq_popup.hide()
        self.eq_popup.changed.connect(self._on_eq_changed)
        self.eq_popup.closeRequested.connect(self.eq_popup.hide)

    def _build_sidebar(self):
        self.sidebar = SurfaceCard(radius=18, parent=self)
        self.sidebar.setFixedWidth(self._clamped_sidebar_width(self.sidebar_width))
        sb = QVBoxLayout(self.sidebar)
        sb.setContentsMargins(10, 10, 10, 10)
        sb.setSpacing(8)

        nav_box = QVBoxLayout()
        nav_box.setContentsMargins(0, 0, 0, 0)
        nav_box.setSpacing(2)
        self.nav_library = NavItem("home", "Biblioteca")
        self.nav_playlists = NavItem("playlist", "Playlists")
        self.nav_recent = NavItem("clock", "Tocadas recentemente")
        self.nav_settings = NavItem("settings", "Configurações")
        self.nav_library.clicked.connect(lambda: self._navigate(("library", None)))
        self.nav_playlists.clicked.connect(lambda: self._navigate(("playlists", None)))
        self.nav_recent.clicked.connect(lambda: self._navigate(("recent", None)))
        self.nav_settings.clicked.connect(lambda: self._navigate(("settings", None)))
        for n in (self.nav_library, self.nav_playlists, self.nav_recent, self.nav_settings):
            nav_box.addWidget(n)
        sb.addLayout(nav_box)

        sb.addWidget(HLine())

        head = QHBoxLayout()
        head.setContentsMargins(6, 2, 2, 0)
        head.setSpacing(6)
        self.list_title = make_label("Músicas", 14.5, theme.DEMI, "text")
        head.addWidget(self.list_title)
        self.list_count = make_label("", 11.5, theme.REGULAR, "text3")
        head.addWidget(self.list_count)
        head.addStretch(1)
        self.sort_btn = IconButton("sort", 28, 14, "Ordenar músicas")
        self.sort_btn.clicked.connect(self._show_sort_menu)
        self.scale_btn = IconButton("scale", 28, 14, "Escala e largura da lista")
        self.scale_btn.clicked.connect(self._show_scale_menu)
        self.add_btn = IconButton("plus", 28, 14, "Adicionar músicas (Ctrl+O)")
        self.add_btn.clicked.connect(self.pick_files)
        self.folder_btn = IconButton("folder", 28, 14, "Adicionar pasta (Ctrl+Shift+O)")
        self.folder_btn.clicked.connect(self.pick_folder)
        for b in (self.sort_btn, self.scale_btn, self.add_btn, self.folder_btn):
            head.addWidget(b)
        sb.addLayout(head)

        self.track_scroll = QScrollArea()
        self.track_scroll.setProperty("scrollable", True)
        self.track_scroll.setWidgetResizable(True)
        self.track_scroll.setFrameShape(QFrame.NoFrame)
        self.track_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.track_scroll.viewport().setAutoFillBackground(False)
        self.track_list = TrackListView(scale=self.list_scale)
        self.track_list.playRequested.connect(self._on_track_row_play)
        self.track_list.favoriteRequested.connect(self.toggle_favorite)
        self.track_list.removeRequested.connect(self._on_track_row_remove)
        self.track_list.addToPlaylistRequested.connect(self.add_track_to_playlist)
        self.track_list.newPlaylistWithTrackRequested.connect(self._new_playlist_with_track)
        self.track_scroll.setWidget(self.track_list)

        self.empty_box = QWidget()
        self.empty_box.setAttribute(Qt.WA_TranslucentBackground, True)
        el = QVBoxLayout(self.empty_box)
        el.setContentsMargins(20, 20, 20, 20)
        el.setSpacing(10)
        el.addStretch(1)
        self.empty_label = make_label("", 12.5, theme.REGULAR, "text3")
        self.empty_label.setAlignment(Qt.AlignHCenter)
        self.empty_label.setWordWrap(True)
        el.addWidget(self.empty_label)
        empty_add = PillButton("Adicionar músicas", icon="plus", style="primary", height=34)
        empty_add.clicked.connect(self.pick_files)
        el.addWidget(empty_add, 0, Qt.AlignHCenter)
        el.addStretch(1)

        self.list_stack = QStackedWidget()
        self.list_stack.addWidget(self.track_scroll)
        self.list_stack.addWidget(self.empty_box)
        sb.addWidget(self.list_stack, 1)

    def _build_center(self):
        self.center_card = SurfaceCard(radius=18, parent=self)
        cl = QVBoxLayout(self.center_card)
        cl.setContentsMargins(0, 0, 0, 0)
        cl.setSpacing(0)

        self.center_stack = QStackedWidget()
        cl.addWidget(self.center_stack, 1)

        # Page 0: Now Playing Hero
        now_page = QWidget()
        now_page.setAttribute(Qt.WA_TranslucentBackground, True)
        nl = QVBoxLayout(now_page)
        nl.setContentsMargins(20, 20, 20, 18)
        nl.setSpacing(16)

        self.hero_cover = HeroCover()
        nl.addWidget(self.hero_cover, 1)

        meta_row = QHBoxLayout()
        meta_row.setContentsMargins(2, 0, 2, 0)
        meta_row.setSpacing(12)
        meta_col = QVBoxLayout()
        meta_col.setSpacing(3)
        self.hero_title = ElidedLabel("Nada tocando", 21, theme.BOLD, "text")
        self.hero_artist = ElidedLabel("Fedra Music", 14, theme.MEDIUM, "text2")
        self.hero_album = ElidedLabel("Adicione músicas ou arraste arquivos para cá", 12.5, theme.REGULAR, "text3")
        meta_col.addWidget(self.hero_title)
        meta_col.addWidget(self.hero_artist)
        meta_col.addWidget(self.hero_album)
        meta_row.addLayout(meta_col, 1)

        right_meta = QVBoxLayout()
        right_meta.setAlignment(Qt.AlignBottom | Qt.AlignRight)
        right_meta.setSpacing(6)
        self.hero_fav_btn = IconButton("heart", 34, 19, "Favoritar música")
        self.hero_fav_btn.clicked.connect(self._toggle_current_favorite)
        right_meta.addWidget(self.hero_fav_btn, 0, Qt.AlignRight)
        self.hero_badge = make_label("", 10.5, theme.DEMI, "badge")
        self.hero_badge.hide()
        right_meta.addWidget(self.hero_badge, 0, Qt.AlignRight)
        meta_row.addLayout(right_meta)
        nl.addLayout(meta_row)
        self.center_stack.addWidget(now_page)

        # Page 1: Playlists Hub
        pl_page = QWidget()
        pl_page.setAttribute(Qt.WA_TranslucentBackground, True)
        pl_lay = QVBoxLayout(pl_page)
        pl_lay.setContentsMargins(24, 22, 24, 20)
        pl_lay.setSpacing(14)

        pl_head = QHBoxLayout()
        pl_head.addWidget(make_label("Playlists", 22, theme.BOLD, "text"))
        pl_head.addStretch(1)
        btn_new_pl = PillButton("Nova playlist", icon="plus", style="primary", height=34)
        btn_new_pl.clicked.connect(self._create_playlist)
        pl_head.addWidget(btn_new_pl)
        pl_lay.addLayout(pl_head)

        self.pl_scroll = QScrollArea()
        self.pl_scroll.setProperty("scrollable", True)
        self.pl_scroll.setWidgetResizable(True)
        self.pl_scroll.setFrameShape(QFrame.NoFrame)
        self.pl_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.pl_scroll.viewport().setAutoFillBackground(False)
        self.pl_host = QWidget()
        self.pl_host.setAttribute(Qt.WA_TranslucentBackground, True)
        self.pl_list_lay = QVBoxLayout(self.pl_host)
        self.pl_list_lay.setContentsMargins(0, 0, 6, 0)
        self.pl_list_lay.setSpacing(8)
        self.pl_list_lay.addStretch(1)
        self.pl_scroll.setWidget(self.pl_host)
        pl_lay.addWidget(self.pl_scroll, 1)
        self.center_stack.addWidget(pl_page)

        # Page 2: Settings
        self._build_settings_page()
        self.center_stack.addWidget(self.settings_scroll)

    def _build_settings_page(self):
        self.settings_scroll = QScrollArea()
        self.settings_scroll.setProperty("scrollable", True)
        self.settings_scroll.setWidgetResizable(True)
        self.settings_scroll.setFrameShape(QFrame.NoFrame)
        self.settings_scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        self.settings_scroll.viewport().setAutoFillBackground(False)

        host = QWidget()
        host.setAttribute(Qt.WA_TranslucentBackground, True)
        lay = QVBoxLayout(host)
        lay.setContentsMargins(18, 18, 18, 22)
        lay.setSpacing(14)

        lay.addWidget(make_label("Configurações", 22, theme.BOLD, "text"))

        # Appearance card
        app_card = SurfaceCard(radius=16, alt=True, border=True)
        al = QVBoxLayout(app_card)
        al.setContentsMargins(16, 14, 16, 14)
        al.setSpacing(12)
        al.addWidget(make_label("Aparência", 14, theme.DEMI, "text"))

        trow = QHBoxLayout()
        trow.addWidget(make_label("Tema", 12.5, theme.MEDIUM, "text2"))
        trow.addStretch(1)
        self.set_theme_seg = SegmentedControl(["Escuro", "Claro"], width=172, height=30)
        self.set_theme_seg.changed.connect(lambda idx: self.set_theme_name("dark" if idx == 0 else "light"))
        trow.addWidget(self.set_theme_seg)
        al.addLayout(trow)

        arow = QHBoxLayout()
        arow.addWidget(make_label("Cor de destaque", 12.5, theme.MEDIUM, "text2"))
        arow.addStretch(1)
        self.accent_swatches = []
        for label, hex_val in theme.ACCENT_PRESETS:
            sw = ColorSwatch(hex_val, label)
            sw.picked.connect(self.set_accent_color)
            arow.addWidget(sw)
            self.accent_swatches.append((hex_val, sw))
        self.custom_swatch = ColorSwatch("", "Escolher cor personalizada", custom=True)
        self.custom_swatch.customRequested.connect(self._pick_custom_accent)
        arow.addWidget(self.custom_swatch)
        al.addLayout(arow)

        bg_line = HLine()
        al.addWidget(bg_line)

        bg_row = QHBoxLayout()
        bg_row.setSpacing(8)
        bg_col = QVBoxLayout()
        bg_col.setSpacing(2)
        bg_col.addWidget(make_label("Foto de fundo", 12.5, theme.MEDIUM, "text2"))
        self.bg_name_lbl = ElidedLabel("Nenhuma foto escolhida", 11.5, theme.REGULAR, "text3")
        bg_col.addWidget(self.bg_name_lbl)
        bg_row.addLayout(bg_col, 1)
        self.bg_pick_btn = PillButton("Escolher foto", icon="image", height=32)
        self.bg_pick_btn.clicked.connect(self.choose_background_photo)
        bg_row.addWidget(self.bg_pick_btn)
        self.bg_remove_btn = PillButton("Remover", icon="trash", style="danger", height=32)
        self.bg_remove_btn.clicked.connect(self.remove_background_photo)
        bg_row.addWidget(self.bg_remove_btn)
        al.addLayout(bg_row)

        p_row = QHBoxLayout()
        p_row.addWidget(make_label("Opacidade da foto", 12.5, theme.MEDIUM, "text2"))
        p_row.addStretch(1)
        self.set_bg_opacity_val = make_label("55%", 12.5, theme.DEMI, "accent")
        p_row.addWidget(self.set_bg_opacity_val)
        al.addLayout(p_row)
        self.set_bg_opacity_slider = SeekSlider(height=20, track_h=4.0, knob_r=6.0)
        self.set_bg_opacity_slider.valueChanged.connect(self._on_settings_bg_opacity)
        self.set_bg_opacity_slider.dragEnded.connect(lambda _: self._save())
        al.addWidget(self.set_bg_opacity_slider)

        g_row = QHBoxLayout()
        g_row.addWidget(make_label("Opacidade das abas e painéis", 12.5, theme.MEDIUM, "text2"))
        g_row.addStretch(1)
        self.set_glass_opacity_val = make_label("80%", 12.5, theme.DEMI, "accent")
        g_row.addWidget(self.set_glass_opacity_val)
        al.addLayout(g_row)
        self.set_glass_opacity_slider = SeekSlider(height=20, track_h=4.0, knob_r=6.0)
        self.set_glass_opacity_slider.valueChanged.connect(self._on_settings_glass_opacity)
        self.set_glass_opacity_slider.dragEnded.connect(lambda _: self._save())
        al.addWidget(self.set_glass_opacity_slider)
        lay.addWidget(app_card)

        # Library & Scale card
        lib_card = SurfaceCard(radius=16, alt=True, border=True)
        ll = QVBoxLayout(lib_card)
        ll.setContentsMargins(16, 14, 16, 14)
        ll.setSpacing(12)
        ll.addWidget(make_label("Biblioteca e escala", 14, theme.DEMI, "text"))

        srow = QHBoxLayout()
        srow.addWidget(make_label("Escala da lista", 12.5, theme.MEDIUM, "text2"))
        srow.addStretch(1)
        self.set_scale_val = make_label("100%", 12.5, theme.DEMI, "accent")
        srow.addWidget(self.set_scale_val)
        ll.addLayout(srow)
        self.set_scale_slider = SeekSlider(height=20, track_h=4.0, knob_r=6.0)
        self.set_scale_slider.valueChanged.connect(self._on_settings_scale)
        self.set_scale_slider.dragEnded.connect(lambda _: self._save())
        ll.addWidget(self.set_scale_slider)

        wrow = QHBoxLayout()
        wrow.addWidget(make_label("Largura da coluna", 12.5, theme.MEDIUM, "text2"))
        wrow.addStretch(1)
        self.set_width_val = make_label("410 px", 12.5, theme.DEMI, "accent")
        wrow.addWidget(self.set_width_val)
        ll.addLayout(wrow)
        self.set_width_slider = SeekSlider(height=20, track_h=4.0, knob_r=6.0)
        self.set_width_slider.valueChanged.connect(self._on_settings_width)
        self.set_width_slider.dragEnded.connect(lambda _: self._save())
        ll.addWidget(self.set_width_slider)

        brow = QHBoxLayout()
        brow.setSpacing(8)
        b_add = PillButton("Adicionar", icon="plus", style="primary", height=32)
        b_add.clicked.connect(self.pick_files)
        b_dir = PillButton("Pasta", icon="folder", height=32)
        b_dir.clicked.connect(self.pick_folder)
        b_clr = PillButton("Limpar", icon="trash", style="danger", height=32)
        b_clr.clicked.connect(self._clear_library)
        brow.addWidget(b_add)
        brow.addWidget(b_dir)
        brow.addStretch(1)
        brow.addWidget(b_clr)
        ll.addLayout(brow)
        lay.addWidget(lib_card)

        # Equalizer card
        eq_card = SurfaceCard(radius=16, alt=True, border=True)
        el = QVBoxLayout(eq_card)
        el.setContentsMargins(16, 14, 16, 14)
        el.setSpacing(10)
        eqh = QHBoxLayout()
        eqh.addWidget(make_label("Equalizador (5 bandas)", 14, theme.DEMI, "text"))
        eqh.addStretch(1)
        btn_flat = PillButton("Zerar", height=26)
        btn_flat.clicked.connect(lambda: self._on_eq_changed("flat", list(EQ_PRESET_GAINS["flat"])))
        eqh.addWidget(btn_flat)
        el.addLayout(eqh)
        self.settings_eq = EQWidget()
        self.settings_eq.changed.connect(self._on_eq_changed)
        el.addWidget(self.settings_eq)
        lay.addWidget(eq_card)

        # System card
        sys_card = SurfaceCard(radius=16, alt=True, border=True)
        sl = QVBoxLayout(sys_card)
        sl.setContentsMargins(16, 14, 16, 14)
        sl.setSpacing(10)
        sl.addWidget(make_label("Sistema", 14, theme.DEMI, "text"))
        crow = QHBoxLayout()
        crow.addWidget(make_label("Ao fechar a janela", 12.5, theme.MEDIUM, "text2"))
        crow.addStretch(1)
        self.set_close_seg = SegmentedControl(["Bandeja", "Sair"], width=172, height=30)
        self.set_close_seg.changed.connect(lambda idx: self.set_close_to_tray(idx == 0))
        crow.addWidget(self.set_close_seg)
        sl.addLayout(crow)
        about = make_label(
            f"{APP_NAME} v{__version__} · Player offline · Dados em {self.store.state_path}",
            11.5, theme.REGULAR, "text3"
        )
        about.setWordWrap(True)
        sl.addWidget(about)
        lay.addWidget(sys_card)

        lay.addStretch(1)
        self.settings_scroll.setWidget(host)

    def _build_dock(self):
        self.dock = SurfaceCard(radius=22, parent=self)
        self.dock.setFixedHeight(76)
        dl = QHBoxLayout(self.dock)
        dl.setContentsMargins(16, 8, 16, 8)
        dl.setSpacing(14)

        # Left: mini track info
        left = QWidget()
        left.setFixedWidth(290)
        ll = QHBoxLayout(left)
        ll.setContentsMargins(0, 0, 0, 0)
        ll.setSpacing(12)
        self.mini_cover = MiniCover(50)
        ll.addWidget(self.mini_cover)
        mcol = QVBoxLayout()
        mcol.setSpacing(1)
        mcol.addStretch(1)
        self.mini_title = ElidedLabel("Nada tocando", 13, theme.DEMI, "text")
        self.mini_artist = ElidedLabel("Fedra Music", 11.5, theme.REGULAR, "text2")
        mcol.addWidget(self.mini_title)
        mcol.addWidget(self.mini_artist)
        off_row = QHBoxLayout()
        off_row.setContentsMargins(0, 1, 0, 0)
        off_row.setSpacing(4)
        off_icon = QWidget()
        off_icon.setFixedSize(12, 12)
        off_icon.paintEvent = lambda e: self._paint_small_icon(off_icon, "offline")
        off_row.addWidget(off_icon)
        self.mini_mode_lbl = make_label("Offline", 10.5, theme.REGULAR, "text3")
        off_row.addWidget(self.mini_mode_lbl)
        off_row.addStretch(1)
        mcol.addLayout(off_row)
        mcol.addStretch(1)
        ll.addLayout(mcol, 1)
        self.dock_fav_btn = IconButton("heart", 30, 16, "Favoritar música")
        self.dock_fav_btn.clicked.connect(self._toggle_current_favorite)
        ll.addWidget(self.dock_fav_btn)
        dl.addWidget(left)

        # Center: transport + seek bar
        center = QVBoxLayout()
        center.setContentsMargins(0, 0, 0, 0)
        center.setSpacing(4)

        ctrl = QHBoxLayout()
        ctrl.setSpacing(12)
        ctrl.addStretch(1)
        self.btn_shuffle = IconButton("shuffle", 32, 16, "Modo aleatório (S)")
        self.btn_shuffle.clicked.connect(self.toggle_shuffle)
        self.btn_prev = IconButton("prev", 34, 17, "Anterior")
        self.btn_prev.clicked.connect(self.prev_track)
        self.btn_play = PlayButton(44)
        self.btn_play.clicked.connect(self.toggle_play)
        self.btn_next = IconButton("next", 34, 17, "Próxima")
        self.btn_next.clicked.connect(lambda: self.next_track(auto=False))
        self.btn_repeat = IconButton("repeat", 32, 16, "Repetir")
        self.btn_repeat.clicked.connect(self.cycle_repeat)
        for b in (self.btn_shuffle, self.btn_prev, self.btn_play, self.btn_next, self.btn_repeat):
            ctrl.addWidget(b)
        ctrl.addStretch(1)
        center.addLayout(ctrl)

        seek_row = QHBoxLayout()
        seek_row.setSpacing(10)
        self.pos_lbl = make_label("00:00", 11, theme.REGULAR, "text3")
        self.pos_lbl.setFixedWidth(46)
        self.pos_lbl.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        self.seek = SeekSlider(height=18, track_h=3.6, knob_r=5.2)
        self.seek.dragStarted.connect(self._on_seek_start)
        self.seek.valueChanged.connect(self._on_seek_change)
        self.seek.dragEnded.connect(self._on_seek_end)
        self.dur_lbl = make_label("00:00", 11, theme.REGULAR, "text3")
        self.dur_lbl.setFixedWidth(46)
        seek_row.addWidget(self.pos_lbl)
        seek_row.addWidget(self.seek, 1)
        seek_row.addWidget(self.dur_lbl)
        center.addLayout(seek_row)
        dl.addLayout(center, 1)

        # Right: lyrics, eq, volume, scale, zen
        right = QWidget()
        right.setFixedWidth(290)
        rl = QHBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        rl.setSpacing(4)
        rl.addStretch(1)
        self.btn_lyrics = IconButton("lyrics", 32, 16, "Mostrar / ocultar letras (L)")
        self.btn_lyrics.clicked.connect(lambda: self.set_lyrics_visible(not self.show_lyrics))
        self.btn_eq = IconButton("eq", 32, 16, "Equalizador (E)")
        self.btn_eq.clicked.connect(self.toggle_eq_popup)
        self.btn_mute = IconButton("vol", 32, 16, "Silenciar / ativar som (M)")
        self.btn_mute.clicked.connect(self.toggle_mute)
        self.vol_slider = SeekSlider(height=18, track_h=3.6, knob_r=5.2)
        self.vol_slider.setFixedWidth(96)
        self.vol_slider.valueChanged.connect(self._on_volume_change)
        self.vol_slider.dragEnded.connect(lambda _: self._save())
        self.btn_scale_dock = IconButton("scale", 30, 15, "Escala da lista")
        self.btn_scale_dock.clicked.connect(self._show_scale_menu)
        self.btn_zen = IconButton("expand", 30, 15, "Modo focado (capa e letras)")
        self.btn_zen.clicked.connect(self.toggle_zen_mode)
        for w in (self.btn_lyrics, self.btn_eq, self.btn_mute, self.vol_slider,
                  self.btn_scale_dock, self.btn_zen):
            rl.addWidget(w)
        dl.addWidget(right)

    def _paint_small_icon(self, widget, name):
        t = theme.current()
        p = QPainter(widget)
        p.setRenderHint(QPainter.Antialiasing, True)
        paint_icon(p, name, QRectF(0, 0, widget.width(), widget.height()), t.text3, 1.7)
        p.end()

    # -------------------------------------------------------------- painting
    def paintEvent(self, event):
        t = theme.current()
        p = QPainter(self)
        if backdrop.has_photo():
            backdrop.paint_window(p, self.rect(), t)
        else:
            p.fillRect(self.rect(), t.window_bg)
        p.end()

    # -------------------------------------------------------------- audio
    def _init_player(self):
        self.engine = AudioEngine(self)
        self.player = self.engine.player
        self.player.positionChanged.connect(self._on_position)
        self.player.durationChanged.connect(self._on_duration)
        self.player.playbackStateChanged.connect(self._on_state)
        self.player.mediaStatusChanged.connect(self._on_media_status)
        self.engine.set_volume(self.volume)
        self.engine.set_muted(self.muted)
        self.engine.set_eq(self.eq_gains)

    def _apply_state_to_controls(self):
        self.btn_shuffle.set_active(self.shuffle, dot=True)
        self._update_repeat_btn()
        self.vol_slider.set_value(0.0 if self.muted else self.volume)
        self.vol_slider.setToolTip(f"Volume: {int(round((0 if self.muted else self.volume) * 100))}%")
        self._update_vol_icon()
        self.lyrics_panel.setVisible(self.show_lyrics)
        self.lyrics_gap.setVisible(self.show_lyrics)
        self.btn_lyrics.set_active(self.show_lyrics, dot=True)
        self.eq_popup.set_state(self.eq_preset, self.eq_gains)
        self.settings_eq.set_state(self.eq_preset, self.eq_gains)
        self._sync_settings_ui()
        self.seek.set_enabled(False)

    def _sync_settings_ui(self):
        self._syncing_settings = True
        self.set_theme_seg.set_index(0 if self.theme_name == "dark" else 1)
        self.set_close_seg.set_index(0 if self.close_to_tray else 1)
        matched = False
        cur_hex = theme.accent_hex()
        for hex_val, sw in self.accent_swatches:
            is_act = (hex_val.upper() == cur_hex.upper())
            sw.set_active(is_act)
            if is_act:
                matched = True
        self.custom_swatch.set_active(not matched)
        s_ratio = (self.list_scale - 0.85) / (1.60 - 0.85)
        self.set_scale_slider.set_value(s_ratio)
        self.set_scale_val.setText(f"{int(round(self.list_scale * 100))}%")
        w_ratio = (self.sidebar_width - 300) / (720 - 300)
        self.set_width_slider.set_value(w_ratio)
        self.set_width_val.setText(f"{int(self.sidebar_width)} px")
        self.set_bg_opacity_slider.set_value(self.bg_opacity)
        self.set_bg_opacity_val.setText(f"{int(round(self.bg_opacity * 100))}%")
        self.set_glass_opacity_slider.set_value(self.surface_opacity)
        self.set_glass_opacity_val.setText(f"{int(round(self.surface_opacity * 100))}%")
        has_bg = bool(self.bg_photo)
        self.bg_name_lbl.setText(f"Foto ativa · {self.bg_photo}" if has_bg else "Nenhuma foto escolhida")
        self.bg_remove_btn.set_enabled(has_bg)
        self._syncing_settings = False

    def _update_repeat_btn(self):
        if self.repeat == "one":
            self.btn_repeat.set_icon("repeat_one")
            self.btn_repeat.set_active(True, dot=True)
            self.btn_repeat.setToolTip("Repetir · uma música")
        elif self.repeat == "all":
            self.btn_repeat.set_icon("repeat")
            self.btn_repeat.set_active(True, dot=True)
            self.btn_repeat.setToolTip("Repetir · todas")
        else:
            self.btn_repeat.set_icon("repeat")
            self.btn_repeat.set_active(False, dot=False)
            self.btn_repeat.setToolTip("Repetir · desligado")

    def _update_vol_icon(self):
        if self.muted or self.volume <= 0.005:
            self.btn_mute.set_icon("vol_mute")
        elif self.volume < 0.45:
            self.btn_mute.set_icon("vol_low")
        else:
            self.btn_mute.set_icon("vol")

    # ---------------------------------------------------------- navigation
    def _navigate(self, view, record=True):
        if record and view != self._view:
            self._nav_hist = self._nav_hist[:self._nav_idx + 1]
            self._nav_hist.append(view)
            self._nav_idx = len(self._nav_hist) - 1
        self._view = view
        self._update_nav_buttons()
        self._refresh_sidebar_view()

    def _nav_back(self):
        if self._nav_idx > 0:
            self._nav_idx -= 1
            self._navigate(self._nav_hist[self._nav_idx], record=False)

    def _nav_forward(self):
        if self._nav_idx + 1 < len(self._nav_hist):
            self._nav_idx += 1
            self._navigate(self._nav_hist[self._nav_idx], record=False)

    def _update_nav_buttons(self):
        self.topbar.btn_back.set_enabled(self._nav_idx > 0)
        self.topbar.btn_fwd.set_enabled(self._nav_idx + 1 < len(self._nav_hist))
        kind, _ = self._view
        self.nav_library.set_active(kind == "library")
        self.nav_playlists.set_active(kind in ("playlists", "playlist"))
        self.nav_recent.set_active(kind == "recent")
        self.nav_settings.set_active(kind == "settings")
        self.nav_library.set_badge(str(len(self.tracks)) if self.tracks else "")
        self.nav_playlists.set_badge(str(len(self.playlists)) if self.playlists else "")

    def _visible_source_tracks(self):
        kind, pid = self._view
        if kind == "recent":
            out = []
            for p in self.recent:
                tr = self._track_by_key.get(norm_key(p))
                if tr is not None:
                    out.append(tr)
            return out
        if kind == "playlist":
            if pid == FAVORITES_ID:
                return [self._track_by_key[norm_key(p)] for p in self.favorites
                        if norm_key(p) in self._track_by_key]
            pl = self._find_playlist(pid)
            if pl is not None:
                return [self._track_by_key[norm_key(p)] for p in pl["tracks"]
                        if norm_key(p) in self._track_by_key]
        return list(self.tracks)

    def _sorted_tracks(self, tracks):
        items = list(tracks)
        mode = self.sort_mode
        if mode == "added":
            return items
        rev = mode.endswith("_desc")
        if mode.startswith("title_"):
            items.sort(key=lambda tr: (tr.title.casefold(), tr.display_artist.casefold()), reverse=rev)
        elif mode.startswith("artist_"):
            items.sort(key=lambda tr: (tr.display_artist.casefold(), (tr.album or "").casefold(),
                                       tr.title.casefold()), reverse=rev)
        elif mode.startswith("album_"):
            items.sort(key=lambda tr: ((tr.album or "\uffff").casefold(), tr.title.casefold()), reverse=rev)
        elif mode.startswith("duration_"):
            items.sort(key=lambda tr: (float(tr.duration or 0.0), tr.title.casefold()), reverse=rev)
        elif mode.startswith("plays_"):
            counts = self.play_counts
            items.sort(key=lambda tr: (int(counts.get(norm_key(tr.path), 0)),
                                       tr.title.casefold(), tr.display_artist.casefold()),
                       reverse=rev)
        return items

    def _refresh_sidebar_view(self):
        kind, pid = self._view
        in_playlist = (kind == "playlist")
        if kind == "playlists":
            self.center_stack.setCurrentIndex(1)
            self._rebuild_playlists_hub()
            self.list_title.setText("Músicas")
            shown = self._sorted_tracks(self.tracks)
        elif kind == "settings":
            self._sync_settings_ui()
            self.center_stack.setCurrentIndex(2)
            self.list_title.setText("Músicas")
            shown = self._sorted_tracks(self.tracks)
        elif kind == "recent":
            self.center_stack.setCurrentIndex(0)
            self.list_title.setText("Recentes")
            shown = self._visible_source_tracks()
        elif kind == "playlist":
            self.center_stack.setCurrentIndex(0)
            if pid == FAVORITES_ID:
                self.list_title.setText("Favoritas")
            else:
                pl = self._find_playlist(pid)
                self.list_title.setText(pl["name"] if pl else "Playlist")
            shown = self._sorted_tracks(self._visible_source_tracks())
        else:
            self.center_stack.setCurrentIndex(0)
            self.list_title.setText("Músicas")
            shown = self._sorted_tracks(self.tracks)

        self.track_list.set_tracks(shown, self._fav_keys, self.playlists, in_playlist=in_playlist)
        self.track_list.set_filter(self.topbar.search.text())
        playing = self.player.playbackState() == QMediaPlayer.PlaybackState.PlayingState
        self.track_list.set_active(self.current_key, playing)
        self._update_list_count(shown)
        self._update_nav_buttons()
        self._update_controls_enabled()

    def _update_list_count(self, shown=None):
        if self._worker is not None or self._pending_paths:
            self.list_count.setText("Lendo...")
            return
        total = len(self.track_list.rows) if shown is None else len(shown)
        self.list_count.setText(f"· {total}" if total else "")
        self._update_empty_state()

    def _update_empty_state(self):
        kind, pid = self._view
        if not self.track_list.rows:
            if kind == "recent":
                self.empty_label.setText("Nenhuma música tocada recentemente ainda.")
            elif kind == "playlist" and pid == FAVORITES_ID:
                self.empty_label.setText("Nenhuma música favoritada.\nClique no coração para salvar suas preferidas.")
            elif kind == "playlist":
                self.empty_label.setText("Playlist vazia.\nUse o botão direito em uma música para adicionar.")
            else:
                self.empty_label.setText("Sua biblioteca está vazia.\nAdicione músicas ou arraste arquivos e pastas para cá.")
            self.list_stack.setCurrentIndex(1)
        elif self.track_list.visible_count() == 0:
            self.empty_label.setText("Nenhuma música encontrada\npara essa busca.")
            self.list_stack.setCurrentIndex(1)
        else:
            self.list_stack.setCurrentIndex(0)

    # ------------------------------------------------------------ playlists
    def _find_playlist(self, pid):
        for pl in self.playlists:
            if pl["id"] == pid:
                return pl
        return None

    def _rebuild_playlists_hub(self):
        while self.pl_list_lay.count():
            it = self.pl_list_lay.takeAt(0)
            w = it.widget()
            if w is not None:
                w.setParent(None)
                w.deleteLater()

        fav_cover = None
        for p in self.favorites:
            fav_cover = cover_for(p)
            if fav_cover is not None:
                break
        fav_card = PlaylistCard(FAVORITES_ID, "Favoritas", len(self.favorites), builtin=True, cover=fav_cover)
        fav_card.clicked.connect(lambda pid: self._navigate(("playlist", pid)))
        self.pl_list_lay.addWidget(fav_card)

        for pl in self.playlists:
            cov = None
            for p in pl["tracks"]:
                cov = cover_for(p)
                if cov is not None:
                    break
            card = PlaylistCard(pl["id"], pl["name"], len(pl["tracks"]), builtin=False, cover=cov)
            card.clicked.connect(lambda pid: self._navigate(("playlist", pid)))
            card.renameRequested.connect(self._rename_playlist)
            card.deleteRequested.connect(self._delete_playlist)
            self.pl_list_lay.addWidget(card)
        self.pl_list_lay.addStretch(1)

    def _create_playlist(self, initial_track=None):
        name, ok = QInputDialog.getText(self, "Nova playlist", "Nome da playlist:")
        name = (name or "").strip()
        if not ok or not name:
            return
        pl = {"id": uuid.uuid4().hex[:10], "name": name, "tracks": []}
        if initial_track:
            pl["tracks"].append(initial_track)
        self.playlists.append(pl)
        self._refresh_sidebar_view()
        self._save()

    def _new_playlist_with_track(self, path):
        self._create_playlist(initial_track=path)

    def _rename_playlist(self, pid):
        pl = self._find_playlist(pid)
        if not pl:
            return
        name, ok = QInputDialog.getText(self, "Renomear playlist", "Novo nome:", text=pl["name"])
        name = (name or "").strip()
        if not ok or not name:
            return
        pl["name"] = name
        self._refresh_sidebar_view()
        self._save()

    def _delete_playlist(self, pid):
        pl = self._find_playlist(pid)
        if not pl:
            return
        self.playlists = [x for x in self.playlists if x["id"] != pid]
        if self._view == ("playlist", pid):
            self._navigate(("playlists", None))
        else:
            self._refresh_sidebar_view()
        self._save()

    def add_track_to_playlist(self, path, pid):
        pl = self._find_playlist(pid)
        if not pl:
            return
        nk = norm_key(path)
        if not any(norm_key(p) == nk for p in pl["tracks"]):
            pl["tracks"].append(path)
            self._refresh_sidebar_view()
            self._save()

    def toggle_favorite(self, path):
        nk = norm_key(path)
        if nk in self._fav_keys:
            self._fav_keys.discard(nk)
            self.favorites = [p for p in self.favorites if norm_key(p) != nk]
        else:
            self._fav_keys.add(nk)
            self.favorites.append(path)
        self._sync_fav_buttons()
        self.track_list.set_meta(self._fav_keys, self.playlists,
                                 in_playlist=(self._view[0] == "playlist"))
        if self._view == ("playlist", FAVORITES_ID) or self._view[0] == "playlists":
            self._refresh_sidebar_view()
        self._save()

    def _toggle_current_favorite(self):
        if self.current_key and self.current_key in self._track_by_key:
            self.toggle_favorite(self._track_by_key[self.current_key].path)

    def _sync_fav_buttons(self):
        is_fav = bool(self.current_key) and (self.current_key in self._fav_keys)
        icon = "heart_fill" if is_fav else "heart"
        self.hero_fav_btn.set_icon(icon)
        self.hero_fav_btn.set_active(is_fav)
        self.dock_fav_btn.set_icon(icon)
        self.dock_fav_btn.set_active(is_fav)

    # ------------------------------------------------------------- playback
    def _update_controls_enabled(self):
        has = bool(self.tracks)
        self.btn_play.set_enabled(has)
        self.btn_prev.set_enabled(has)
        self.btn_next.set_enabled(has)
        self.btn_shuffle.set_enabled(has)
        self.btn_repeat.set_enabled(has)
        self.hero_fav_btn.set_enabled(bool(self.current_key))
        self.dock_fav_btn.set_enabled(bool(self.current_key))
        self.seek.set_enabled(has and bool(self.current_key))
        for act in self._tray_track_acts:
            act.setEnabled(has)

    def _restore_last_track(self):
        last = self.state.get("last_track")
        if not last or not self.tracks:
            self._show_nothing_playing()
            return
        k = norm_key(last)
        if k in self._track_by_key:
            self._play_track(self._track_by_key[k].path, record=False, autoplay=False)
            return
        self._show_nothing_playing()

    def _show_nothing_playing(self):
        self.current_key = ""
        self.hero_title.setText("Nada tocando")
        self.hero_artist.setText("Fedra Music")
        self.hero_album.setText("Adicione músicas à sua biblioteca ou arraste arquivos para cá")
        self.hero_badge.hide()
        self.hero_cover.set_cover(None)
        self.mini_cover.set_cover(None)
        self.mini_title.setText("Nada tocando")
        self.mini_artist.setText("Fedra Music")
        self.mini_mode_lbl.setText("Offline")
        self.lyrics_panel.set_lyrics(None)
        self.pos_lbl.setText("00:00")
        self.dur_lbl.setText("00:00")
        self.seek.set_value(0)
        self.track_list.set_active("", False)
        self._sync_fav_buttons()
        self._update_controls_enabled()
        self.setWindowTitle(APP_NAME)
        self._update_tray_tooltip()

    def _on_track_row_play(self, path):
        # Update playback queue to match currently displayed order
        self.queue = [r.track for r in self.track_list.rows if r.isVisible()] or list(self.tracks)
        self._play_track(path, record=True, autoplay=True)

    def _play_track(self, path, record=True, autoplay=True):
        nk = norm_key(path)
        tr = self._track_by_key.get(nk)
        if tr is None:
            return
        if record and self.current_key and self.current_key != nk:
            if not self.history or self.history[-1] != self.current_key:
                self.history.append(self.current_key)
            if len(self.history) > 400:
                self.history = self.history[-300:]

        self.current_key = nk
        if self.shuffle and nk in self.shuffle_queue:
            self.shuffle_queue.remove(nk)

        if autoplay:
            self.play_counts[nk] = int(self.play_counts.get(nk, 0)) + 1
            self.recent = [p for p in self.recent if norm_key(p) != nk]
            self.recent.insert(0, tr.path)
            self.recent = self.recent[:100]

        pm = cover_for(tr.path)
        self.hero_cover.set_cover(pm)
        self.mini_cover.set_cover(pm)
        self.hero_title.setText(tr.title)
        self.hero_artist.setText(tr.display_artist)
        self.hero_album.setText(tr.album or "Álbum desconhecido")
        self.hero_badge.setText(f"{tr.kind} · {fmt_time(tr.duration)}" if tr.duration > 0 else tr.kind)
        self.hero_badge.show()
        self.mini_title.setText(tr.title)
        self.mini_artist.setText(tr.display_artist)
        self.mini_mode_lbl.setText(f"Offline · {tr.kind}")
        self.lyrics_panel.set_lyrics(lyrics_for(tr.path))
        self.lyrics_panel.set_position(0.0)
        self.setWindowTitle(f"{tr.title} · {tr.display_artist} — {APP_NAME}")
        self.pos_lbl.setText("00:00")
        self.dur_lbl.setText(fmt_time(tr.duration) if tr.duration > 0 else "00:00")
        self.seek.set_value(0)

        self.engine.flush()
        self.player.setSource(QUrl.fromLocalFile(tr.path))
        self.engine.set_muted(self.muted)
        self.engine.set_volume(self.volume)
        self.engine.set_eq(self.eq_gains)
        self._sync_fav_buttons()
        self._update_controls_enabled()
        self.track_list.set_active(nk, autoplay)
        self.state["last_track"] = tr.path
        self._update_tray_tooltip()
        self._ensure_visible(nk)
        if autoplay:
            self.player.play()
        self._save()

    def _ensure_visible(self, key):
        if not key:
            return
        def go():
            row = self.track_list.row_for_key(key)
            if row is not None and self.list_stack.currentIndex() == 0:
                self.track_scroll.ensureWidgetVisible(row, 0, 28)
        QTimer.singleShot(0, go)

    def _queue_keys(self):
        base = self.queue if self.queue else self.tracks
        return [norm_key(t.path) for t in base if norm_key(t.path) in self._track_by_key]

    def toggle_play(self):
        if not self.tracks:
            return
        if self.player.playbackState() == QMediaPlayer.PlaybackState.PlayingState:
            self.player.pause()
            return
        if not self.current_key:
            keys = self._queue_keys()
            if keys:
                self._play_track(self._track_by_key[keys[0]].path, record=False, autoplay=True)
            return
        if self.player.mediaStatus() == QMediaPlayer.MediaStatus.EndOfMedia:
            self.engine.flush()
            self.player.setPosition(0)
        self.player.play()

    def _refill_shuffle(self):
        keys = [k for k in self._queue_keys() if k != self.current_key]
        random.shuffle(keys)
        self.shuffle_queue = keys

    def next_track(self, auto=False):
        keys = self._queue_keys()
        if not keys:
            return
        if not self.current_key:
            self._play_track(self._track_by_key[keys[0]].path, record=False, autoplay=True)
            return
        if self.shuffle:
            if not self.shuffle_queue:
                self._refill_shuffle()
            if not self.shuffle_queue:
                if self.repeat == "all":
                    self._restart_current()
                    self.player.play()
                return
            nxt = self.shuffle_queue.pop(0)
            if nxt in self._track_by_key:
                self._play_track(self._track_by_key[nxt].path, record=True, autoplay=True)
            return
        try:
            idx = keys.index(self.current_key)
        except ValueError:
            idx = -1
        if idx + 1 < len(keys):
            self._play_track(self._track_by_key[keys[idx + 1]].path, record=True, autoplay=True)
        elif self.repeat == "all":
            self._play_track(self._track_by_key[keys[0]].path, record=True, autoplay=True)

    def _restart_current(self):
        self.engine.flush()
        self.player.setPosition(0)
        self.lyrics_panel.set_position(0.0)

    def prev_track(self):
        keys = self._queue_keys()
        if not keys:
            return
        if not self.current_key:
            self._play_track(self._track_by_key[keys[0]].path, record=False, autoplay=True)
            return
        if self.player.position() > 3500:
            self._restart_current()
            return
        if self.shuffle:
            while self.history:
                prev = self.history.pop()
                if prev in self._track_by_key and prev != self.current_key:
                    self._play_track(self._track_by_key[prev].path, record=False, autoplay=True)
                    return
            self._restart_current()
            return
        try:
            idx = keys.index(self.current_key)
        except ValueError:
            idx = 0
        if idx - 1 >= 0:
            self._play_track(self._track_by_key[keys[idx - 1]].path, record=False, autoplay=True)
        elif self.repeat == "all":
            self._play_track(self._track_by_key[keys[-1]].path, record=False, autoplay=True)
        else:
            self._restart_current()

    def toggle_shuffle(self):
        if not self.tracks:
            return
        self.shuffle = not self.shuffle
        self.btn_shuffle.set_active(self.shuffle, dot=True)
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
        self._update_repeat_btn()
        self._save()

    def toggle_mute(self):
        self.muted = not self.muted
        self.engine.set_muted(self.muted)
        self.vol_slider.set_value(0.0 if self.muted else self.volume)
        self.vol_slider.setToolTip(f"Volume: {int(round((0 if self.muted else self.volume) * 100))}%")
        self._update_vol_icon()
        self._save()

    def _on_volume_change(self, val):
        self.volume = max(0.0, min(1.0, float(val)))
        if self.volume > 0.005 and self.muted:
            self.muted = False
            self.engine.set_muted(False)
        self.engine.set_volume(self.volume)
        self.vol_slider.setToolTip(f"Volume: {int(round(self.volume * 100))}%")
        self._update_vol_icon()

    def _on_seek_start(self):
        self._seeking = True

    def _on_seek_change(self, val):
        dur = self.player.duration()
        if dur > 0:
            self.pos_lbl.setText(fmt_time((dur * val) / 1000.0))

    def _on_seek_end(self, val):
        self._seeking = False
        dur = self.player.duration()
        if dur > 0:
            ms = int(dur * val)
            self.engine.flush()
            self.player.setPosition(ms)
            self.lyrics_panel.set_position(ms / 1000.0)

    def _on_lyric_clicked(self, seconds):
        if not self.current_key:
            return
        ms = max(0, int(round(seconds * 1000.0)))
        self.engine.flush()
        self.player.setPosition(ms)
        self.lyrics_panel.set_position(seconds)

    def _on_position(self, ms):
        if self._seeking:
            return
        self.pos_lbl.setText(fmt_time(ms / 1000.0))
        dur = self.player.duration()
        if dur > 0:
            self.seek.set_value(ms / float(dur))
        self.lyrics_panel.set_position(ms / 1000.0)

    def _on_duration(self, ms):
        if ms > 0:
            self.dur_lbl.setText(fmt_time(ms / 1000.0))
            if self.current_key in self._track_by_key:
                tr = self._track_by_key[self.current_key]
                self.hero_badge.setText(f"{tr.kind} · {fmt_time(ms / 1000.0)}")

    def _on_state(self, state):
        playing = (state == QMediaPlayer.PlaybackState.PlayingState)
        self.btn_play.set_playing(playing)
        self.track_list.set_active(self.current_key, playing)
        if self._tray_toggle_act is not None:
            self._tray_toggle_act.setText("Pausar" if playing else "Tocar")
        if playing:
            self._eq_timer.start()
        else:
            self._eq_timer.stop()

    def _on_media_status(self, status):
        if status == QMediaPlayer.MediaStatus.EndOfMedia:
            if self.repeat == "one" and self.current_key:
                self._restart_current()
                self.player.play()
            else:
                self.next_track(auto=True)

    def _eq_tick(self):
        self._phase += 0.42
        self.track_list.set_phase(self._phase)

    # ------------------------------------------------------------ library IO
    def pick_files(self):
        exts = " ".join(f"*{e}" for e in sorted(AUDIO_EXTS))
        files, _ = QFileDialog.getOpenFileNames(
            self, "Adicionar músicas", "", f"Áudio ({exts});;Todos os arquivos (*.*)"
        )
        if files:
            self._enqueue_paths(files)

    def pick_folder(self):
        folder = QFileDialog.getExistingDirectory(self, "Adicionar pasta de músicas")
        if not folder:
            return
        found = []
        for root_dir, _, names in os.walk(folder):
            for n in sorted(names):
                if os.path.splitext(n)[1].lower() in AUDIO_EXTS:
                    found.append(os.path.join(root_dir, n))
        if found:
            self._enqueue_paths(found)

    def _enqueue_paths(self, paths):
        new_files = []
        for f in paths:
            if os.path.splitext(f)[1].lower() not in AUDIO_EXTS:
                continue
            k = norm_key(f)
            if k not in self._track_by_key and k not in self._pending_paths:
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
        self.list_count.setText("Lendo...")
        self._worker = ScanWorker(batch, self)
        self._worker.done.connect(self._on_scan_done)
        self._worker.finished.connect(self._worker.deleteLater)
        self._worker.start()

    def _on_scan_done(self, new_tracks):
        self._worker = None
        added = 0
        for tr in new_tracks:
            nk = norm_key(tr.path)
            if nk not in self._track_by_key:
                self._track_by_key[nk] = tr
                self._add_order[nk] = len(self._add_order)
                self.tracks.append(tr)
                added += 1
        if added:
            self.queue = self._sorted_tracks(self.tracks)
            if self.shuffle:
                self._refill_shuffle()
            self._refresh_sidebar_view()
            self._save()
        if self._pending_paths:
            self._start_scan_if_idle()
        else:
            self.add_btn.set_enabled(True)
            self.folder_btn.set_enabled(True)
            self._update_list_count()

    def _on_track_row_remove(self, path):
        nk = norm_key(path)
        kind, pid = self._view
        if kind == "playlist":
            if pid == FAVORITES_ID:
                self.toggle_favorite(path)
                return
            pl = self._find_playlist(pid)
            if pl:
                pl["tracks"] = [p for p in pl["tracks"] if norm_key(p) != nk]
                self._refresh_sidebar_view()
                self._save()
            return
        # Remove from library
        if nk == self.current_key:
            self.engine.flush()
            self.player.stop()
            self.player.setSource(QUrl())
            self._show_nothing_playing()
        self.tracks = [t for t in self.tracks if norm_key(t.path) != nk]
        self._track_by_key.pop(nk, None)
        self.queue = [t for t in self.queue if norm_key(t.path) != nk]
        self.favorites = [p for p in self.favorites if norm_key(p) != nk]
        self._fav_keys.discard(nk)
        self.recent = [p for p in self.recent if norm_key(p) != nk]
        for pl in self.playlists:
            pl["tracks"] = [p for p in pl["tracks"] if norm_key(p) != nk]
        self.history = [k for k in self.history if k != nk]
        self.shuffle_queue = [k for k in self.shuffle_queue if k != nk]
        self._refresh_sidebar_view()
        self._save()

    def _clear_library(self):
        if not self.tracks:
            return
        ans = QMessageBox.question(
            self, "Limpar biblioteca",
            "Remover todas as músicas da biblioteca do Fedra Music? (Seus arquivos no PC não serão apagados.)",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No
        )
        if ans != QMessageBox.StandardButton.Yes:
            return
        self.engine.flush()
        self.player.stop()
        self.player.setSource(QUrl())
        self.tracks.clear()
        self._track_by_key.clear()
        self.queue.clear()
        self.favorites.clear()
        self._fav_keys.clear()
        self.recent.clear()
        for pl in self.playlists:
            pl["tracks"].clear()
        self.history.clear()
        self.shuffle_queue.clear()
        self._show_nothing_playing()
        self._refresh_sidebar_view()
        self._save()

    # ---------------------------------------------- search / sort / scale
    def _on_search(self, text):
        self.track_list.set_filter(text)
        self._update_empty_state()

    def _clamped_sidebar_width(self, w):
        lp = getattr(self, "lyrics_panel", None)
        lp_w = (lp.width() if lp is not None else 312) if self.show_lyrics else 0
        reserved = 360 + (lp_w + 10 if self.show_lyrics else 0)
        max_w = max(360, min(720, self.width() - reserved))
        return max(300, min(max_w, int(w)))

    def _on_sidebar_drag(self, dx):
        new_w = self._clamped_sidebar_width(self.sidebar.width() + dx)
        if new_w != self.sidebar.width():
            self.sidebar_width = new_w
            self.sidebar.setFixedWidth(new_w)
            self._sync_settings_ui()

    def _on_settings_scale(self, ratio):
        if self._syncing_settings:
            return
        self.set_list_scale(0.85 + ratio * (1.60 - 0.85), save=False)

    def _on_settings_width(self, ratio):
        if self._syncing_settings:
            return
        self.set_sidebar_width(int(round(300 + ratio * (720 - 300))), save=False)

    # ---------------------------------------------- background & glass
    def _on_settings_bg_opacity(self, val):
        if self._syncing_settings:
            return
        self.set_bg_opacity(float(val))

    def _on_settings_glass_opacity(self, val):
        if self._syncing_settings:
            return
        self.set_surface_opacity(float(val))

    def set_bg_opacity(self, value, save=True):
        self.bg_opacity = max(0.0, min(1.0, float(value)))
        backdrop.set_photo_opacity(self.bg_opacity)
        self._sync_settings_ui()
        self.update()
        for w in self.findChildren(QWidget):
            if w.isVisible():
                w.update()
        if save:
            self._schedule_save()

    def set_surface_opacity(self, value, save=True):
        self.surface_opacity = max(0.0, min(1.0, float(value)))
        backdrop.set_surface_opacity(self.surface_opacity)
        self._sync_settings_ui()
        self._repaint_glass()
        if save:
            self._schedule_save()

    def _repaint_glass(self):
        self.update()
        for w in self.findChildren(QWidget):
            if w.isVisible():
                w.update()

    def choose_background_photo(self):
        exts = " ".join(f"*{e}" for e in sorted(IMAGE_EXTS))
        path, _ = QFileDialog.getOpenFileName(
            self, "Escolher foto de fundo", "", f"Imagens ({exts});;Todos os arquivos (*.*)"
        )
        if not path:
            return
        try:
            name = self.store.import_background(path)
        except Exception:
            name = ""
        if not name:
            return
        full = self.store.background_path(name)
        if not (full and backdrop.set_photo(full)):
            try:
                self.store.remove_background(name)
            except Exception:
                pass
            return
        old = self.bg_photo
        self.bg_photo = name
        self.bg_photo_path = backdrop.photo_path
        if old and old != name:
            self.store.remove_background(old)
        self.state["bg_photo"] = name
        self._sync_settings_ui()
        self._repaint_glass()
        self._save()

    def remove_background_photo(self):
        old = self.bg_photo
        self.bg_photo = ""
        self.bg_photo_path = ""
        backdrop.set_photo("")
        if old:
            self.store.remove_background(old)
        self.state["bg_photo"] = ""
        self._sync_settings_ui()
        self._repaint_glass()
        self._save()

    def set_sort_mode(self, mode):
        if mode not in SORT_MODES or mode == self.sort_mode:
            return
        self.sort_mode = mode
        self._refresh_sidebar_view()
        self.queue = [r.track for r in self.track_list.rows] or list(self.tracks)
        self._save()

    def _show_sort_menu(self):
        menu = styled_menu(self)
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
            None,
            ("plays_desc", "Mais tocadas"),
            ("plays_asc", "Menos tocadas"),
        ]
        actions = {}
        for item in options:
            if item is None:
                menu.addSeparator()
                continue
            key, label = item
            prefix = "✓  " if self.sort_mode == key else "    "
            actions[menu.addAction(prefix + label)] = key
        chosen = menu.exec(self.sort_btn.mapToGlobal(QPoint(0, self.sort_btn.height() + 4)))
        if chosen in actions:
            self.set_sort_mode(actions[chosen])

    def set_list_scale(self, scale, save=True):
        s = max(0.85, min(1.60, round(float(scale), 2)))
        self.list_scale = s
        self.track_list.set_scale(s)
        self._sync_settings_ui()
        if save:
            self._save()

    def set_sidebar_width(self, width, save=True):
        w = self._clamped_sidebar_width(width)
        self.sidebar_width = w
        self.sidebar.setFixedWidth(w)
        self._sync_settings_ui()
        if save:
            self._save()

    def _show_scale_menu(self):
        anchor = self.sender() or self.scale_btn
        menu = styled_menu(self)
        scale_presets = [
            (0.85, "Compacto (85%)"),
            (1.00, "Padrão (100%)"),
            (1.15, "Confortável (115%)"),
            (1.30, "Grande (130%)"),
            (1.50, "Extra grande (150%)"),
        ]
        s_acts = {}
        for val, label in scale_presets:
            prefix = "✓  " if abs(self.list_scale - val) < 0.04 else "    "
            s_acts[menu.addAction(f"Escala: {prefix}{label}")] = val
        act_p = menu.addAction("    Aumentar escala (+10%)")
        act_m = menu.addAction("    Diminuir escala (-10%)")
        menu.addSeparator()
        width_presets = [
            (360, "Coluna compacta (360 px)"),
            (410, "Coluna padrão (410 px)"),
            (480, "Coluna larga (480 px)"),
            (560, "Coluna extra larga (560 px)"),
        ]
        w_acts = {}
        for wval, label in width_presets:
            prefix = "✓  " if abs(self.sidebar_width - wval) <= 15 else "    "
            w_acts[menu.addAction(prefix + label)] = wval
        pos = anchor.mapToGlobal(QPoint(0, anchor.height() + 4))
        if anchor is self.btn_scale_dock:
            pos = anchor.mapToGlobal(QPoint(-140, -menu.sizeHint().height() - 6))
        chosen = menu.exec(pos)
        if chosen in s_acts:
            self.set_list_scale(s_acts[chosen])
        elif chosen is act_p:
            self.set_list_scale(self.list_scale + 0.10)
        elif chosen is act_m:
            self.set_list_scale(self.list_scale - 0.10)
        elif chosen in w_acts:
            self.set_sidebar_width(w_acts[chosen])

    # ---------------------------------------------- panels, theme & EQ
    def set_lyrics_visible(self, visible, save=True):
        self.show_lyrics = bool(visible)
        self.lyrics_panel.setVisible(self.show_lyrics)
        self.lyrics_gap.setVisible(self.show_lyrics)
        self.btn_lyrics.set_active(self.show_lyrics, dot=True)
        self.sidebar.setFixedWidth(self._clamped_sidebar_width(self.sidebar_width))
        if save:
            self._save()

    def toggle_zen_mode(self):
        self._zen_mode = not self._zen_mode
        self.sidebar.setVisible(not self._zen_mode)
        self.sidebar_handle.setVisible(not self._zen_mode)
        self.btn_zen.set_active(self._zen_mode, dot=True)
        if self._zen_mode and not self.show_lyrics:
            self.set_lyrics_visible(True, save=False)

    def toggle_eq_popup(self):
        if self.eq_popup.isVisible():
            self.eq_popup.hide()
            self.btn_eq.set_active(False)
        else:
            self._place_eq_popup()
            self.eq_popup.show()
            self.eq_popup.raise_()
            self.btn_eq.set_active(True, dot=True)

    def _place_eq_popup(self):
        pw = self.eq_popup.width()
        ph = self.eq_popup.sizeHint().height()
        self.eq_popup.resize(pw, ph)
        x = max(12, self.width() - pw - 16)
        y = max(56, self.height() - self.dock.height() - ph - 12)
        self.eq_popup.move(x, y)

    def _on_eq_changed(self, preset, gains):
        self.eq_preset = preset
        self.eq_gains = clamp_gains(gains)
        self.engine.set_eq(self.eq_gains)
        self.eq_popup.set_state(self.eq_preset, self.eq_gains)
        self.settings_eq.set_state(self.eq_preset, self.eq_gains)
        self._schedule_save()

    def set_theme_name(self, name):
        if name not in ("dark", "light"):
            return
        self.theme_name = name
        self._apply_theme(save=True)

    def set_accent_color(self, hex_color):
        self.accent_color = theme.normalize_accent(hex_color)
        self._apply_theme(save=True)

    def _pick_custom_accent(self):
        col = QColorDialog.getColor(QColor(self.accent_color), self, "Escolher cor de destaque")
        if col.isValid():
            self.set_accent_color(col.name())

    def _apply_theme(self, save=True):
        theme.set_theme(self.theme_name, self.accent_color)
        apply_theme(self)
        self.topbar.brand.refresh()
        self.topbar.search.refresh_theme()
        self.lyrics_panel.refresh_theme()
        self._sync_settings_ui()
        if self._tray_menu is not None:
            self._style_tray_menu()
        for w in self.findChildren(QWidget):
            w.update()
        self.update()
        if save:
            self._save()

    # ------------------------------------------------------------ tray
    def _style_tray_menu(self):
        t = theme.current()
        self._tray_menu.setStyleSheet(
            f"QMenu{{background:{t.menu_bg};color:{rgba(t.text)};border:1px solid {rgba(t.border_strong)};"
            f"border-radius:10px;padding:5px;}}"
            f"QMenu::item{{padding:7px 22px 7px 14px;border-radius:7px;}}"
            f"QMenu::item:selected{{background:{rgba(t.accent)};color:{rgba(t.on_accent)};}}"
            f"QMenu::item:disabled{{color:{rgba(t.text3)};}}"
            f"QMenu::separator{{height:1px;background:{rgba(t.border)};margin:5px 8px;}}"
        )

    def _init_tray(self):
        if not QSystemTrayIcon.isSystemTrayAvailable():
            self.close_to_tray = False
            self.state["close_to_tray"] = False
            return
        icon_file = resource_path(os.path.join("assets", "icon.ico"))
        ic = QIcon(icon_file) if os.path.exists(icon_file) else self.windowIcon()
        tray = QSystemTrayIcon(ic, self)
        menu = QMenu(self)
        menu.setFont(theme.font(12.5, theme.MEDIUM))
        self._tray_menu = menu
        self._style_tray_menu()

        menu.addAction("Mostrar Fedra Music").triggered.connect(self._tray_restore)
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
        self._tray_check_act = act_tray
        menu.addAction("Sair").triggered.connect(self._tray_quit)

        tray.setContextMenu(menu)
        tray.activated.connect(self._on_tray_activated)
        self._tray = tray
        self._update_tray_tooltip()
        tray.show()

    def _update_tray_tooltip(self):
        if self._tray is None:
            return
        if self.current_key in self._track_by_key:
            tr = self._track_by_key[self.current_key]
            self._tray.setToolTip(f"{tr.title} — {tr.display_artist} ({APP_NAME})")
        else:
            self._tray.setToolTip(APP_NAME)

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
        if self._use_native_hide():
            try:
                hwnd = int(self.winId())
                ctypes.windll.user32.ShowWindow(hwnd, 0)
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

    def _refresh_after_restore(self):
        if not self.isVisible() or self.isMinimized():
            return
        if not self.testAttribute(Qt.WA_Mapped):
            self.setAttribute(Qt.WA_Mapped, True)
        self.update()
        self.repaint()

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
        self._sync_settings_ui()
        act = getattr(self, "_tray_check_act", None)
        if act is not None:
            act.blockSignals(True)
            act.setChecked(flag)
            act.blockSignals(False)
        self._save()

    # --------------------------------------------------------- window events
    def toggle_maximize(self):
        if self.isMaximized():
            self.showNormal()
        else:
            self.showMaximized()

    def _edge_at(self, pos):
        if self.isMaximized():
            return None
        m = 6
        x, y, w, h = pos.x(), pos.y(), self.width(), self.height()
        left = x <= m
        right = x >= w - m
        top = y <= m
        bot = y >= h - m
        if not (left or right or top or bot):
            return None
        return (left, right, top, bot)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            edge = self._edge_at(event.position().toPoint())
            if edge is not None:
                self._resize_edge = edge
                self._resize_origin = event.globalPosition().toPoint()
                self._resize_geom = self.geometry()
                return
            if self.eq_popup.isVisible() and not self.eq_popup.geometry().contains(event.position().toPoint()):
                self.eq_popup.hide()
                self.btn_eq.set_active(False)

    def mouseMoveEvent(self, event):
        if self._resize_edge is not None and self._resize_origin is not None:
            delta = event.globalPosition().toPoint() - self._resize_origin
            g = self._resize_geom
            left, right, top, bot = self._resize_edge
            x, y, w, h = g.x(), g.y(), g.width(), g.height()
            min_w, min_h = self.minimumWidth(), self.minimumHeight()
            if right:
                w = max(min_w, g.width() + delta.x())
            if bot:
                h = max(min_h, g.height() + delta.y())
            if left:
                nw = max(min_w, g.width() - delta.x())
                x = g.right() - nw + 1
                w = nw
            if top:
                nh = max(min_h, g.height() - delta.y())
                y = g.bottom() - nh + 1
                h = nh
            self.setGeometry(x, y, w, h)
            return
        edge = self._edge_at(event.position().toPoint())
        if edge is None:
            self.unsetCursor()
        else:
            left, right, top, bot = edge
            if (left and top) or (right and bot):
                self.setCursor(Qt.SizeFDiagCursor)
            elif (right and top) or (left and bot):
                self.setCursor(Qt.SizeBDiagCursor)
            elif left or right:
                self.setCursor(Qt.SizeHorCursor)
            else:
                self.setCursor(Qt.SizeVerCursor)

    def mouseReleaseEvent(self, event):
        if self._resize_edge is not None:
            self._resize_edge = None
            self._save()

    def resizeEvent(self, event):
        super().resizeEvent(event)
        if hasattr(self, "sidebar"):
            self.sidebar.setFixedWidth(self._clamped_sidebar_width(self.sidebar_width))
        if hasattr(self, "eq_popup") and self.eq_popup.isVisible():
            self._place_eq_popup()

    def dragEnterEvent(self, event):
        if event.mimeData().hasUrls():
            event.acceptProposedAction()

    def dropEvent(self, event):
        paths = []
        for url in event.mimeData().urls():
            p = url.toLocalFile()
            if not p:
                continue
            if os.path.isdir(p):
                for rdir, _, names in os.walk(p):
                    for n in sorted(names):
                        if os.path.splitext(n)[1].lower() in AUDIO_EXTS:
                            paths.append(os.path.join(rdir, n))
            elif os.path.splitext(p)[1].lower() in AUDIO_EXTS:
                paths.append(p)
        if paths:
            self._enqueue_paths(paths)
            event.acceptProposedAction()

    def eventFilter(self, obj, event):
        if event.type() == QEvent.KeyPress:
            if QApplication.activeModalWidget() is not None:
                return super().eventFilter(obj, event)
            fw = QApplication.focusWidget()
            in_edit = isinstance(fw, QLineEdit)
            key = event.key()
            mods = event.modifiers()
            if key == Qt.Key_F and (mods & Qt.ControlModifier):
                self.topbar.search.setFocus()
                return True
            if key == Qt.Key_O and (mods & Qt.ControlModifier):
                if mods & Qt.ShiftModifier:
                    self.pick_folder()
                else:
                    self.pick_files()
                return True
            if key == Qt.Key_Escape:
                if self.eq_popup.isVisible():
                    self.eq_popup.hide()
                    self.btn_eq.set_active(False)
                    return True
                if in_edit:
                    fw.clearFocus()
                    return True
            if not in_edit:
                if key == Qt.Key_Space:
                    self.toggle_play()
                    return True
                if key == Qt.Key_Left:
                    dur = self.player.duration()
                    if dur > 0:
                        self.player.setPosition(max(0, self.player.position() - 5000))
                    return True
                if key == Qt.Key_Right:
                    dur = self.player.duration()
                    if dur > 0:
                        self.player.setPosition(min(dur, self.player.position() + 5000))
                    return True
                if key == Qt.Key_Up:
                    self._on_volume_change(self.volume + 0.05)
                    self.vol_slider.set_value(self.volume)
                    self._schedule_save()
                    return True
                if key == Qt.Key_Down:
                    self._on_volume_change(self.volume - 0.05)
                    self.vol_slider.set_value(self.volume)
                    self._schedule_save()
                    return True
                if key == Qt.Key_S:
                    self.toggle_shuffle()
                    return True
                if key == Qt.Key_M:
                    self.toggle_mute()
                    return True
                if key == Qt.Key_E:
                    self.toggle_eq_popup()
                    return True
                if key == Qt.Key_L:
                    self.set_lyrics_visible(not self.show_lyrics)
                    return True
        return super().eventFilter(obj, event)

    # --------------------------------------------------------------- state
    def _schedule_save(self):
        self._save_timer.start()

    def _save(self):
        if self._save_timer.isActive():
            self._save_timer.stop()
        self.state["tracks"] = [t.path for t in self.tracks]
        self.state["favorites"] = list(self.favorites)
        self.state["playlists"] = self.playlists
        self.state["recent"] = list(self.recent[:100])
        self.state["volume"] = self.volume
        self.state["muted"] = self.muted
        self.state["shuffle"] = self.shuffle
        self.state["repeat"] = self.repeat
        self.state["theme"] = self.theme_name
        self.state["accent_color"] = self.accent_color
        self.state["eq_preset"] = self.eq_preset
        self.state["eq_gains"] = [float(g) for g in self.eq_gains]
        self.state["close_to_tray"] = bool(self.close_to_tray)
        self.state["tray_hint_shown"] = bool(self.tray_hint_shown)
        self.state["sort_mode"] = self.sort_mode
        self.state["list_scale"] = float(self.list_scale)
        self.state["sidebar_width"] = int(self.sidebar_width)
        self.state["show_lyrics"] = bool(self.show_lyrics)
        self.state["play_counts"] = {str(k): int(v) for k, v in self.play_counts.items() if int(v) > 0}
        self.state["bg_photo"] = self.bg_photo
        self.state["bg_opacity"] = float(self.bg_opacity)
        self.state["surface_opacity"] = float(self.surface_opacity)
        self.state["volume_v2"] = True
        if self.current_key in self._track_by_key:
            self.state["last_track"] = self._track_by_key[self.current_key].path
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
                        "O Fedra Music continua tocando na bandeja. Clique no ícone para reabrir.",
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
    import shutil
    import struct
    import tempfile
    import wave

    os.environ["QT_QPA_PLATFORM"] = "offscreen"
    QGuiApplication.setHighDpiScaleFactorRoundingPolicy(
        Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    app = QApplication([])
    wav = os.path.join(tempfile.gettempdir(), "fedra_selftest.wav")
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

    # GUI startup smoke test: builds the full window with the tray path enabled
    # (offscreen, isolated APPDATA) so import/init errors fail the selftest.
    gui_ok = False
    gui_dir = tempfile.mkdtemp(prefix="fedra_selftest_gui_")
    old_appdata = os.environ.get("APPDATA")
    orig_tray_avail = QSystemTrayIcon.isSystemTrayAvailable
    try:
        os.environ["APPDATA"] = gui_dir
        QSystemTrayIcon.isSystemTrayAvailable = staticmethod(lambda: True)
        gui_store = Store()
        gui_state = gui_store.defaults()
        gui_store.save(gui_state)
        gui_loaded = gui_store.load()
        gui_win = MainWindow(gui_store, gui_loaded)
        gui_win.show()
        app.processEvents()
        gui_win.set_theme_name("light")
        gui_win.set_theme_name("dark")
        gui_win._navigate(("playlists", None))
        gui_win._navigate(("settings", None))
        gui_win._navigate(("library", None))
        app.processEvents()

        # background photo (JPEG plugin), opacity controls and play-count sorting
        bg_file = os.path.join(gui_dir, "selftest_bg.jpg")
        test_img = QImage(96, 64, QImage.Format.Format_RGB32)
        test_img.fill(QColor(40, 90, 140))
        img_written = bool(test_img.save(bg_file, "JPG"))
        bg_name = gui_store.import_background(bg_file) if img_written else ""
        bg_ok = bool(bg_name and backdrop.set_photo(gui_store.background_path(bg_name))
                     and backdrop.has_photo())
        if bg_ok:
            gui_win.bg_photo = bg_name
            gui_win.set_bg_opacity(0.6)
            gui_win.set_surface_opacity(0.75)
            gui_win.set_theme_name("light")
            gui_win.set_theme_name("dark")
        gui_win.set_sort_mode("plays_desc")
        gui_win.set_sort_mode("plays_asc")
        sort_ok = gui_win.sort_mode == "plays_asc"
        app.processEvents()
        res["bg_photo_ok"] = bg_ok
        res["plays_sort_ok"] = sort_ok
        gui_ok = (gui_win._tray is not None and gui_win._tray_menu is not None
                  and gui_win.isVisible() and bg_ok and sort_ok)
        gui_win._quitting = True
        gui_win.close()
        app.processEvents()
        gui_win._shutdown()
    except Exception as exc:
        res["gui_error"] = repr(exc)
    finally:
        QSystemTrayIcon.isSystemTrayAvailable = orig_tray_avail
        if old_appdata is not None:
            os.environ["APPDATA"] = old_appdata
        try:
            shutil.rmtree(gui_dir, ignore_errors=True)
        except Exception:
            pass
    res["gui_ok"] = bool(gui_ok)

    ok = ("PlayingState" in res["state"] and max_pos > 300 and dur > 2500
          and res["buffers"] > 0 and gui_ok)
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
