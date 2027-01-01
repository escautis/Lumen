"""Crisp vector icons for Fedra Music painted directly with QPainter."""

import math
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QPainterPath, QPen


def paint_icon(p, name, rect, color, weight=1.8):
    p.save()
    p.setRenderHint(p.RenderHint.Antialiasing, True)
    r = QRectF(rect)
    s = min(r.width(), r.height()) / 24.0
    p.translate(r.center().x() - 12.0 * s, r.center().y() - 12.0 * s)
    p.scale(s, s)

    pen = QPen(color, weight)
    pen.setCapStyle(Qt.RoundCap)
    pen.setJoinStyle(Qt.RoundJoin)
    fat = QPen(color, 1.8)
    fat.setCapStyle(Qt.RoundCap)
    fat.setJoinStyle(Qt.RoundJoin)

    def lines(*pts):
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        for a, b in pts:
            p.drawLine(QPointF(*a), QPointF(*b))

    def path(d, stroke=True, fill=False):
        pp = QPainterPath()
        for cmd in d:
            if cmd[0] == "M":
                pp.moveTo(cmd[1], cmd[2])
            elif cmd[0] == "L":
                pp.lineTo(cmd[1], cmd[2])
            elif cmd[0] == "C":
                pp.cubicTo(cmd[1], cmd[2], cmd[3], cmd[4], cmd[5], cmd[6])
            elif cmd[0] == "Q":
                pp.quadTo(cmd[1], cmd[2], cmd[3], cmd[4])
            elif cmd[0] == "Z":
                pp.closeSubpath()
        p.setPen(pen if stroke else Qt.NoPen)
        p.setBrush(color if fill else Qt.NoBrush)
        p.drawPath(pp)
        return pp

    if name == "hat":
        # Stylized Fedra witch hat brand mark
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        brim = QPainterPath()
        brim.moveTo(1.8, 17.6)
        brim.cubicTo(4.5, 14.8, 8.8, 13.8, 12.0, 13.8)
        brim.cubicTo(15.6, 13.8, 19.6, 14.9, 22.2, 17.6)
        brim.cubicTo(19.2, 19.5, 15.6, 20.1, 12.0, 20.1)
        brim.cubicTo(8.4, 20.1, 4.8, 19.5, 1.8, 17.6)
        brim.closeSubpath()
        p.drawPath(brim)
        cone = QPainterPath()
        cone.moveTo(7.4, 15.0)
        cone.cubicTo(8.3, 10.6, 10.0, 6.2, 12.4, 3.6)
        cone.cubicTo(13.6, 2.3, 15.4, 3.1, 16.4, 4.5)
        cone.cubicTo(17.1, 5.4, 18.0, 5.9, 19.2, 5.9)
        cone.cubicTo(17.8, 7.2, 16.2, 7.6, 14.7, 7.1)
        cone.cubicTo(14.8, 9.6, 15.8, 12.4, 16.8, 15.0)
        cone.closeSubpath()
        p.drawPath(cone)
    elif name == "play":
        p.setPen(fat)
        p.setBrush(color)
        path([("M", 7.4, 5.2), ("L", 19.0, 12.0), ("L", 7.4, 18.8), ("Z",)], stroke=True, fill=True)
    elif name == "pause":
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(6.6, 5.0, 3.8, 14.0), 1.5, 1.5)
        p.drawRoundedRect(QRectF(13.6, 5.0, 3.8, 14.0), 1.5, 1.5)
    elif name == "prev":
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(5.0, 5.8, 2.2, 12.4), 1.1, 1.1)
        path([("M", 18.6, 5.4), ("L", 9.0, 12.0), ("L", 18.6, 18.6), ("Z",)], stroke=False, fill=True)
    elif name == "next":
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(16.8, 5.8, 2.2, 12.4), 1.1, 1.1)
        path([("M", 5.4, 5.4), ("L", 15.0, 12.0), ("L", 5.4, 18.6), ("Z",)], stroke=False, fill=True)
    elif name == "shuffle":
        path([("M", 3.4, 7.4), ("L", 6.5, 7.4),
              ("C", 9.1, 7.4, 10.4, 9.4, 11.8, 11.8),
              ("C", 13.2, 14.2, 14.5, 16.6, 17.5, 16.6), ("L", 20.4, 16.6)])
        path([("M", 3.4, 16.6), ("L", 6.5, 16.6),
              ("C", 8.2, 16.6, 9.4, 15.4, 10.5, 13.6)])
        path([("M", 13.2, 9.6),
              ("C", 14.2, 8.2, 15.4, 7.4, 17.5, 7.4), ("L", 20.4, 7.4)])
        path([("M", 18.1, 14.0), ("L", 20.7, 16.6), ("L", 18.1, 19.2)])
        path([("M", 18.1, 4.8), ("L", 20.7, 7.4), ("L", 18.1, 10.0)])
    elif name in ("repeat", "repeat_one"):
        path([("M", 17.0, 3.0), ("L", 20.6, 6.6), ("L", 17.0, 10.2)])
        path([("M", 3.6, 12.8), ("L", 3.6, 10.6),
              ("C", 3.6, 8.4, 5.2, 6.6, 7.4, 6.6), ("L", 20.6, 6.6)])
        path([("M", 20.4, 11.2), ("L", 20.4, 13.4),
              ("C", 20.4, 15.6, 18.8, 17.4, 16.6, 17.4), ("L", 3.8, 17.4)])
        path([("M", 7.0, 13.8), ("L", 3.4, 17.4), ("L", 7.0, 21.0)])
        if name == "repeat_one":
            path([("M", 11.2, 10.9), ("L", 12.8, 9.7), ("L", 12.8, 15.1)])
    elif name in ("vol", "vol_low", "vol_mute"):
        path([("M", 4.0, 9.6), ("L", 4.0, 14.4), ("L", 7.4, 14.4), ("L", 12.0, 18.2),
              ("L", 12.0, 5.8), ("L", 7.4, 9.6), ("Z",)])
        if name in ("vol", "vol_low"):
            path([("M", 15.0, 8.8), ("C", 16.5, 10.6, 16.5, 13.4, 15.0, 15.2)])
        if name == "vol":
            path([("M", 17.8, 6.4), ("C", 20.4, 9.5, 20.4, 14.5, 17.8, 17.6)])
        if name == "vol_mute":
            lines(((15.4, 9.4), (20.2, 14.6)), ((20.2, 9.4), (15.4, 14.6)))
    elif name == "home":
        path([("M", 3.8, 10.6), ("L", 12.0, 3.8), ("L", 20.2, 10.6)])
        path([("M", 5.8, 9.4), ("L", 5.8, 19.6),
              ("C", 5.8, 20.1, 6.2, 20.4, 6.7, 20.4), ("L", 17.3, 20.4),
              ("C", 17.8, 20.4, 18.2, 20.1, 18.2, 19.6), ("L", 18.2, 9.4)])
        path([("M", 9.8, 20.4), ("L", 9.8, 14.2), ("L", 14.2, 14.2), ("L", 14.2, 20.4)])
    elif name == "playlist":
        lines(((4.0, 6.6), (14.4, 6.6)),
              ((4.0, 11.4), (14.4, 11.4)),
              ((4.0, 16.2), (10.6, 16.2)))
        path([("M", 16.2, 16.2), ("L", 16.2, 7.6), ("L", 20.6, 6.4)])
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawEllipse(QPointF(14.6, 16.5), 2.3, 1.9)
    elif name == "clock":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(12.0, 12.0), 8.2, 8.2)
        lines(((12.0, 7.6), (12.0, 12.2)), ((12.0, 12.2), (15.4, 14.4)))
    elif name == "settings":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(12.0, 12.0), 3.1, 3.1)
        pts = []
        for i in range(16):
            a = math.radians(i * 22.5)
            rad = 8.4 if i % 2 == 0 else 6.4
            pts.append((12.0 + math.cos(a) * rad, 12.0 + math.sin(a) * rad))
        gp = QPainterPath()
        gp.moveTo(*pts[0])
        for x, y in pts[1:]:
            gp.lineTo(x, y)
        gp.closeSubpath()
        p.drawPath(gp)
    elif name in ("heart", "heart_fill"):
        hp = QPainterPath()
        hp.moveTo(12.0, 19.8)
        hp.cubicTo(5.6, 15.6, 3.2, 11.8, 3.2, 8.6)
        hp.cubicTo(3.2, 5.8, 5.4, 3.8, 8.0, 3.8)
        hp.cubicTo(9.8, 3.8, 11.2, 4.7, 12.0, 6.2)
        hp.cubicTo(12.8, 4.7, 14.2, 3.8, 16.0, 3.8)
        hp.cubicTo(18.6, 3.8, 20.8, 5.8, 20.8, 8.6)
        hp.cubicTo(20.8, 11.8, 18.4, 15.6, 12.0, 19.8)
        hp.closeSubpath()
        p.setPen(pen if name == "heart" else Qt.NoPen)
        p.setBrush(color if name == "heart_fill" else Qt.NoBrush)
        p.drawPath(hp)
    elif name == "search":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(10.8, 10.8), 6.2, 6.2)
        lines(((15.5, 15.5), (20.2, 20.2)))
    elif name == "chevron_left":
        path([("M", 14.8, 5.6), ("L", 8.6, 12.0), ("L", 14.8, 18.4)])
    elif name == "chevron_right":
        path([("M", 9.2, 5.6), ("L", 15.4, 12.0), ("L", 9.2, 18.4)])
    elif name == "plus":
        lines(((12.0, 5.2), (12.0, 18.8)), ((5.2, 12.0), (18.8, 12.0)))
    elif name == "image":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawRoundedRect(QRectF(3.6, 4.8, 16.8, 14.4), 3.2, 3.2)
        p.drawEllipse(QPointF(8.6, 9.6), 1.7, 1.7)
        path([("M", 4.8, 17.2), ("L", 9.6, 12.8), ("L", 13.2, 15.6),
              ("L", 15.8, 13.2), ("L", 19.6, 16.8)])
    elif name == "folder":
        path([("M", 3.2, 7.6), ("C", 3.2, 6.5, 4.1, 5.6, 5.2, 5.6), ("L", 8.6, 5.6),
              ("L", 10.8, 7.8), ("L", 18.8, 7.8),
              ("C", 19.9, 7.8, 20.8, 8.7, 20.8, 9.8), ("L", 20.8, 16.4),
              ("C", 20.8, 17.5, 19.9, 18.4, 18.8, 18.4), ("L", 5.2, 18.4),
              ("C", 4.1, 18.4, 3.2, 17.5, 3.2, 16.4), ("Z",)])
    elif name == "trash":
        path([("M", 4.0, 6.8), ("L", 20.0, 6.8)])
        path([("M", 9.2, 6.8), ("L", 9.2, 4.8), ("L", 14.8, 4.8), ("L", 14.8, 6.8)])
        path([("M", 6.4, 6.8), ("L", 7.2, 18.8), ("C", 7.3, 19.8, 8.1, 20.4, 9.0, 20.4),
              ("L", 15.0, 20.4), ("C", 15.9, 20.4, 16.7, 19.8, 16.8, 18.8), ("L", 17.6, 6.8)])
        lines(((10.2, 10.6), (10.5, 16.8)), ((13.8, 10.6), (13.5, 16.8)))
    elif name == "edit":
        path([("M", 4.6, 19.4), ("L", 5.8, 14.8), ("L", 16.2, 4.4),
              ("L", 19.6, 7.8), ("L", 9.2, 18.2), ("Z",)])
    elif name == "note":
        path([("M", 9.4, 17.4), ("L", 9.4, 6.8), ("L", 18.4, 4.8), ("L", 18.4, 15.2)])
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawEllipse(QPointF(6.8, 17.6), 2.8, 2.2)
        p.drawEllipse(QPointF(15.8, 15.4), 2.8, 2.2)
    elif name == "lyrics":
        lines(((4.0, 6.8), (14.0, 6.8)),
              ((4.0, 12.0), (11.2, 12.0)),
              ((4.0, 17.2), (9.8, 17.2)))
        path([("M", 16.2, 17.0), ("L", 16.2, 8.6), ("L", 20.6, 7.4)])
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawEllipse(QPointF(14.6, 17.3), 2.2, 1.8)
    elif name == "eq":
        for x, ky in ((6.2, 15.0), (12.0, 8.2), (17.8, 12.6)):
            lines(((x, 4.0), (x, ky - 2.6)), ((x, ky + 2.6), (x, 20.0)))
            p.setPen(pen)
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(QPointF(x, ky), 2.1, 2.1)
    elif name == "sort":
        lines(((4.2, 6.8), (19.8, 6.8)),
              ((4.2, 12.0), (15.0, 12.0)),
              ((4.2, 17.2), (10.4, 17.2)))
    elif name == "scale":
        # Distinct horizontal resize / column scale glyph (<|>)
        lines(((12.0, 4.5), (12.0, 19.5)),
              ((4.2, 12.0), (9.0, 12.0)),
              ((15.0, 12.0), (19.8, 12.0)))
        path([("M", 6.8, 9.2), ("L", 4.0, 12.0), ("L", 6.8, 14.8)])
        path([("M", 17.2, 9.2), ("L", 20.0, 12.0), ("L", 17.2, 14.8)])
    elif name == "expand":
        path([("M", 14.0, 4.6), ("L", 19.4, 4.6), ("L", 19.4, 10.0)])
        path([("M", 10.0, 19.4), ("L", 4.6, 19.4), ("L", 4.6, 14.0)])
        lines(((13.8, 10.2), (19.4, 4.6)), ((4.6, 19.4), (10.2, 13.8)))
    elif name == "offline":
        path([("M", 4.4, 4.4), ("L", 19.6, 19.6)])
        path([("M", 6.2, 13.6), ("C", 9.0, 11.2, 12.8, 10.8, 15.6, 12.0)])
        path([("M", 9.2, 16.6), ("C", 10.6, 15.4, 12.8, 15.4, 14.2, 16.6)])
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawEllipse(QPointF(12.0, 19.2), 1.3, 1.3)
    elif name == "minimize":
        lines(((5.6, 12.0), (18.4, 12.0)))
    elif name == "maximize":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawRoundedRect(QRectF(5.6, 5.6, 12.8, 12.8), 1.6, 1.6)
    elif name in ("close", "x"):
        lines(((6.4, 6.4), (17.6, 17.6)), ((17.6, 6.4), (6.4, 17.6)))
    elif name == "check":
        path([("M", 5.0, 12.6), ("L", 9.8, 17.4), ("L", 19.0, 7.2)])
    elif name == "sun":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(12.0, 12.0), 3.8, 3.8)
        for i in range(8):
            a = math.radians(i * 45.0)
            p.drawLine(QPointF(12.0 + math.cos(a) * 6.8, 12.0 + math.sin(a) * 6.8),
                       QPointF(12.0 + math.cos(a) * 9.0, 12.0 + math.sin(a) * 9.0))
    elif name == "moon":
        path([("M", 20.4, 13.2), ("C", 19.2, 18.0, 14.8, 21.0, 10.2, 20.0),
              ("C", 5.4, 19.0, 2.8, 14.4, 3.8, 9.8),
              ("C", 4.6, 6.0, 7.4, 3.4, 10.8, 2.8),
              ("C", 8.8, 6.8, 9.8, 11.4, 13.4, 13.4),
              ("C", 15.6, 14.6, 18.2, 14.6, 20.4, 13.2), ("Z",)])
    p.restore()
