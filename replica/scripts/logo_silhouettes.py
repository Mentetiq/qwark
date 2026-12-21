# -*- coding: utf-8 -*-
"""Silhouette logo candidates in the soft cream / pastel-sunset style of variant 12."""
from __future__ import annotations

import math
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import logo_variants as lv  # noqa: E402
from logo_variants import FONTS, S, SUNSET  # noqa: E402

OUT = Path(__file__).resolve().parents[1] / "logo-variants"
B = S * 2  # supersampled canvas for vector silhouettes


def bez3(p0, p1, p2, p3, n=24):
    out = []
    for i in range(n + 1):
        t = i / n
        u = 1 - t
        out.append((u ** 3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t ** 3 * p3[0],
                    u ** 3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t ** 3 * p3[1]))
    return out


def bez2(p0, p1, p2, n=20):
    out = []
    for i in range(n + 1):
        t = i / n
        u = 1 - t
        out.append((u * u * p0[0] + 2 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2 * u * t * p1[1] + t * t * p2[1]))
    return out


def new_canvas():
    m = Image.new("L", (B, B), 0)
    return m, ImageDraw.Draw(m)


def finish_canvas(m):
    return m.resize((S, S), Image.LANCZOS)


def spark_points(cx, cy, R, inner=0.17, rot=0.0):
    """Classic four-point sparkle: concave quadratic arcs between four tips."""
    pts = []
    tips = [(-math.pi / 2 + rot + i * math.pi / 2) for i in range(4)]
    for i in range(4):
        a0, a1 = tips[i], tips[(i + 1) % 4]
        # Each arc spans +90 degrees; the wrap-around pair would average to the
        # opposite diagonal and bend the star into a pinwheel, so offset from a0.
        amid = a0 + math.pi / 4
        p0 = (cx + R * math.cos(a0), cy + R * math.sin(a0))
        p2 = (cx + R * math.cos(a1), cy + R * math.sin(a1))
        ctrl = (cx + R * inner * math.cos(amid), cy + R * inner * math.sin(amid))
        pts.extend(bez2(p0, ctrl, p2, 18))
    return pts


def spark_mask(cx, cy, R, inner=0.17, rot=0.0):
    m, d = new_canvas()
    d.polygon(spark_points(cx * B, cy * B, R * B, inner, rot), fill=255)
    return m


def circle(m, d, cx, cy, r):
    d.ellipse((cx * B - r * B, cy * B - r * B, cx * B + r * B, cy * B + r * B), fill=255)


def s1_spark():
    return spark_mask(0.5, 0.505, 0.335, inner=0.18)


def s2_spark_dot():
    m, d = new_canvas()
    m.paste(spark_mask(0.475, 0.485, 0.31, inner=0.18), (0, 0), spark_mask(0.475, 0.485, 0.31, inner=0.18))
    circle(m, d, 0.765, 0.745, 0.068)
    return m


def s3_mascot():
    """The Qwark mascot silhouette: rounded drop body with the curled antenna."""
    m, d = new_canvas()
    # body path from mascotSvg (viewBox 0..96), fitted to the tile
    scale = 0.70 * B / 96.0
    ox, oy = B * 0.5 - 48 * scale, B * 0.51 - 48 * scale

    def P(x, y):
        return (ox + x * scale, oy + y * scale)

    body = []
    body += bez3(P(48, 16), P(65, 16), P(80, 29), P(80, 48))
    body += bez3(P(80, 48), P(80, 68), P(66, 83), P(48, 83))
    body += bez3(P(48, 83), P(30, 83), P(16, 68), P(16, 48))
    body += bez3(P(16, 48), P(16, 29), P(31, 16), P(48, 16))
    d.polygon(body, fill=255)
    # antenna curl: thick round-capped stroke + tip dot
    ant = bez3(P(48, 17), P(46, 8), P(55, 3.5), P(62.5, 8), 24)
    w = 4.6 * scale
    for i in range(len(ant) - 1):
        d.line([ant[i], ant[i + 1]], fill=255, width=int(w))
        for p in (ant[i], ant[i + 1]):
            d.ellipse((p[0] - w / 2, p[1] - w / 2, p[0] + w / 2, p[1] + w / 2), fill=255)
    tx, ty = P(63.5, 8.6)
    r = 4.2 * scale
    d.ellipse((tx - r, ty - r, tx + r, ty + r), fill=255)
    return m


def s4_flame():
    m, d = new_canvas()

    def P(x, y):
        return (x * B, y * B)

    pts = []
    pts += bez3(P(0.50, 0.875), P(0.34, 0.86), P(0.255, 0.72), P(0.285, 0.585))
    pts += bez3(P(0.285, 0.585), P(0.305, 0.49), P(0.40, 0.44), P(0.415, 0.355))
    pts += bez3(P(0.415, 0.355), P(0.425, 0.28), P(0.50, 0.195), P(0.575, 0.115))
    pts += bez3(P(0.575, 0.115), P(0.555, 0.24), P(0.70, 0.30), P(0.725, 0.47))
    pts += bez3(P(0.725, 0.47), P(0.75, 0.62), P(0.66, 0.86), P(0.50, 0.875))
    d.polygon(pts, fill=255)
    # inner ember cut (smaller flame)
    inner = []
    inner += bez3(P(0.50, 0.775), P(0.42, 0.765), P(0.385, 0.69), P(0.40, 0.62))
    inner += bez3(P(0.40, 0.62), P(0.42, 0.54), P(0.50, 0.50), P(0.505, 0.425))
    inner += bez3(P(0.505, 0.425), P(0.60, 0.49), P(0.635, 0.585), P(0.615, 0.675))
    inner += bez3(P(0.615, 0.675), P(0.595, 0.75), P(0.56, 0.78), P(0.50, 0.775))
    d.polygon(inner, fill=0)
    return m, ("m", None)


def s5_comet():
    m, d = new_canvas()
    # spark head
    head = spark_mask(0.60, 0.40, 0.275, inner=0.18, rot=math.radians(8))
    m.paste(head, (0, 0), head)
    # two swooshing tails towards the lower-left

    def tail(p0, ctrl, p1, w0, w1):
        spine = bez2((p0[0] * B, p0[1] * B), (ctrl[0] * B, ctrl[1] * B), (p1[0] * B, p1[1] * B), 26)
        left, right = [], []
        n = len(spine)
        for i, (x, y) in enumerate(spine):
            t = i / (n - 1)
            x0, y0 = spine[max(0, i - 1)]
            x1, y1 = spine[min(n - 1, i + 1)]
            dx, dy = x1 - x0, y1 - y0
            ln = math.hypot(dx, dy) or 1
            nx, ny = -dy / ln, dx / ln
            hw = B * (w0 + (w1 - w0) * t) * 0.5
            left.append((x + nx * hw, y + ny * hw))
            right.append((x - nx * hw, y - ny * hw))
        d.polygon(left + right[::-1], fill=255)

    tail((0.585, 0.455), (0.44, 0.50), (0.175, 0.80), 0.085, 0.0)
    tail((0.545, 0.415), (0.42, 0.40), (0.235, 0.66), 0.05, 0.0)
    return m


def s6_sunrise():
    m, d = new_canvas()
    cx, cy, r = 0.5 * B, 0.665 * B, 0.255 * B
    d.pieslice((cx - r, cy - r, cx + r, cy + r), 180, 360, fill=255)
    # horizon bar
    d.rounded_rectangle((B * 0.205, B * 0.665, B * 0.795, B * 0.735), radius=int(B * 0.035), fill=255)
    # rays
    for deg in (-152, -124, -90, -56, -28):
        a = math.radians(deg)
        r0, r1, w = 0.325 * B, 0.435 * B, 0.030 * B
        x0, y0 = cx + r0 * math.cos(a), cy + r0 * math.sin(a)
        x1, y1 = cx + r1 * math.cos(a), cy + r1 * math.sin(a)
        d.line([(x0, y0), (x1, y1)], fill=255, width=int(w * 2))
        for (px, py) in ((x0, y0), (x1, y1)):
            d.ellipse((px - w, py - w, px + w, py + w), fill=255)
    # clip the rays above the sun so they don't touch the bar awkwardly (keep simple)
    return m


def s7_bubble():
    bubble = Image.new("L", (B, B), 0)
    d = ImageDraw.Draw(bubble)
    d.rounded_rectangle((B * 0.10, B * 0.11, B * 0.90, B * 0.83), radius=int(B * 0.235), fill=255)
    d.polygon([(B * 0.285, B * 0.77), (B * 0.44, B * 0.80), (B * 0.175, B * 0.95)], fill=255)
    # clean the tail corners a little
    bubble = bubble.filter(ImageFilter.GaussianBlur(1)).point(lambda v: 255 if v > 128 else 0)
    cut = spark_mask(0.50, 0.465, 0.235, inner=0.18).resize((B, B), Image.LANCZOS)
    arr = np.clip(np.asarray(bubble).astype(np.int16) - np.asarray(cut).astype(np.int16), 0, 255).astype(np.uint8)
    return Image.fromarray(arr)


def s8_sparkles():
    m, d = new_canvas()
    big = spark_mask(0.44, 0.565, 0.335, inner=0.18)
    small = spark_mask(0.735, 0.285, 0.165, inner=0.2, rot=math.radians(10))
    m = Image.fromarray(np.maximum(np.asarray(big), np.asarray(small)).astype(np.uint8))
    # extra tiny dot accent
    m2, d2 = new_canvas()
    circle(m2, d2, 0.755, 0.66, 0.036)
    return Image.fromarray(np.maximum(np.asarray(m), np.asarray(m2)).astype(np.uint8))


# ------------------------------------------------------------------ composition (#12 style)


def cream_tile(haze=0.16):
    tile = lv.grad([(0.0, (255, 250, 244)), (0.55, (255, 236, 222)), (1.0, (255, 214, 196))], "vertical").convert("RGBA")
    arr = np.asarray(tile.convert("RGB")).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    dist = np.sqrt(((xx - 0.5) / 0.62) ** 2 + ((yy - 0.56) / 0.58) ** 2)
    h = np.clip(1 - dist, 0, 1) ** 1.7
    hrgb = np.asarray(lv.grad(SUNSET, "diag")).astype(np.float32)
    a = (h * haze)[..., None]
    arr = arr * (1 - a) + hrgb * a
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8)).convert("RGBA")


def compose(mask, shadow=True, shadow_alpha=150):
    tile = cream_tile()
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    if shadow:
        sh = mask.filter(ImageFilter.GaussianBlur(S * 0.020))
        s_arr = np.asarray(sh).astype(np.float32) / 255.0
        sh_layer = Image.fromarray(np.dstack([np.full((S, S, 3), (112, 48, 78), dtype=np.float32), s_arr * shadow_alpha]).astype(np.uint8))
        sh_layer = Image.fromarray(np.roll(np.asarray(sh_layer), int(S * 0.024), axis=0))
        tile = Image.alpha_composite(tile, sh_layer)
    # gentle sunset gradient stretched across the silhouette's own bounding box
    bbox = mask.getbbox() or (0, 0, S, S)
    x0, y0, x1, y1 = bbox
    bw, bh = max(1, x1 - x0), max(1, y1 - y0)
    SOFT = [(0.0, (255, 70, 148)), (0.30, (255, 96, 124)), (0.56, (255, 128, 100)), (0.80, (255, 166, 112)), (1.0, (255, 208, 144))]
    t = ((xx - x0 / S) / (bw / S) * 0.55 + (yy - y0 / S) / (bh / S) * 0.85) / 1.4
    t = np.clip((t - 0.06) / 0.88, 0, 1)
    lut = np.array([lv.lerp_color(SOFT, float(v)) for v in np.linspace(0, 1, 1024)], dtype=np.float32)
    idx = np.clip((t * 1023).astype(int), 0, 1023)
    qarr = lut[idx]
    gloss = np.clip(1.0 - (yy - y0 / S) / max(1e-3, 0.9 * bh / S), 0, 1)[..., None] ** 1.8 * 0.24
    qarr = qarr * (1 - gloss) + 255 * gloss
    qfill = Image.fromarray(np.clip(qarr, 0, 255).astype(np.uint8))
    tile = lv.paint(tile, mask, qfill)
    r = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    pad = int(S * 0.016)
    ImageDraw.Draw(r).rounded_rectangle((pad, pad, S - pad - 1, S - pad - 1), radius=int((S - 2 * pad) * 0.225), outline=(120, 70, 82, 46), width=max(2, int(S * 0.008)))
    tile = Image.alpha_composite(tile, r)
    return lv.finish(tile)


def build():
    items = [
        ("S1 spark", s1_spark),
        ("S2 spark+dot", s2_spark_dot),
        ("S3 mascot", s3_mascot),
        ("S4 flame", lambda: s4_flame()[0]),
        ("S5 comet", s5_comet),
        ("S6 sunrise", s6_sunrise),
        ("S7 bubble+spark", s7_bubble),
        ("S8 sparkles", s8_sparkles),
    ]
    imgs = {}
    for name, fn in items:
        m = fn()
        if not isinstance(m, Image.Image):
            m = finish_canvas(m)
        elif m.size != (S, S):
            m = m.resize((S, S), Image.LANCZOS)
        im = compose(m)
        imgs[name] = im
        num = name.split()[0].lower()
        im.resize((256, 256), Image.LANCZOS).save(OUT / f"{num}.png")
    # sheet: 4 cols x 2 rows
    label_font = ImageFont.truetype(str(FONTS / "seguibl.ttf"), 22)
    small_font = ImageFont.truetype(str(FONTS / "segoeui.ttf"), 15)
    names = list(imgs)
    cell_w, cell_h = 330, 400
    sheet = Image.new("RGB", (cell_w * 4, cell_h * 2 + 10), (70, 62, 80))
    d = ImageDraw.Draw(sheet)
    for idx, name in enumerate(names):
        im = imgs[name]
        col, row = idx % 4, idx // 4
        x = col * cell_w + 37
        y = row * cell_h + 16
        big = im.resize((256, 256), Image.LANCZOS)
        sheet.paste(big, (x, y), big)
        d.text((x, y + 264), name, fill=(250, 242, 246), font=label_font)
        sx = x
        for sz, lab in ((48, "48"), (32, "32"), (24, "24"), (16, "16")):
            sm = im.resize((sz, sz), Image.LANCZOS)
            sheet.paste(sm, (sx, y + 304 + (48 - sz) // 2), sm)
            d.text((sx + sz + 5, y + 322), lab, fill=(220, 208, 224), font=small_font)
            sx += sz + 34
    sheet.save(OUT / "sheet-silhouettes.png")
    print("silhouettes written to", OUT)


if __name__ == "__main__":
    build()
