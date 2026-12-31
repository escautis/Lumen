"""Vector icons painted straight onto QPainter, no image assets needed."""

import math
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QPainter, QPainterPath, QPen


def paint_icon(p, name, rect, color, weight=1.8):
    p.save()
    p.setRenderHint(QPainter.Antialiasing, True)
    r = QRectF(rect)
    s = min(r.width(), r.height()) / 24.0
    p.translate(r.center().x() - 12.0 * s, r.center().y() - 12.0 * s)
    p.scale(s, s)

    pen = QPen(color, weight)
    pen.setCapStyle(Qt.RoundCap)
    pen.setJoinStyle(Qt.RoundJoin)
    fat = QPen(color, 2.0)
    fat.setCapStyle(Qt.RoundCap)
    fat.setJoinStyle(Qt.RoundJoin)

    def lines(*pts):
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        for a, b in pts:
            p.drawLine(QPointF(*a), QPointF(*b))

    def path(d, stroke=True, fill=False):
        pp = QPainterPath()
        # tiny path DSL: list of ("M", x, y) / ("L", x, y) / ("C", ...) / ("Z",)
        cur = None
        for cmd in d:
            if cmd[0] == "M":
                pp.moveTo(cmd[1], cmd[2])
                cur = (cmd[1], cmd[2])
            elif cmd[0] == "L":
                pp.lineTo(cmd[1], cmd[2])
                cur = (cmd[1], cmd[2])
            elif cmd[0] == "C":
                pp.cubicTo(cmd[1], cmd[2], cmd[3], cmd[4], cmd[5], cmd[6])
                cur = (cmd[5], cmd[6])
            elif cmd[0] == "Z":
                pp.closeSubpath()
        p.setPen(pen if stroke else Qt.NoPen)
        p.setBrush(color if fill else Qt.NoBrush)
        p.drawPath(pp)
        return pp

    if name == "play":
        p.setPen(fat)
        p.setBrush(color)
        path([("M", 7.6, 5.0), ("L", 19.2, 12.0), ("L", 7.6, 19.0), ("Z",)])
    elif name == "pause":
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(6.4, 5.0, 4.0, 14.0), 1.6, 1.6)
        p.drawRoundedRect(QRectF(13.6, 5.0, 4.0, 14.0), 1.6, 1.6)
    elif name == "prev":
        p.setPen(fat)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(4.8, 5.6, 2.4, 12.8), 1.2, 1.2)
        path([("M", 18.6, 5.2), ("L", 8.9, 12.0), ("L", 18.6, 18.8), ("Z",)])
    elif name == "next":
        p.setPen(fat)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(16.8, 5.6, 2.4, 12.8), 1.2, 1.2)
        path([("M", 5.4, 5.2), ("L", 15.1, 12.0), ("L", 5.4, 18.8), ("Z",)])
    elif name == "shuffle":
        path([("M", 3.2, 7.4), ("L", 6.4, 7.4),
              ("C", 9.0, 7.4, 10.4, 9.4, 11.8, 11.8),
              ("C", 13.2, 14.2, 14.6, 16.6, 17.6, 16.6), ("L", 20.4, 16.6)])
        path([("M", 3.2, 16.6), ("L", 6.4, 16.6),
              ("C", 8.2, 16.6, 9.4, 15.4, 10.5, 13.6)])
        path([("M", 13.2, 9.6),
              ("C", 14.2, 8.2, 15.4, 7.4, 17.6, 7.4), ("L", 20.4, 7.4)])
        path([("M", 18.1, 13.9), ("L", 20.8, 16.6), ("L", 18.1, 19.3)])
        path([("M", 18.1, 4.7), ("L", 20.8, 7.4), ("L", 18.1, 10.1)])
    elif name in ("repeat", "repeat_one"):
        path([("M", 17.0, 2.8), ("L", 20.8, 6.6), ("L", 17.0, 10.4)])
        path([("M", 3.4, 13.0), ("L", 3.4, 10.6),
              ("C", 3.4, 8.4, 5.0, 6.6, 7.2, 6.6), ("L", 20.8, 6.6)])
        path([("M", 20.6, 11.0), ("L", 20.6, 13.4),
              ("C", 20.6, 15.6, 19.0, 17.4, 16.8, 17.4), ("L", 3.6, 17.4)])
        path([("M", 7.0, 13.6), ("L", 3.2, 17.4), ("L", 7.0, 21.2)])
        if name == "repeat_one":
            p.setPen(QPen(color, 1.9, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            p.setBrush(Qt.NoBrush)
            path([("M", 11.2, 10.9), ("L", 12.9, 9.6), ("L", 12.9, 15.2)])
    elif name in ("vol", "vol_low", "vol_mute"):
        path([("M", 4.0, 9.6), ("L", 4.0, 14.4), ("L", 7.4, 14.4), ("L", 12.0, 18.4),
              ("L", 12.0, 5.6), ("L", 7.4, 9.6), ("Z",)])
        if name in ("vol", "vol_low"):
            path([("M", 15.0, 8.8), ("C", 16.4, 10.6, 16.4, 13.4, 15.0, 15.2)])
        if name == "vol":
            path([("M", 17.7, 6.3), ("C", 20.4, 9.5, 20.4, 14.5, 17.7, 17.7)])
        if name == "vol_mute":
            path([("M", 15.6, 9.6), ("L", 20.2, 14.4)])
            path([("M", 20.2, 9.6), ("L", 15.6, 14.4)])
    elif name == "search":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(10.8, 10.8), 6.4, 6.4)
        p.drawLine(QPointF(15.6, 15.6), QPointF(20.4, 20.4))
    elif name == "plus":
        lines(((12.0, 5.2), (12.0, 18.8)), ((5.2, 12.0), (18.8, 12.0)))
    elif name == "folder":
        path([("M", 3.0, 7.6), ("C", 3.0, 6.5, 3.9, 5.6, 5.0, 5.6), ("L", 8.4, 5.6),
              ("L", 10.6, 7.8), ("L", 19.0, 7.8),
              ("C", 20.1, 7.8, 21.0, 8.7, 21.0, 9.8), ("L", 21.0, 16.4),
              ("C", 21.0, 17.5, 20.1, 18.4, 19.0, 18.4), ("L", 5.0, 18.4),
              ("C", 3.9, 18.4, 3.0, 17.5, 3.0, 16.4), ("Z",)])
    elif name == "photo":
        rr = QPainterPath()
        rr.addRoundedRect(QRectF(3.2, 4.2, 17.6, 15.6), 3.2, 3.2)
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawPath(rr)
        p.save()
        p.setClipPath(rr)
        p.setBrush(color)
        p.setPen(Qt.NoPen)
        p.drawEllipse(QPointF(8.2, 9.2), 1.5, 1.5)
        path([("M", 4.0, 19.0), ("L", 9.8, 13.0), ("L", 13.2, 16.6),
              ("L", 15.8, 14.2), ("L", 20.8, 18.8)])
        p.restore()
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawPath(rr)
    elif name == "trash":
        path([("M", 3.8, 6.8), ("L", 20.2, 6.8)])
        path([("M", 9.2, 6.8), ("L", 9.2, 4.8),
              ("C", 9.2, 4.3, 9.6, 3.9, 10.1, 3.9), ("L", 13.9, 3.9),
              ("C", 14.4, 3.9, 14.8, 4.3, 14.8, 4.8), ("L", 14.8, 6.8)])
        path([("M", 6.2, 6.8), ("L", 7.1, 18.6),
              ("C", 7.2, 19.7, 8.0, 20.5, 9.1, 20.5), ("L", 14.9, 20.5),
              ("C", 16.0, 20.5, 16.8, 19.7, 16.9, 18.6), ("L", 17.8, 6.8)])
        lines(((10.0, 10.6), (10.4, 16.8)), ((14.0, 10.6), (13.6, 16.8)))
    elif name == "sun":
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawEllipse(QPointF(12.0, 12.0), 3.9, 3.9)
        for i in range(8):
            a = math.radians(i * 45.0)
            ca, sa = math.cos(a), math.sin(a)
            p.drawLine(QPointF(12.0 + ca * 6.9, 12.0 + sa * 6.9),
                       QPointF(12.0 + ca * 9.2, 12.0 + sa * 9.2))
    elif name == "moon":
        path([("M", 20.8, 13.2), ("C", 19.6, 18.2, 15.0, 21.2, 10.2, 20.2),
              ("C", 5.4, 19.2, 2.6, 14.6, 3.6, 9.8),
              ("C", 4.4, 6.0, 7.2, 3.4, 10.8, 2.8),
              ("C", 8.8, 6.8, 9.8, 11.6, 13.6, 13.6),
              ("C", 15.8, 14.8, 18.4, 14.8, 20.8, 13.2), ("Z",)])
    elif name == "minimize":
        lines(((5.4, 12.0), (18.6, 12.0)))
    elif name in ("close", "x"):
        lines(((6.4, 6.4), (17.6, 17.6)), ((17.6, 6.4), (6.4, 17.6)))
    elif name == "check":
        path([("M", 5.0, 12.6), ("L", 9.8, 17.4), ("L", 19.0, 7.2)])
    elif name == "note":
        p.setBrush(Qt.NoBrush)
        path([("M", 9.4, 17.4), ("L", 9.4, 6.6), ("L", 18.6, 4.6), ("L", 18.6, 15.2)])
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawEllipse(QPointF(6.8, 17.5), 2.9, 2.2)
        p.drawEllipse(QPointF(16.0, 15.3), 2.9, 2.2)
    elif name == "sliders":
        for y, kx in ((6.5, 9.0), (12.0, 15.2), (17.5, 8.0)):
            lines(((3.6, y), (kx - 2.6, y)), ((kx + 2.6, y), (20.4, y)))
            p.setPen(pen)
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(QPointF(kx, y), 2.4, 2.4)
    elif name == "eq":
        for x, ky in ((6.4, 15.2), (12.0, 8.4), (17.6, 12.6)):
            lines(((x, 3.8), (x, ky - 2.6)), ((x, ky + 2.6), (x, 20.2)))
            p.setPen(pen)
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(QPointF(x, ky), 2.2, 2.2)
    elif name == "sort":
        lines(((4.2, 6.8), (19.8, 6.8)),
              ((4.2, 12.0), (15.4, 12.0)),
              ((4.2, 17.2), (10.8, 17.2)))
    elif name == "scale":
        path([("M", 14.5, 4.5), ("L", 19.5, 4.5), ("L", 19.5, 9.5)])
        lines(((13.6, 10.4), (19.5, 4.5)))
        path([("M", 9.5, 19.5), ("L", 4.5, 19.5), ("L", 4.5, 14.5)])
        lines(((10.4, 13.6), (4.5, 19.5)))
    p.restore()
