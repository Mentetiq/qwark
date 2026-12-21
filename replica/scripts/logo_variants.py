# -*- coding: utf-8 -*-
"""Qwark logo: 12 distinct variants for the owner to choose from."""
from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

OUT = Path(__file__).resolve().parents[1] / "logo-variants"
OUT.mkdir(parents=True, exist_ok=True)
FONTS = Path(r"C:\Windows\Fonts")
S = 1024

SUNSET = [(0.0, (255, 45, 154)), (0.30, (255, 75, 110)), (0.56, (255, 122, 60)), (0.80, (255, 159, 70)), (1.0, (255, 211, 106))]
VERT_SUNSET = [(0.0, (255, 224, 138)), (0.35, (255, 158, 74)), (0.72, (255, 90, 96)), (1.0, (255, 45, 154))]
PLUM = [(0.0, (60, 36, 72)), (0.45, (41, 26, 57)), (1.0, (20, 15, 31))]
MIDNIGHT = [(0.0, (34, 21, 56)), (0.55, (21, 15, 38)), (1.0, (10, 8, 21))]
PEACH = [(0.0, (255, 205, 160)), (0.5, (255, 154, 98)), (1.0, (242, 106, 46))]
GOLD = [(0.0, (255, 244, 214)), (0.28, (255, 215, 140)), (0.55, (255, 160, 74)), (0.8, (214, 104, 38)), (1.0, (120, 52, 22))]


def lerp_color(stops, t):
    t = min(1.0, max(0.0, t))
    for i in range(len(stops) - 1):
        t0, c0 = stops[i]
        t1, c1 = stops[i + 1]
        if t <= t1:
            k = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
            return tuple(int(round(c0[j] + (c1[j] - c0[j]) * k)) for j in range(3))
    return stops[-1][1]


def grad(stops, direction="diag"):
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    if direction == "diag":
        t = (xx * 0.55 + yy * 0.85) / 1.4
        t = (t - t.min()) / (t.max() - t.min())
    elif direction == "vertical":
        t = yy
    elif direction == "horizontal":
        t = xx
    else:  # vertical bottom-up
        t = 1.0 - yy
    lut = np.array([lerp_color(stops, float(v)) for v in np.linspace(0, 1, 1024)], dtype=np.uint8)
    idx = np.clip((t.ravel() * 1023).astype(int), 0, 1023)
    return Image.fromarray(lut[idx].reshape(S, S, 3))


def solid(color):
    return Image.new("RGB", (S, S), color)


def rgba(img, alpha):
    out = img.convert("RGBA")
    if isinstance(alpha, Image.Image):
        out.putalpha(alpha)
    return out


def rounded_mask(radius_frac=0.225):
    big = S * 2
    m = Image.new("L", (big, big), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, big - 1, big - 1), radius=int(big * radius_frac), fill=255)
    return m.resize((S, S), Image.LANCZOS)


def glyph(font_file, text="Q", size_frac=0.80, dy=0.0, dx=0.0, skew=0.0, embolden=0.0):
    big = 900
    font = ImageFont.truetype(str(FONTS / font_file), big)
    bb = font.getbbox(text)
    gw, gh = bb[2] - bb[0], bb[3] - bb[1]
    k = (size_frac * S) / max(gw, gh)
    px = int(round(big * k))
    font = ImageFont.truetype(str(FONTS / font_file), px)
    stroke = int(round(px * embolden))
    bb = font.getbbox(text, stroke_width=stroke)
    gw, gh = bb[2] - bb[0], bb[3] - bb[1]
    x = (S - gw) / 2 - bb[0] + dx * S
    y = (S - gh) / 2 - bb[1] + dy * S
    m = Image.new("L", (S, S), 0)
    ImageDraw.Draw(m).text((x, y), text, font=font, fill=255, stroke_width=stroke, stroke_fill=255)
    if skew:
        # shear around the vertical centre line
        m = m.transform((S, S), Image.AFFINE, (1, skew, -skew * S / 2, 0, 1, 0), resample=Image.BICUBIC)
    return m


def plum_tile(haze=0.5, tile_stops=PLUM, haze_stops=SUNSET, haze_center=(0.5, 0.57), haze_size=(0.64, 0.60)):
    base = grad(tile_stops, "vertical").convert("RGBA")
    arr = np.asarray(base.convert("RGB")).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    dist = np.sqrt(((xx - haze_center[0]) / haze_size[0]) ** 2 + ((yy - haze_center[1]) / haze_size[1]) ** 2)
    h = np.clip(1.0 - dist, 0, 1) ** 1.7
    hrgb = np.asarray(grad(haze_stops, "diag")).astype(np.float32)
    a = (h * haze)[..., None]
    arr = arr * (1 - a) + hrgb * a
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8)).convert("RGBA")


def add_glow(tile, mask, color_img, layers=((0.052, 0.62), (0.012, 0.50)), strength=1.0):
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    cf = np.asarray(color_img.convert("RGB")).astype(np.float32)
    for radius, st in layers:
        blurred = np.asarray(mask.filter(ImageFilter.GaussianBlur(S * radius))).astype(np.float32) / 255.0
        layer = np.dstack([cf, blurred * st * strength * 255.0]).astype(np.uint8)
        glow = Image.alpha_composite(glow, Image.fromarray(layer))
    return Image.alpha_composite(tile, glow)


def paint(tile, mask, fill_img, alpha=1.0):
    layer = fill_img.convert("RGBA")
    if alpha != 1.0:
        mask = mask.point(lambda v: int(v * alpha))
    layer.putalpha(mask)
    return Image.alpha_composite(tile, layer)


def rim(tile, inset=0.016, radius_frac=0.225, alpha=40, width=0.008):
    r = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    pad = int(S * inset)
    ImageDraw.Draw(r).rounded_rectangle((pad, pad, S - pad - 1, S - pad - 1), radius=int((S - 2 * pad) * radius_frac),
                                        outline=(255, 255, 255, alpha), width=max(2, int(S * width)))
    return Image.alpha_composite(tile, r)


def finish(content, mask=None):
    mask = rounded_mask() if mask is None else mask
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(content, (0, 0), mask)
    return out


def shape_layer(draw_fn):
    """Mask from a draw callback using a 2x supersampled canvas."""
    m = Image.new("L", (S * 2, S * 2), 0)
    draw_fn(ImageDraw.Draw(m), S * 2)
    return m.resize((S, S), Image.LANCZOS)


def stars(tile, seed=7, count=26, alpha=110):
    rng = np.random.default_rng(seed)
    r = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(r)
    for _ in range(count):
        x, y = rng.uniform(0.06, 0.94) * S, rng.uniform(0.06, 0.94) * S
        rad = rng.uniform(0.003, 0.007) * S
        a = int(alpha * rng.uniform(0.35, 1.0))
        d.ellipse((x - rad, y - rad, x + rad, y + rad), fill=(255, 236, 220, a))
    return Image.alpha_composite(tile, r)


# ------------------------------------------------------------------ variants


def v01_sun_disc():
    """Retro sunset sun with slits and a plum Q cut out of it."""
    tile = plum_tile(haze=0.30, tile_stops=MIDNIGHT, haze_center=(0.5, 0.5), haze_size=(0.66, 0.62))

    def sun_draw(d, B):
        c, r = B * 0.5, B * 0.385
        d.ellipse((c - r, c - r, c + r, c + r), fill=255)
        for yy, th in ((0.565, 0.028), (0.645, 0.038), (0.735, 0.050), (0.835, 0.064)):
            y0 = B * yy
            d.rectangle((0, y0, B, y0 + B * th), fill=0)
    sun = shape_layer(sun_draw)
    q = glyph("seguibl.ttf", size_frac=0.70, dy=-0.004)
    q_big = q.filter(ImageFilter.MaxFilter(33))
    sun_cut = np.asarray(sun).astype(np.int16) - np.asarray(q_big).astype(np.int16)
    sun_cut = Image.fromarray(np.clip(sun_cut, 0, 255).astype(np.uint8))
    sun_fill = grad(VERT_SUNSET, "vertical")
    tile = add_glow(tile, sun_cut, sun_fill, layers=((0.055, 0.50),), strength=1.0)
    # soft inner shadow ring just outside the Q cut for depth
    ring = Image.fromarray(np.clip(np.asarray(q_big).astype(np.int16) - np.asarray(q.filter(ImageFilter.MaxFilter(9))).astype(np.int16), 0, 255).astype(np.uint8))
    ring_in_sun = Image.fromarray(np.clip(np.asarray(ring).astype(np.int16) * (np.asarray(sun).astype(np.int16) // 255), 0, 255).astype(np.uint8))
    tile = paint(tile, ring_in_sun, solid((28, 17, 40)), alpha=0.55)
    tile = paint(tile, sun_cut, sun_fill)
    # hairline highlight on the Q cut edge
    edge = Image.fromarray(np.clip(np.asarray(q_big).astype(np.int16) - np.asarray(sun).astype(np.int16), 0, 255).astype(np.uint8))
    tile = paint(tile, edge, solid((255, 226, 190)), alpha=0.22)
    return finish(rim(tile, alpha=34))


def v02_neon():
    """Neon-tube outline Q on a near-black plum tile."""
    tile = plum_tile(haze=0.22, tile_stops=[(0.0, (30, 19, 46)), (0.55, (17, 12, 30)), (1.0, (8, 6, 16))])
    q = glyph("seguibl.ttf", size_frac=0.82, dy=-0.02)
    inner = q.filter(ImageFilter.MinFilter(35))  # erode ~17px each side
    tube = Image.fromarray(np.clip(np.asarray(q).astype(np.int16) - np.asarray(inner).astype(np.int16), 0, 255).astype(np.uint8))
    # second thin inner line for a double-neon look
    inner2 = q.filter(ImageFilter.MinFilter(75))
    tube2 = Image.fromarray(np.clip(np.asarray(inner).astype(np.int16) - np.asarray(inner2).astype(np.int16), 0, 255).astype(np.uint8))
    tube2 = tube2.point(lambda v: int(v * 0.55))
    fill = grad([(0.0, (255, 105, 220)), (0.3, (255, 60, 160)), (0.6, (255, 110, 80)), (1.0, (255, 214, 112))], "diag")
    tile = add_glow(tile, tube, fill, layers=((0.085, 0.55), (0.032, 0.85), (0.010, 0.55)), strength=1.0)
    tile = paint(tile, Image.fromarray(np.maximum(np.asarray(tube), np.asarray(tube2)).astype(np.uint8)), fill)
    # hot core: same tube tinted towards white-pink
    core = tube.point(lambda v: int(v * 0.35))
    tile = paint(tile, core, solid((255, 236, 226)))
    return finish(rim(tile, alpha=26))


def v03_ring():
    """Custom geometric ring Q with a chunky diagonal leg, glossy gradient, midnight stars."""
    tile = stars(plum_tile(haze=0.32, tile_stops=MIDNIGHT), seed=11)

    def q_draw(d, B):
        cx, cy, r, w = B * 0.5, B * 0.455, B * 0.300, B * 0.128
        d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
        d.ellipse((cx - r + w, cy - r + w, cx + r - w, cy + r - w), fill=0)
        # leg: chunky round-capped bar leaving the lower-right of the bowl
        ax, ay = cx + r * 0.34, cy + r * 0.34
        bx, by = cx + r * 0.98, cy + r * 1.00
        hw = w * 0.52
        dx, dy = bx - ax, by - ay
        ln = math.hypot(dx, dy)
        nx, ny = -dy / ln * hw, dx / ln * hw
        d.polygon([(ax + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax - nx, ay - ny)], fill=255)
        d.ellipse((bx - hw, by - hw, bx + hw, by + hw), fill=255)
    q = shape_layer(q_draw)
    fill = grad(SUNSET, "diag")
    arr = np.asarray(fill).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    gloss = np.clip(1.0 - yy / 0.36, 0, 1)[..., None] ** 1.5 * 0.30
    arr[..., :3] = arr[..., :3] * (1 - gloss) + 255 * gloss
    fill = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    tile = add_glow(tile, q, fill, layers=((0.052, 0.60), (0.012, 0.45)), strength=1.0)
    tile = paint(tile, q, fill)
    return finish(rim(tile, alpha=38))


def v04_roman():
    """Slanted high-contrast serif Q (GTA VI numeral vibe) with a thin gold inner rim."""
    tile = plum_tile(haze=0.42, tile_stops=PLUM)
    q = glyph("georgiaz.ttf", size_frac=0.86, dy=-0.03, skew=-0.10)
    fill = grad([(0.0, (255, 214, 120)), (0.25, (255, 150, 80)), (0.52, (255, 78, 112)), (0.78, (255, 45, 154)), (1.0, (200, 60, 220))], "diag")
    tile = add_glow(tile, q, fill, layers=((0.060, 0.55), (0.014, 0.40)), strength=1.0)
    tile = paint(tile, q, fill)
    # gold hairline through the glyph (engraved contour)
    er = q.filter(ImageFilter.MinFilter(13))
    line = Image.fromarray(np.clip(np.asarray(q).astype(np.int16) - np.asarray(er).astype(np.int16), 0, 255).astype(np.uint8))
    tile = paint(tile, line, solid((255, 240, 210)), alpha=0.55)
    return finish(rim(tile, alpha=52))


def v05_spark():
    """Ring Q whose tail is a golden four-point spark (Qwark's mascot nod)."""
    tile = plum_tile(haze=0.35, tile_stops=PLUM)

    def ring_draw(d, B):
        cx, cy, r, w = B * 0.5, B * 0.45, B * 0.275, B * 0.105
        d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
        d.ellipse((cx - r + w, cy - r + w, cx + r - w, cy + r - w), fill=0)
    ring = shape_layer(ring_draw)
    ring_fill = grad(SUNSET, "diag")
    tile = add_glow(tile, ring, ring_fill, layers=((0.050, 0.55), (0.012, 0.42)), strength=1.0)
    tile = paint(tile, ring, ring_fill)

    def spark_draw(d, B):
        cx, cy, r = B * 0.745, B * 0.735, B * 0.215
        pts = []
        for i in range(8):
            ang = -math.pi / 2 + i * math.pi / 4
            rr = r if i % 2 == 0 else r * 0.30
            pts.append((cx + rr * math.cos(ang), cy + rr * math.sin(ang)))
        d.polygon(pts, fill=255)
    spark = shape_layer(spark_draw)
    spark_fill = grad([(0.0, (255, 240, 190)), (0.45, (255, 190, 105)), (1.0, (255, 132, 66))], "diag")
    tile = add_glow(tile, spark, spark_fill, layers=((0.040, 0.70), (0.010, 0.55)), strength=1.0)
    tile = paint(tile, spark, spark_fill)
    return finish(rim(tile, alpha=38))


def v06_rustonos():
    """Calm two-tone RustonOS mark: plum glass tile, peach-to-orange Q only."""
    tile = plum_tile(haze=0.30, tile_stops=PLUM, haze_stops=[(0.0, (255, 190, 140)), (1.0, (255, 120, 70))])
    q = glyph("seguibl.ttf", size_frac=0.80, dy=-0.02)
    fill = grad([(0.0, (255, 216, 180)), (0.45, (255, 160, 104)), (1.0, (238, 98, 40))], "vertical")
    arr = np.asarray(fill).astype(np.float32)
    yy = np.mgrid[0:S, 0:S][0].astype(np.float32) / (S - 1)
    gloss = np.clip(1.0 - yy / 0.40, 0, 1)[..., None] ** 1.6 * 0.28
    arr[..., :3] = arr[..., :3] * (1 - gloss) + 255 * gloss
    fill = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    tile = add_glow(tile, q, fill, layers=((0.045, 0.42), (0.010, 0.30)), strength=1.0)
    tile = paint(tile, q, fill)
    return finish(rim(tile, alpha=46))


def v07_bubble():
    """Chat-bubble icon: sunset gradient bubble with a plum Q cut out (free silhouette, no tile)."""
    def bubble_draw(d, B):
        x0, y0, x1, y1 = B * 0.07, B * 0.09, B * 0.93, B * 0.85
        d.rounded_rectangle((x0, y0, x1, y1), radius=int(B * 0.24), fill=255)
        # tail at the bottom-left
        d.polygon([(B * 0.26, B * 0.78), (B * 0.40, B * 0.80), (B * 0.15, B * 0.95)], fill=255)
        d.ellipse((B * 0.17, B * 0.90, B * 0.31, B * 1.00), fill=0)
    bub = shape_layer(bubble_draw)
    tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    fill = grad(SUNSET, "diag")
    arr = np.asarray(fill).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    gloss = np.clip(1.0 - yy / 0.45, 0, 1)[..., None] ** 1.6 * 0.20
    arr[..., :3] = arr[..., :3] * (1 - gloss) + 255 * gloss
    fill = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    # soft shadow/glow under the bubble
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    bl = np.asarray(bub.filter(ImageFilter.GaussianBlur(S * 0.03))).astype(np.float32) / 255.0
    glow = Image.fromarray(np.dstack([np.full((S, S, 3), (255, 70, 120), dtype=np.float32), bl * 120]).astype(np.uint8))
    tile = Image.alpha_composite(tile, glow)
    tile = paint(tile, bub, fill)
    # Q cut-out in deep plum, shifted to the visual centre of the bubble body
    q = glyph("seguibl.ttf", size_frac=0.56, dy=-0.10, dx=-0.01, embolden=0.012)
    tile = paint(tile, q, solid((28, 19, 44)))
    # thin rim highlight on the bubble edge
    er = bub.filter(ImageFilter.MinFilter(15))
    edge = Image.fromarray(np.clip(np.asarray(bub).astype(np.int16) - np.asarray(er).astype(np.int16), 0, 255).astype(np.uint8))
    tile = paint(tile, edge, solid((255, 255, 255)), alpha=0.28)
    return finish(tile, bub)


def v08_stripes():
    """Q filled with retro sunset bands (Vice stripes inside the glyph)."""
    tile = plum_tile(haze=0.30, tile_stops=MIDNIGHT)
    q = glyph("seguibl.ttf", size_frac=0.84, dy=-0.02)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    # quantise y inside the glyph into 6 coloured bands with thin gaps
    bands = [(255, 228, 150), (255, 196, 96), (255, 150, 72), (255, 104, 86), (255, 62, 128), (236, 52, 170)]  # top -> bottom
    n = len(bands)
    span0, span1 = 0.10, 0.92
    ty = (yy - span0) / (span1 - span0)
    gap = 0.016
    band_arr = np.zeros((S, S, 3), dtype=np.float32)
    gap_mask = np.zeros((S, S), dtype=bool)
    for i, c in enumerate(bands):
        lo, hi = i / n + gap / 2, (i + 1) / n - gap / 2
        m = (ty >= lo) & (ty < hi)
        band_arr[m] = c
        gap_mask |= (ty >= hi) & (ty < (i + 1) / n) if i < n - 1 else False
    band_img = Image.fromarray(np.clip(band_arr, 0, 255).astype(np.uint8))
    qv = np.asarray(q).astype(np.float32) / 255.0
    qv[gap_mask] *= 0.0
    q_striped = Image.fromarray(np.clip(qv * 255, 0, 255).astype(np.uint8))
    tile = add_glow(tile, q_striped, band_img, layers=((0.050, 0.58), (0.012, 0.42)), strength=1.0)
    tile = paint(tile, q_striped, band_img)
    return finish(rim(tile, alpha=34))


def v09_badge():
    """Circular medallion: sunset gradient ring, deep plum field, gold Q."""
    tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    d = np.sqrt((xx - 0.5) ** 2 + (yy - 0.5) ** 2)
    outer = shape_layer(lambda dr, B: dr.ellipse((B * 0.035, B * 0.035, B * 0.965, B * 0.965), fill=255))
    inner = shape_layer(lambda dr, B: dr.ellipse((B * 0.145, B * 0.145, B * 0.855, B * 0.855), fill=255))
    ring = Image.fromarray(np.clip(np.asarray(outer).astype(np.int16) - np.asarray(inner).astype(np.int16), 0, 255).astype(np.uint8))
    tile = add_glow(tile, outer, grad(SUNSET, "diag"), layers=((0.05, 0.5),), strength=0.9)
    # outer ring gradient
    tile = paint(tile, ring, grad(SUNSET, "diag"))
    # inner disc: deep plum radial
    plum_fill = grad([(0.0, (52, 32, 68)), (0.6, (30, 20, 48)), (1.0, (16, 12, 28))], "vertical")
    tile = paint(tile, inner, plum_fill)
    # gold Q on the disc
    q = glyph("seguibl.ttf", size_frac=0.50, dy=-0.01)
    gold = grad([(0.0, (255, 245, 214)), (0.4, (255, 206, 128)), (0.72, (255, 150, 76)), (1.0, (226, 96, 44))], "diag")
    tile = add_glow(tile, q, gold, layers=((0.030, 0.45), (0.008, 0.35)), strength=1.0)
    tile = paint(tile, q, gold)
    # hairline between ring and disc
    inner_edge = inner.filter(ImageFilter.MinFilter(9))
    hair = Image.fromarray(np.clip(np.asarray(inner).astype(np.int16) - np.asarray(inner_edge).astype(np.int16), 0, 255).astype(np.uint8))
    tile = paint(tile, hair, solid((255, 236, 205)), alpha=0.5)
    return finish(tile, outer)


def v10_palm():
    """Vice cover: sunset sun, palm silhouette and a peach-gradient Q."""
    tile = plum_tile(haze=0.20, tile_stops=MIDNIGHT)
    cx, cy, R = 0.48, 0.52, 0.365

    def sun_draw(d, B):
        c, r = B * cx, B * cy
        d.ellipse((c - r, c - r, c + r, c + r), fill=255)
        for yy, th in ((0.585, 0.026), (0.66, 0.036), (0.745, 0.048), (0.84, 0.060)):
            y0 = B * yy
            d.rectangle((0, y0, B, y0 + B * th), fill=0)
    sun = shape_layer(sun_draw)
    sun_fill = grad(VERT_SUNSET, "vertical")
    tile = add_glow(tile, sun, sun_fill, layers=((0.05, 0.40),), strength=1.0)
    tile = paint(tile, sun, sun_fill)

    def leaf(d, B, x0, y0, ang, ln, droop, wmax):
        ex, ey = x0 + B * ln * math.cos(ang), y0 + B * ln * math.sin(ang) + B * droop
        mx, my = x0 + B * ln * 0.55 * math.cos(ang), y0 + B * ln * 0.55 * math.sin(ang) - B * droop * 0.15
        prev = None
        left, right = [], []
        steps = 14
        for s in range(steps + 1):
            t_ = s / steps
            bx = (1 - t_) ** 2 * x0 + 2 * (1 - t_) * t_ * mx + t_ ** 2 * ex
            by = (1 - t_) ** 2 * y0 + 2 * (1 - t_) * t_ * my + t_ ** 2 * ey
            tx = 2 * (1 - t_) * (mx - x0) + 2 * t_ * (ex - mx)
            ty = 2 * (1 - t_) * (my - y0) + 2 * t_ * (ey - my)
            ln_ = math.hypot(tx, ty) or 1
            nx, ny = -ty / ln_, tx / ln_
            hw = B * wmax * (math.sin(math.pi * min(1.0, t_ * 0.94 + 0.06)) ** 0.75)
            left.append((bx + nx * hw, by + ny * hw))
            right.append((bx - nx * hw, by - ny * hw))
        d.polygon(left + right[::-1], fill=255)

    def palm_draw(d, B):
        # trunk: curved tapered strip from the base up to the crown
        bx0, by0 = B * 0.815, B * 0.93
        bx1, by1 = B * 0.745, B * 0.505
        ctx_, cty = B * 0.70, B * 0.72
        left, right = [], []
        steps = 16
        for s in range(steps + 1):
            t_ = s / steps
            x = (1 - t_) ** 2 * bx0 + 2 * (1 - t_) * t_ * ctx_ + t_ ** 2 * bx1
            y = (1 - t_) ** 2 * by0 + 2 * (1 - t_) * t_ * cty + t_ ** 2 * by1
            hw = B * (0.034 - 0.020 * t_)
            left.append((x - hw, y))
            right.append((x + hw, y))
        d.polygon(left + right[::-1], fill=255)
        # crown + fronds
        crown_x, crown_y = bx1, by1
        for ang_deg, ln, droop, wmax in ((-178, 0.235, 0.105, 0.040), (-140, 0.255, 0.115, 0.042), (-100, 0.250, 0.120, 0.042),
                                         (-62, 0.245, 0.120, 0.042), (-28, 0.230, 0.110, 0.040), (8, 0.185, 0.095, 0.034)):
            leaf(d, B, crown_x, crown_y, math.radians(ang_deg), ln, droop, wmax)
        r = B * 0.030
        d.ellipse((crown_x - r, crown_y - r, crown_x + r, crown_y + r), fill=255)
    palm = shape_layer(palm_draw)
    tile = paint(tile, palm, solid((21, 14, 36)))

    q = glyph("seguibl.ttf", size_frac=0.66, dy=-0.012, dx=-0.115)
    q_big = q.filter(ImageFilter.MaxFilter(29))
    tile = paint(tile, q_big, solid((21, 14, 36)))
    qfill = grad([(0.0, (255, 236, 180)), (0.4, (255, 182, 100)), (0.75, (255, 112, 88)), (1.0, (255, 62, 134))], "diag")
    tile = add_glow(tile, q, qfill, layers=((0.040, 0.45), (0.010, 0.30)), strength=1.0)
    tile = paint(tile, q, qfill)
    return finish(rim(tile, alpha=34))


def v11_gold():
    """Glossy gold-chrome Q with specular streaks on a deep plum tile."""
    tile = plum_tile(haze=0.30, tile_stops=[(0.0, (48, 28, 64)), (0.5, (30, 20, 48)), (1.0, (14, 11, 26))])
    q = glyph("seguibl.ttf", size_frac=0.82, dy=-0.02)
    gold = grad(GOLD, "vertical")
    arr = np.asarray(gold).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    # diagonal specular bands
    band = np.exp(-((xx * 0.9 + yy * 0.55 - 0.52) ** 2) / (2 * 0.055 ** 2)) + 0.6 * np.exp(-((xx * 0.9 + yy * 0.55 - 0.92) ** 2) / (2 * 0.03 ** 2))
    band = np.clip(band, 0, 1)[..., None] * 0.75
    arr[..., :3] = arr[..., :3] * (1 - band) + 255 * band
    # darker bottom-right for metal contrast
    shade = np.clip((xx + yy - 1.05) * 1.4, 0, 1)[..., None] * 0.35
    arr[..., :3] = arr[..., :3] * (1 - shade)
    gold = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    tile = add_glow(tile, q, grad([(0.0, (255, 220, 150)), (1.0, (255, 140, 70))], "diag"), layers=((0.050, 0.45), (0.012, 0.30)), strength=1.0)
    tile = paint(tile, q, gold)
    return finish(rim(tile, alpha=50))


def v12_light():
    """Bright warm-cream RustonOS tile with the sunset-gradient Q."""
    tile = grad([(0.0, (255, 250, 244)), (0.55, (255, 236, 222)), (1.0, (255, 214, 196))], "vertical").convert("RGBA")
    arr = np.asarray(tile.convert("RGB")).astype(np.float32)
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / (S - 1)
    dist = np.sqrt(((xx - 0.5) / 0.62) ** 2 + ((yy - 0.56) / 0.58) ** 2)
    h = np.clip(1 - dist, 0, 1) ** 1.7
    hrgb = np.asarray(grad(SUNSET, "diag")).astype(np.float32)
    a = (h * 0.16)[..., None]
    arr = arr * (1 - a) + hrgb * a
    tile = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8)).convert("RGBA")
    q = glyph("seguibl.ttf", size_frac=0.80, dy=-0.02)
    # soft plum drop shadow below the Q
    sh = q.filter(ImageFilter.GaussianBlur(S * 0.020))
    sh_img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sh_arr = np.asarray(sh).astype(np.float32) / 255.0
    sh_img = Image.fromarray(np.dstack([np.full((S, S, 3), (96, 40, 70), dtype=np.float32), sh_arr * 150]).astype(np.uint8))
    tile = Image.alpha_composite(tile, Image.fromarray(np.roll(np.asarray(sh_img), int(S * 0.022), axis=0)))
    qfill = grad(SUNSET, "diag")
    qarr = np.asarray(qfill).astype(np.float32)
    gloss = np.clip(1.0 - yy / 0.40, 0, 1)[..., None] ** 1.6 * 0.22
    qarr[..., :3] = qarr[..., :3] * (1 - gloss) + 255 * gloss
    qfill = Image.fromarray(np.clip(qarr, 0, 255).astype(np.uint8))
    tile = paint(tile, q, qfill)
    r = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    pad = int(S * 0.016)
    ImageDraw.Draw(r).rounded_rectangle((pad, pad, S - pad - 1, S - pad - 1), radius=int((S - 2 * pad) * 0.225), outline=(120, 70, 82, 46), width=max(2, int(S * 0.008)))
    tile = Image.alpha_composite(tile, r)
    return finish(tile)


VARIANTS = [
    ("1 sun-disc", v01_sun_disc),
    ("2 neon", v02_neon),
    ("3 ring", v03_ring),
    ("4 roman", v04_roman),
    ("5 spark", v05_spark),
    ("6 rustonos", v06_rustonos),
    ("7 bubble", v07_bubble),
    ("8 stripes", v08_stripes),
    ("9 badge", v09_badge),
    ("10 palm", v10_palm),
    ("11 gold", v11_gold),
    ("12 light", v12_light),
]


def main():
    imgs = {}
    for name, fn in VARIANTS:
        im = fn()
        imgs[name] = im
        num = name.split()[0]
        im.resize((256, 256), Image.LANCZOS).save(OUT / f"q{int(num):02d}.png")
    # two sheets: 6 per sheet (3 cols x 2 rows), 300px cells + small sizes
    label_font = ImageFont.truetype(str(FONTS / "seguibl.ttf"), 22)
    small_font = ImageFont.truetype(str(FONTS / "segoeui.ttf"), 15)
    names = list(imgs)
    for sheet_i in range(2):
        chunk = names[sheet_i * 6:(sheet_i + 1) * 6]
        cell_w, cell_h = 330, 400
        sheet = Image.new("RGB", (cell_w * 3, cell_h * 2 + 10), (20, 18, 27))
        d = ImageDraw.Draw(sheet)
        for idx, name in enumerate(chunk):
            im = imgs[name]
            col, row = idx % 3, idx // 3
            x = col * cell_w + 37
            y = row * cell_h + 16
            big = im.resize((256, 256), Image.LANCZOS)
            sheet.paste(big, (x, y), big)
            d.text((x, y + 264), name, fill=(245, 236, 240), font=label_font)
            sx = x
            for sz, lab in ((48, "48"), (32, "32"), (24, "24"), (16, "16")):
                sm = im.resize((sz, sz), Image.LANCZOS)
                sheet.paste(sm, (sx, y + 304 + (48 - sz) // 2), sm)
                d.text((sx + sz + 5, y + 322), lab, fill=(160, 152, 170), font=small_font)
                sx += sz + 34
        sheet.save(OUT / f"sheet-{sheet_i + 1}.png")
    print("variants written to", OUT)


if __name__ == "__main__":
    main()
