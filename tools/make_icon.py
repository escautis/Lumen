"""Generates assets/icon.ico and assets/icon.png for Lumen."""

import os
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "assets")
os.makedirs(OUT, exist_ok=True)

S = 1024


def lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def gradient(size, stops):
    small = Image.new("RGB", (128, 128))
    px = small.load()
    for y in range(128):
        for x in range(128):
            t = (x + y) / 254.0
            for i in range(len(stops) - 1):
                p0, c0 = stops[i]
                p1, c1 = stops[i + 1]
                if p0 <= t <= p1:
                    px[x, y] = lerp(c0, c1, (t - p0) / (p1 - p0))
                    break
    return small.resize((size, size), Image.BICUBIC)


bg = gradient(S, [(0.0, (108, 92, 231)), (0.48, (196, 76, 214)), (1.0, (255, 59, 92))]).convert("RGBA")

# soft glow
glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
gp = glow.load()
for y in range(0, S, 2):
    for x in range(0, S, 2):
        d = ((x - S * 0.26) ** 2 + (y - S * 0.2) ** 2) ** 0.5 / (S * 0.62)
        a = int(max(0, 1 - d) ** 2 * 110)
        for yy in range(y, min(y + 2, S)):
            for xx in range(x, min(x + 2, S)):
                gp[xx, yy] = (255, 255, 255, a)
bg = Image.alpha_composite(bg, glow)

# squircle mask
mask = Image.new("L", (S, S), 0)
md = ImageDraw.Draw(mask)
md.rounded_rectangle((28, 28, S - 28, S - 28), radius=232, fill=255)
mask = mask.filter(ImageFilter.GaussianBlur(0.8))

# note glyph on its own layer
note = Image.new("RGBA", (S, S), (0, 0, 0, 0))
nd = ImageDraw.Draw(note)
W = (255, 255, 255, 250)
# stems
nd.rounded_rectangle((398, 300, 462, 742), radius=30, fill=W)
nd.rounded_rectangle((662, 226, 726, 668), radius=30, fill=W)
# beam
nd.polygon([(398, 300), (726, 226), (726, 330), (398, 404)], fill=W)
nd.line([(398, 300), (726, 226)], fill=W, width=40)
# note heads
for cx, cy in ((330, 744), (594, 670)):
    head = Image.new("RGBA", (300, 300), (0, 0, 0, 0))
    hd = ImageDraw.Draw(head)
    hd.ellipse((30, 68, 270, 232), fill=W)
    head = head.rotate(22, resample=Image.BICUBIC, expand=False)
    note.alpha_composite(head, (cx - 150, cy - 150))
note = note.rotate(-6, resample=Image.BICUBIC, center=(512, 512))

# subtle drop shadow under note
sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
sh_alpha = note.split()[3].filter(ImageFilter.GaussianBlur(16))
sh.paste((30, 10, 50, 110), (0, 18), sh_alpha)

icon = Image.new("RGBA", (S, S), (0, 0, 0, 0))
icon.alpha_composite(bg)
icon.alpha_composite(sh)
icon.alpha_composite(note)

# inner top highlight
hl = Image.new("RGBA", (S, S), (0, 0, 0, 0))
hd = ImageDraw.Draw(hl)
hd.rounded_rectangle((40, 40, S - 40, S - 40), radius=222, outline=(255, 255, 255, 90), width=10)
icon = Image.alpha_composite(icon, hl)

# apply rounded mask
out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
out.paste(icon, (0, 0), mask)
out = out.resize((512, 512), Image.LANCZOS)

png = out.resize((256, 256), Image.LANCZOS)
png.save(os.path.join(OUT, "icon.png"))
out.save(os.path.join(OUT, "icon_512.png"))
out.save(os.path.join(OUT, "icon.ico"), format="ICO",
         sizes=[(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (24, 24), (16, 16)])
print("ok", os.listdir(OUT))
