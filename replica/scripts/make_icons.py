#!/usr/bin/env python3
"""Generate the Qwark application/tray icons: a chat bubble with a four-point
spark cut out of it, in the soft RustonOS sunset palette (cream glass tile,
pink -> peach -> gold gradient, soft plum shadow).

    python replica/scripts/make_icons.py            # writes icons/*
    python replica/scripts/make_icons.py --preview  # also writes a preview sheet to %TEMP%

Outputs (all from one 1024 px master, RGBA):
    icons/icon.png           1024 px
    icons/128x128@2x.png     256 px
    icons/128x128.png        128 px
    icons/32x32.png          32 px   (tray icon, embedded via include_bytes!)
    icons/icon.ico           16, 24, 32, 48, 64, 128, 256 px (Windows exe icon)

The same mark is mirrored as vector SVG in web/assets/favicon.svg and the inline
brandMark() in web/assets/ui.js.
"""
from __future__ import annotations

import argparse
import math
import os
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "icons"
S = 1024  # master size

# Soft sunset gradient (pink -> coral -> peach -> gold), the "gentle" palette.
SOFT = [(0.0, (255, 70, 148)), (0.30, (255, 96, 124)), (0.56, (255, 128, 100)), (0.80, (255, 166, 112)), (1.0, (255, 208, 144))]
# Tile haze colour ramp (slightly richer so the faint haze reads on cream).
HAZE = [(0.0, (255, 45, 154)), (0.30, (255, 75, 110)), (0.56, (255, 122, 60)), (0.80, (255, 159, 70)), (1.0, (255, 211, 106))]
CREAM = [(0.0, (255, 250, 244)), (0.55, (255, 236, 222)), (1.0, (255, 214, 196))]

# Geometry in fractions of the tile (mirrored in the inline SVG / favicon).
BUBBLE = dict(x0=0.10, y0=0.11, x1=0.90, y1=0.83, radius=0.235)
TAIL = [(0.285, 0.77), (0.44, 0.80), (0.175, 0.95)]
SPARK = dict(cx=0.50, cy=0.465, radius=0.235, inner=0.18)
RIM = (120, 70, 82, 46)


def lerp_color(stops, t):
    t = min(1.0, max(0.0, t))
    for i in range(len(stops) - 1):
        t0, c0 = stops[i]
        t1, c1 = stops[i + 1]
        if t <= t1:
            k = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
            return tuple(int(round(c0[j] + (c1[j] - c0[j]) * k)) for j in range(3))
    return stops[-1][1]


def gradient_array(stops, direction="diag"):
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    if direction == "diag":
        t = (xx * 0.55 + yy * 0.85) / 1.4
        t = (t - t.min()) / (t.max() - t.min())
    elif direction == "vertical":
        t = yy
    else:
        t = xx
    lut = np.array([lerp_color(stops, float(v)) for v in np.linspace(0, 1, 1024)], dtype=np.uint8)
    idx = np.clip((t.ravel() * 1023).astype(int), 0, 1023)
    return Image.fromarray(lut[idx].reshape(S, S, 3))


def rounded_mask(size=S, radius_frac=0.225):
    big = size * 2
    m = Image.new("L", (big, big), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, big - 1, big - 1), radius=int(big * radius_frac), fill=255)
    return m.resize((size, size), Image.LANCZOS)


def bez2(p0, p1, p2, n=24):
    out = []
    for i in range(n + 1):
        t = i / n
        u = 1 - t
        out.append((u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1]))
    return out


def spark_points(cx, cy, radius, inner=0.18):
    """Four-point spark: symmetric concave arcs between four tips."""
    pts = []
    tips = [-math.pi / 2 + i * math.pi / 2 for i in range(4)]
    for i in range(4):
        a0 = tips[i]
        a1 = tips[(i + 1) % 4]
        amid = a0 + math.pi / 4  # each arc spans +90 degrees (also across the wrap)
        p0 = (cx + radius * math.cos(a0), cy + radius * math.sin(a0))
        p2 = (cx + radius * math.cos(a1), cy + radius * math.sin(a1))
        ctrl = (cx + radius * inner * math.cos(amid), cy + radius * inner * math.sin(amid))
        pts.extend(bez2(p0, ctrl, p2, 20))
    return pts


def bubble_minus_spark(master=1.0, spark_scale=1.0):
    """Mask (S x S) of the chat bubble with the spark cut out. `master` scales the
    tile for small sizes (spark_scale enlarges the cut so it survives 16-32 px)."""
    big = S * 2
    m = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(m)
    b = BUBBLE
    d.rounded_rectangle((big * b["x0"], big * b["y0"], big * b["x1"], big * b["y1"]), radius=int(big * b["radius"]), fill=255)
    d.polygon([(big * x, big * y) for x, y in TAIL], fill=255)
    bubble = m.resize((S, S), Image.LANCZOS).filter(ImageFilter.GaussianBlur(S * 0.0015)).point(lambda v: 255 if v > 128 else 0)
    cut = Image.new("L", (S, S), 0)
    sp = SPARK
    ImageDraw.Draw(cut).polygon(spark_points(sp["cx"] * S, sp["cy"] * S, sp["radius"] * S * spark_scale, sp["inner"]), fill=255)
    arr = np.clip(np.asarray(bubble).astype(np.int16) - np.asarray(cut).astype(np.int16), 0, 255).astype(np.uint8)
    return Image.fromarray(arr), bubble, cut


def compose(spark_scale=1.0) -> Image.Image:
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    # cream glass tile with a faint sunset haze
    tile = gradient_array(CREAM, "vertical").convert("RGBA")
    arr = np.asarray(tile.convert("RGB")).astype(np.float32)
    dist = np.sqrt(((xx - 0.5) / 0.62) ** 2 + ((yy - 0.56) / 0.58) ** 2)
    haze = np.clip(1 - dist, 0, 1) ** 1.7
    haze_rgb = np.asarray(gradient_array(HAZE, "diag")).astype(np.float32)
    a = (haze * 0.16)[..., None]
    arr = arr * (1 - a) + haze_rgb * a
    tile = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8)).convert("RGBA")

    mask, _bubble, _cut = bubble_minus_spark(spark_scale=spark_scale)

    # soft plum drop shadow (offset down, alpha 150)
    sh = np.asarray(mask.filter(ImageFilter.GaussianBlur(S * 0.020))).astype(np.float32) / 255.0
    sh_layer = Image.fromarray(np.dstack([np.full((S, S, 3), (112, 48, 78), dtype=np.float32), sh * 150]).astype(np.uint8))
    sh_layer = Image.fromarray(np.roll(np.asarray(sh_layer), int(S * 0.024), axis=0))
    tile = Image.alpha_composite(tile, sh_layer)

    # gradient stretched across the bubble's own bounding box (pink -> peach -> gold)
    x0, y0, x1, y1 = mask.getbbox()
    bw, bh = x1 - x0, y1 - y0
    t = ((xx * S - x0) / bw * 0.55 + (yy * S - y0) / bh * 0.85) / 1.4
    t = np.clip((t - 0.06) / 0.88, 0, 1)
    lut = np.array([lerp_color(SOFT, float(v)) for v in np.linspace(0, 1, 1024)], dtype=np.float32)
    idx = np.clip((t * 1023).astype(int), 0, 1023)
    fill = lut[idx]
    gloss = np.clip(1.0 - (yy * S - y0) / (0.9 * bh), 0, 1)[..., None] ** 1.8 * 0.24
    fill = fill * (1 - gloss) + 255 * gloss
    layer = Image.fromarray(np.clip(fill, 0, 255).astype(np.uint8)).convert("RGBA")
    layer.putalpha(mask)
    tile = Image.alpha_composite(tile, layer)

    # thin warm hairline rim around the tile
    rim = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    pad = int(S * 0.016)
    ImageDraw.Draw(rim).rounded_rectangle((pad, pad, S - pad - 1, S - pad - 1), radius=int((S - 2 * pad) * 0.225),
                                          outline=RIM, width=max(2, int(S * 0.008)))
    tile = Image.alpha_composite(tile, rim)

    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(tile, (0, 0), rounded_mask())
    return out


def master(small: bool) -> Image.Image:
    # tiny icons get a slightly larger spark cut so the hole stays visible
    return compose(spark_scale=1.10 if small else 1.0)


def resized(im: Image.Image, size: int) -> Image.Image:
    return im.resize((size, size), Image.LANCZOS)


def write_icons() -> None:
    ICONS.mkdir(exist_ok=True)
    normal = master(False)
    small = master(True)
    resized(normal, 1024).save(ICONS / "icon.png")
    resized(normal, 256).save(ICONS / "128x128@2x.png")
    resized(normal, 128).save(ICONS / "128x128.png")
    resized(small, 32).save(ICONS / "32x32.png")
    ico_sizes = [16, 24, 32, 48, 64, 128, 256]
    frames = [resized(small if sz <= 32 else normal, sz) for sz in ico_sizes]
    frames[-1].save(ICONS / "icon.ico", format="ICO", sizes=[(sz, sz) for sz in ico_sizes], append_images=frames[:-1])
    print("wrote", ", ".join(sorted(p.name for p in ICONS.glob("*"))))


def preview() -> None:
    out = Path(os.environ.get("TEMP", ".")) / "opencode" / "logo"
    out.mkdir(parents=True, exist_ok=True)
    normal = master(False)
    small = master(True)
    sheet = Image.new("RGB", (900, 420), (20, 18, 27))
    big = resized(normal, 256)
    sheet.paste(big, (20, 20), big)
    d = ImageDraw.Draw(sheet)
    fonts = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts"
    label = ImageFont.truetype(str(fonts / "segoeui.ttf"), 16)
    x = 310
    for sz in (128, 64, 48, 32, 24, 16):
        im = resized(small if sz <= 32 else normal, sz)
        sheet.paste(im, (x, 20), im)
        d.text((x, 20 + sz + 4), f"{sz}px", fill=(210, 200, 210), font=label)
        x += max(sz, 42) + 22
    d.rectangle((310, 220, 870, 290), fill=(32, 30, 36))
    tx = 330
    for sz in (24, 24, 32):
        im = resized(small, sz)
        sheet.paste(im, (tx, 220 + (70 - sz) // 2), im)
        tx += sz + 26
    sheet.save(out / "final-preview.png")
    print("preview:", out / "final-preview.png")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--preview", action="store_true")
    args = ap.parse_args()
    if args.preview:
        preview()
    else:
        write_icons()
        preview()
