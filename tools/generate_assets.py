#!/usr/bin/env python3
"""Generator asset pack orisinal Entrepreneur World (Milestone 9).

Semua gambar digambar prosedural dari nol oleh skrip ini (PIL + numpy),
seed deterministik per nama asset. TIDAK ada tekstur/model/suara/font/logo
Mojang atau pihak ketiga yang disalin/ditiru; motifnya generik (rumput,
bata, genteng tanah liat, kain lapak, anyaman) dengan palet sendiri.

Teknik kualitas (pengganti noise per-piksel 16px Milestone 8):
- tile digambar di 256px (supersample 4x) lalu di-downscale ke 64px,
  sehingga tepi bentuk anti-aliased dan detail halus terbaca;
- value-noise fBm yang tileable (wrap) untuk variasi bidang besar,
  bukan salt-and-pepper per piksel;
- setiap elemen (bata, paving, genteng, batu) punya bevel:
  terang di kiri-atas, gelap di kanan-bawah, bayangan di nat/celah;
- variasi hue per elemen, bukan hanya terang-gelap;
- palet muted tropis Samarinda/Mahakam (sage, krem hangat, terakota,
  teal dalam, plum redup, emas kuningan) - bukan neon jenuh.

Jalankan:  python3 tools/generate_assets.py
Keluaran:  crates/game/assets-original/...
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates", "game", "assets-original")
SS = 256          # ukuran gambar supersample per tile
TILE = 64         # ukuran tile final
COLS, ROWS = 8, 8  # atlas 8x8 = 64 tile (0..63), 512x512

# ---------------------------------------------------------------- palet
PALETTE = {
    "sage": "#6FA055", "sage_gelap": "#4A7A3C", "sage_terang": "#93BE6E",
    "lumut": "#557D46", "tanah": "#8A6547", "tanah_gelap": "#65452E",
    "krem": "#EFE3CC", "plester": "#E7DCC4", "pasir": "#E3D2A8",
    "terakota": "#B45F45", "terakota_gelap": "#8C4430",
    "teal": "#2E6E6A", "teal_gelap": "#1E4F4C", "teal_terang": "#4E9791",
    "plum": "#6B4E7E", "plum_gelap": "#4A3560",
    "kuningan": "#C99A3C", "emas_terang": "#E8C46A",
    "kayu": "#9A7448", "kayu_gelap": "#6E4F30", "kayu_terang": "#BC9663",
    "batu": "#8D8B84", "batu_gelap": "#5F5D58", "beton": "#A9A69C",
    "air": "#2E6E96", "air_terang": "#5FA8C4",
    "merah_lapak": "#B44A3E", "mustard": "#D9A441",
    "tinta": "#2A2233", "panel": "#241C33",
}


def C(hexstr, a=255):
    h = hexstr.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)


def mix(c1, c2, t):
    return tuple(int(c1[i] + (c2[i] - c1[i]) * t) for i in range(3)) + (c1[3],)


def shade(c, f):
    return tuple(max(0, min(255, int(c[i] * f))) for i in range(3)) + (c[3],)


def rng_for(name):
    seed = int(hashlib.sha256(("ew-m9-" + name).encode()).hexdigest()[:12], 16)
    return random.Random(seed)


# ------------------------------------------------- noise tileable (fBm)
def _value_noise(size, cells, rng):
    grid = np.array([[rng.random() for _ in range(cells)] for _ in range(cells)],
                    dtype=np.float64)
    ys, xs = np.mgrid[0:size, 0:size]
    fx = xs / size * cells
    fy = ys / size * cells
    x0 = np.floor(fx).astype(int)
    y0 = np.floor(fy).astype(int)
    tx = fx - x0
    ty = fy - y0
    tx = tx * tx * (3 - 2 * tx)
    ty = ty * ty * (3 - 2 * ty)
    g = lambda xx, yy: grid[yy % cells, xx % cells]
    top = g(x0, y0) * (1 - tx) + g(x0 + 1, y0) * tx
    bot = g(x0, y0 + 1) * (1 - tx) + g(x0 + 1, y0 + 1) * tx
    return top * (1 - ty) + bot * ty


def fbm(size, rng, octaves=(3, 6, 12, 24)):
    total, amp, norm = np.zeros((size, size)), 1.0, 0.0
    for cells in octaves:
        total += _value_noise(size, cells, rng) * amp
        norm += amp
        amp *= 0.55
    return total / norm


def grade(img, rng, amp=0.16, warm=0.05, octaves=(3, 6, 12, 24)):
    """Variasi bidang besar tileable + geser hangat/dingin halus."""
    n = fbm(img.size[0], rng, octaves)
    arr = np.asarray(img).astype(np.float64)
    f = 1.0 + (n - 0.5) * 2 * amp
    arr[..., 0] *= f * (1 + (n - 0.5) * warm)
    arr[..., 1] *= f
    arr[..., 2] *= f * (1 - (n - 0.5) * warm)
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA")


def canvas(base):
    return Image.new("RGBA", (SS, SS), base)


def with_overlay(img, fn):
    """Gambar fn(draw) di layer terpisah lalu alpha-composite (PIL Draw
    pada RGBA menimpa alpha, bukan memblend - sumber lubang tembus M9 v1)."""
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    fn(ImageDraw.Draw(layer))
    return Image.alpha_composite(img, layer)


def finish(img, rng, grain=5, opaque=True):
    """Downscale 256->64 + grain sangat halus (bukan noise kasar)."""
    out = img.resize((TILE, TILE), Image.LANCZOS)
    if grain:
        arr = np.asarray(out).astype(np.int16)
        g = np.array([[rng.randint(-grain, grain) for _ in range(TILE)]
                      for _ in range(TILE)], dtype=np.int16)
        solid = arr[..., 3] > 200
        for ch in range(3):
            arr[..., ch] = np.where(solid, arr[..., ch] + g, arr[..., ch])
        out = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA")
    if opaque:
        arr = np.asarray(out).copy()
        arr[..., 3] = 255
        out = Image.fromarray(arr, "RGBA")
    return out


def wrap(fn):
    """Gambar bentuk di 9 offset agar tile seamless di semua tepi."""
    for dx in (-SS, 0, SS):
        for dy in (-SS, 0, SS):
            fn(dx, dy)


def bevel(d, box, fill, r=6, hi=1.18, lo=0.72, w=5):
    x0, y0, x1, y1 = box
    d.rounded_rectangle(box, r, fill=fill)
    d.line([(x0 + r, y0 + w // 2), (x1 - r, y0 + w // 2)], fill=shade(fill, hi), width=w)
    d.line([(x0 + w // 2, y0 + r), (x0 + w // 2, y1 - r)], fill=shade(fill, hi * 0.97), width=w)
    d.line([(x0 + r, y1 - w // 2), (x1 - r, y1 - w // 2)], fill=shade(fill, lo), width=w)
    d.line([(x1 - w // 2, y0 + r), (x1 - w // 2, y1 - r)], fill=shade(fill, lo * 1.05), width=w)


def speckles(d, rng, n, colors, rmin=1.5, rmax=4.5, alpha=255):
    for _ in range(n):
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        r = rng.uniform(rmin, rmax)
        col = rng.choice(colors)
        col = col[:3] + (alpha,)
        wrap(lambda dx, dy, x=x, y=y, r=r, col=col:
             d.ellipse([x + dx - r, y + dy - r, x + dx + r, y + dy + r], fill=col))


def cracks(d, rng, n, color, width=2):
    for _ in range(n):
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        pts = [(x, y)]
        ang = rng.uniform(0, math.tau)
        for _ in range(rng.randint(3, 6)):
            ang += rng.uniform(-0.9, 0.9)
            x += math.cos(ang) * rng.uniform(14, 34)
            y += math.sin(ang) * rng.uniform(14, 34)
            pts.append((x, y))
        wrap(lambda dx, dy, pts=pts:
             d.line([(px + dx, py + dy) for px, py in pts], fill=color,
                    width=width, joint="curve"))


# ------------------------------------------------------------ tile 0..30
# Indeks 0..30 SENGAJA sama semantiknya dengan atlas lama voxel.rs
# (Block::tiles) supaya integrasi = ganti sumber atlas saja.

def t_grass_top(rng, variant=0):
    base = [C("#67964C"), C("#5E8F49"), C("#74A356")][variant]
    img = grade(canvas(base), rng, 0.20)
    d = ImageDraw.Draw(img)
    # petak kering/lumut bidang besar (anti-tiling)
    def patches(pd):
        for _ in range(7):
            x, y, r = rng.uniform(0, SS), rng.uniform(0, SS), rng.uniform(28, 70)
            col = rng.choice([C("#7FA85A", 64), C("#557F42", 70), C("#86A860", 48)])
            wrap(lambda dx, dy, x=x, y=y, r=r, col=col:
                 pd.ellipse([x + dx - r, y + dy - r * .7, x + dx + r, y + dy + r * .7], fill=col))
    img = with_overlay(img, patches)
    d = ImageDraw.Draw(img)
    # helai rumput: goresan pendek melengkung, hue bervariasi
    greens = [C("#4E7F3A"), C("#7FB45E"), C("#93C46E"), C("#5C9046"), C("#A8C476")]
    for _ in range(900):
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        ln, lean = rng.uniform(7, 16), rng.uniform(-4, 4)
        col = rng.choice(greens)
        wrap(lambda dx, dy, x=x, y=y, ln=ln, lean=lean, col=col:
             d.line([(x + dx, y + dy), (x + dx + lean, y + dy - ln)], fill=col, width=3))
    if variant == 2:  # padang berbunga kecil
        speckles(d, rng, 26, [C("#E8E3C8"), C("#E3B7C8"), C("#E8C46A")], 2.5, 4.5)
    speckles(d, rng, 60, [C("#4A7038"), C("#8FBF68")], 1.5, 3)
    return img


def _dirt_body(rng, base=C("#85603F")):
    img = grade(canvas(base), rng, 0.18)
    d = ImageDraw.Draw(img)
    for _ in range(46):  # gumpalan tanah
        x, y, r = rng.uniform(0, SS), rng.uniform(0, SS), rng.uniform(8, 22)
        col = rng.choice([C("#755234", 130), C("#96714C", 120), C("#6B4A30", 120)])
        wrap(lambda dx, dy, x=x, y=y, r=r, col=col:
             d.ellipse([x + dx - r, y + dy - r * .75, x + dx + r, y + dy + r * .75], fill=col))
    for _ in range(26):  # kerikil kecil berbevel
        x, y, r = rng.uniform(0, SS), rng.uniform(0, SS), rng.uniform(3.5, 8)
        col = rng.choice([C("#9B8B78"), C("#7E7264"), C("#A99A86")])
        def stone(dx, dy, x=x, y=y, r=r, col=col):
            d.ellipse([x + dx - r, y + dy - r * .8, x + dx + r, y + dy + r * .8], fill=col)
            d.arc([x + dx - r, y + dy - r * .8, x + dx + r, y + dy + r * .8],
                  140, 320, fill=shade(col, 1.22), width=2)
        wrap(stone)
    cracks(d, rng, 5, C("#5E4028", 160), 2)
    speckles(d, rng, 130, [C("#6E4E33"), C("#9C7852")], 1.2, 2.6)
    return img


def t_grass_side(rng):
    img = _dirt_body(rng)
    d = ImageDraw.Draw(img)
    # bibir rumput tidak rata + helai menjuntai
    pts = [(0, 0), (SS, 0)]
    for x in range(SS, -1, -8):
        pts.append((x, 34 + 16 * math.sin(x / 23.0) + rng.uniform(-7, 12)))
    d.polygon(pts, fill=C("#5E8F49"))
    for x in range(0, SS, 4):
        y = 36 + 16 * math.sin(x / 23.0)
        ln = rng.uniform(10, 42)
        col = rng.choice([C("#4E7F3A"), C("#7FB45E"), C("#67964C")])
        d.line([(x, y), (x + rng.uniform(-4, 4), y + ln)], fill=col, width=4)
    img = grade(img, rng, 0.07, octaves=(6, 12, 24))
    return img


def t_dirt(rng):
    return _dirt_body(rng)


def t_stone(rng):
    img = grade(canvas(C("#8A8880")), rng, 0.15)
    d = ImageDraw.Draw(img)
    for _ in range(9):  # faset bidang besar
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        r = rng.uniform(45, 95)
        pts = [(x + r * math.cos(a), y + r * math.sin(a))
               for a in [i * math.tau / rng.randint(5, 7) + rng.uniform(0, 1)
                         for i in range(6)]]
        col = rng.choice([C("#83817B"), C("#918F88"), C("#88867F")])
        wrap(lambda dx, dy, pts=pts, col=col:
             d.polygon([(px + dx, py + dy) for px, py in pts], fill=col))
    cracks(d, rng, 7, C("#63615C"), 3)
    cracks(d, rng, 4, C("#9E9C94"), 2)
    speckles(d, rng, 220, [C("#74726C"), C("#A2A099"), C("#8F8D85")], 1.2, 3)
    return img


def t_sand(rng):
    img = grade(canvas(C("#E0CFA3")), rng, 0.08)
    d = ImageDraw.Draw(img)
    for row in range(6):  # riak angin lembut
        y = row * 44 + rng.uniform(-6, 6)
        pts = [(x, y + 7 * math.sin(x / 34.0 + row)) for x in range(-8, SS + 9, 8)]
        d.line(pts, fill=C("#CDB586", 150), width=7)
        d.line([(x, yy + 6) for x, yy in pts], fill=C("#EFE0B8", 160), width=5)
    speckles(d, rng, 320, [C("#C9B183"), C("#F2E6C2"), C("#B89B6E")], 1, 2.4)
    return img


def t_log_side(rng):
    img = grade(canvas(C("#6E5236")), rng, 0.12)
    d = ImageDraw.Draw(img)
    x = 0
    while x < SS:  # alur kulit kayu vertikal bergelombang
        w = rng.uniform(16, 30)
        col = rng.choice([C("#7D5F3E"), C("#64482C"), C("#86663F"), C("#5A4028")])
        pts_l = [(x + 4 * math.sin((y + x) / 40.0), y) for y in range(0, SS + 1, 16)]
        pts_r = [(x + w + 4 * math.sin((y + x) / 40.0), y) for y in range(SS, -1, -16)]
        d.polygon(pts_l + pts_r, fill=col)
        d.line(pts_l, fill=C("#46311E", 220), width=4)
        d.line([(px + 5, py) for px, py in pts_l], fill=shade(col, 1.25), width=3)
        x += w
    for _ in range(3):  # mata kayu
        x, y = rng.uniform(20, SS - 20), rng.uniform(20, SS - 20)
        for r in (13, 9, 5):
            d.ellipse([x - r, y - r * 1.25, x + r, y + r * 1.25],
                      outline=C("#4A3420"), width=3)
    speckles(d, rng, 40, [C("#557D46", 150)], 2, 5)  # lumut tipis
    return img


def t_log_top(rng):
    img = canvas(C("#C8A671"))
    d = ImageDraw.Draw(img)
    cx = cy = SS / 2
    for r in range(124, 8, -11):  # cincin tahun bergelombang
        col = C("#B28C56") if (r // 11) % 2 else C("#D2B07C")
        pts = [(cx + (r + 3 * math.sin(a * 3 + r)) * math.cos(a),
                cy + (r + 3 * math.sin(a * 3 + r)) * math.sin(a))
               for a in [i * math.tau / 48 for i in range(49)]]
        d.line(pts, fill=col, width=9)
    d.ellipse([cx - 9, cy - 9, cx + 9, cy + 9], fill=C("#9A7448"))
    for a in (0.4, 2.4, 4.4):  # retak radial
        d.line([(cx, cy), (cx + 118 * math.cos(a), cy + 118 * math.sin(a))],
               fill=C("#8A653C"), width=4)
    d.ellipse([2, 2, SS - 2, SS - 2], outline=C("#5A4028"), width=14)  # kulit
    d.ellipse([10, 10, SS - 10, SS - 10], outline=C("#7D5F3E"), width=5)
    return grade(img, rng, 0.06, octaves=(6, 12, 24))


def t_leaves(rng, palm=False):
    img = canvas(C("#33512A"))
    d = ImageDraw.Draw(img)
    greens = [C("#3F6B32"), C("#4E7F3A"), C("#5E9448"), C("#6FA855"), C("#466F38")]
    for _ in range(240 if not palm else 150):
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        ln = rng.uniform(26, 46) if palm else rng.uniform(18, 34)
        wd = ln * (0.16 if palm else 0.42)
        ang = rng.uniform(0, math.tau)
        col = rng.choice(greens)
        def leaf(dx, dy, x=x, y=y, ln=ln, wd=wd, ang=ang, col=col):
            tip = (x + dx + ln * math.cos(ang), y + dy + ln * math.sin(ang))
            px, py = -math.sin(ang), math.cos(ang)
            mid = (x + dx + ln * .5 * math.cos(ang), y + dy + ln * .5 * math.sin(ang))
            d.polygon([(x + dx, y + dy),
                       (mid[0] + px * wd, mid[1] + py * wd), tip,
                       (mid[0] - px * wd, mid[1] - py * wd)], fill=col)
            d.line([(x + dx, y + dy), tip], fill=shade(col, 1.28), width=2)
        wrap(leaf)
    # lubang tembus cahaya antar daun
    arr = np.asarray(img).copy()
    holes = fbm(SS, rng, (12, 24)) > 0.86
    arr[holes, 3] = 0
    return Image.fromarray(arr, "RGBA")


def _planks(rng, base_cols, rows=4, vertical=False):
    img = canvas(C("#4E3822"))
    d = ImageDraw.Draw(img)
    step = SS // rows
    for i in range(rows):
        col = rng.choice(base_cols)
        box = [0, i * step + 2, SS, (i + 1) * step - 2]
        d.rectangle(box, fill=col)
        d.line([(0, i * step + 3), (SS, i * step + 3)], fill=shade(col, 1.2), width=4)
        d.line([(0, (i + 1) * step - 4), (SS, (i + 1) * step - 4)],
               fill=shade(col, 0.66), width=5)
        for _ in range(7):  # serat kayu
            y = i * step + rng.uniform(8, step - 8)
            pts = [(x, y + 2.5 * math.sin(x / 30.0 + i * 2 + y)) for x in range(0, SS + 1, 16)]
            d.line(pts, fill=shade(col, rng.uniform(0.78, 0.92)), width=2)
        if rng.random() < 0.8:  # mata kayu
            x, y = rng.uniform(24, SS - 24), i * step + step / 2
            for r in (8, 4.5):
                d.ellipse([x - r, y - r * .7, x + r, y + r * .7],
                          outline=shade(col, 0.62), width=3)
        for x in (14, SS - 14):  # paku
            d.ellipse([x - 3.5, i * step + step / 2 - 3.5,
                       x + 3.5, i * step + step / 2 + 3.5], fill=C("#5A4A3A"))
            d.ellipse([x - 1.5, i * step + step / 2 - 2, x + .5, i * step + step / 2],
                      fill=C("#9A8A76"))
    img = grade(img, rng, 0.08, octaves=(4, 8, 16))
    return img.rotate(90, expand=False) if vertical else img


def t_planks(rng):
    return _planks(rng, [C("#A67E52"), C("#9C7448"), C("#B08658"), C("#93703F")])


def t_glass(rng):
    img = canvas(C("#BFE0E4", 34))
    d = ImageDraw.Draw(img)
    # kilau diagonal lembut
    for off, w, a in ((-40, 46, 66), (30, 20, 90), (150, 60, 40)):
        d.polygon([(off, SS), (off + w, SS), (off + w + 130, 0), (off + 130, 0)],
                  fill=C("#FFFFFF", a))
    frame = C("#E7DCC4")
    d.rectangle([0, 0, SS - 1, SS - 1], outline=frame, width=14)
    d.rectangle([7, 7, SS - 8, SS - 8], outline=C("#2E6E6A"), width=4)
    d.line([(0, 3), (SS, 3)], fill=C("#FFF6E0"), width=4)
    for x, y in ((14, 14), (SS - 14, 14), (14, SS - 14), (SS - 14, SS - 14)):
        d.ellipse([x - 3, y - 3, x + 3, y + 3], fill=C("#8A7A5C"))
    return img


def _brick(rng, cols, mortar, bh=42, bw=84):
    img = grade(canvas(mortar), rng, 0.10)
    d = ImageDraw.Draw(img)
    row = 0
    y = 0
    while y < SS:
        off = -bw // 2 if row % 2 else 0
        x = off
        while x < SS:
            col = mix(rng.choice(cols), rng.choice(cols), rng.random() * .5)
            bevel(d, [x + 3, y + 3, x + bw - 3, y + bh - 3], col, r=5, w=4)
            speckles_box = [(rng.uniform(x + 8, x + bw - 8), rng.uniform(y + 8, y + bh - 8))
                            for _ in range(7)]
            for sx, sy in speckles_box:
                d.ellipse([sx - 2, sy - 2, sx + 2, sy + 2], fill=shade(col, 0.85))
            x += bw
        y += bh
        row += 1
    return img


def t_brick(rng):
    return _brick(rng, [C("#A8563F"), C("#B45F45"), C("#9C4E38"), C("#BC6A4C"), C("#8C4430")],
                  C("#C9BBA6"))


def t_roof(rng, cols=None):
    """Genteng tanah liat lengkung (barrel tile), bukan sirap datar."""
    cols = cols or [C("#A8563F"), C("#B45F45"), C("#9C4E38"), C("#BC6A4C")]
    img = canvas(C("#6E3526"))
    d = ImageDraw.Draw(img)
    rh, tw = 64, 42
    for row in range(5):
        y = row * rh - 20
        off = -tw // 2 if row % 2 else 0
        for x in range(off, SS + tw, tw):
            col = mix(rng.choice(cols), rng.choice(cols), rng.random() * .4)
            # badan genteng: gradasi lengkung kiri gelap -> tengah terang -> kanan gelap
            for i in range(tw):
                t = i / tw
                f = 0.62 + 0.55 * math.sin(math.pi * t)
                d.line([(x + i, y), (x + i, y + rh + 14)], fill=shade(col, f))
            d.arc([x + 1, y + rh - 16, x + tw - 1, y + rh + 16], 0, 180,
                  fill=shade(col, 0.55), width=6)  # bibir bawah + bayangan
            d.line([(x + 2, y), (x + 2, y + rh)], fill=shade(col, 0.5), width=3)
    speckles(d, rng, 90, [C("#7A4A38", 160), C("#557D46", 90)], 1.5, 4)
    return grade(img, rng, 0.06, octaves=(4, 8, 16))


def _paving(rng, worn=False):
    img = grade(canvas(C("#6E6A60")), rng, 0.10)  # nat
    d = ImageDraw.Draw(img)
    cells = [(0, 0), (128, 0), (0, 128), (128, 128)] if not worn else \
            [(0, 0), (128, 0), (0, 128), (128, 128)]
    for cx, cy in cells:
        col = rng.choice([C("#A8A294"), C("#9E998C"), C("#B0AA9C"), C("#98937F")])
        bevel(d, [cx + 5, cy + 5, cx + 123, cy + 123], col, r=9, w=6)
        for _ in range(26):
            x, y = rng.uniform(cx + 12, cx + 116), rng.uniform(cy + 12, cy + 116)
            r = rng.uniform(1.5, 4)
            d.ellipse([x - r, y - r, x + r, y + r],
                      fill=rng.choice([shade(col, .86), shade(col, 1.1)]))
        if rng.random() < .7:
            cracks(d, rng, 1, shade(col, .72), 2)
    # lumut/rumput di nat
    for _ in range(90 if worn else 45):
        on_v = rng.random() < .5
        x = rng.choice([0, 128, 256]) + rng.uniform(-5, 5) if on_v else rng.uniform(0, SS)
        y = rng.uniform(0, SS) if on_v else rng.choice([0, 128, 256]) + rng.uniform(-5, 5)
        r = rng.uniform(2, 6)
        wrap(lambda dx, dy, x=x, y=y, r=r:
             d.ellipse([x + dx - r, y + dy - r, x + dx + r, y + dy + r],
                       fill=rng.choice([C("#5E8F49", 200), C("#4E7F3A", 200)])))
    return img


def t_path(rng):
    return _paving(rng)


def t_water(rng):
    img = grade(canvas(C("#2E6E96")), rng, 0.14, octaves=(2, 4, 8))
    d = ImageDraw.Draw(img)
    for _ in range(26):  # riak/caustic melengkung
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        ln = rng.uniform(28, 74)
        pts = [(x + i, y + 5 * math.sin(i / 13.0)) for i in range(0, int(ln), 6)]
        col = rng.choice([C("#5E9CBC"), C("#7FB8CC"), C("#27607F")])
        wrap(lambda dx, dy, pts=pts, col=col:
             d.line([(px + dx, py + dy) for px, py in pts], fill=col, width=4))
    speckles(d, rng, 40, [C("#D8F0F4")], 1.2, 2.6)
    arr = np.asarray(img).copy()
    arr[..., 3] = 218
    return Image.fromarray(arr, "RGBA")


def t_cobble(rng):
    img = grade(canvas(C("#4E4C46")), rng, 0.08)
    d = ImageDraw.Draw(img)
    pts = [(rng.uniform(0, SS), rng.uniform(0, SS)) for _ in range(34)]
    for x, y in pts:
        r = rng.uniform(24, 40)
        col = rng.choice([C("#8D8B84"), C("#7E7C74"), C("#98968E"), C("#8A8478"), C("#767A72")])
        def stone(dx, dy, x=x, y=y, r=r, col=col):
            d.ellipse([x + dx - r, y + dy - r * .82, x + dx + r, y + dy + r * .82],
                      fill=col, outline=shade(col, .55), width=5)
            d.arc([x + dx - r + 5, y + dy - r * .82 + 5, x + dx + r - 5, y + dy + r * .82 - 5],
                  150, 330, fill=shade(col, 1.24), width=5)
            d.ellipse([x + dx - r * .4, y + dy - r * .45, x + dx + r * .1, y + dy - r * .1],
                      fill=shade(col, 1.12))
        wrap(stone)
    speckles(d, rng, 50, [C("#557D46", 170)], 2, 5)
    return img


def _plaster(rng, base, motif=None):
    img = grade(canvas(base), rng, 0.09)
    d = ImageDraw.Draw(img)
    def stains(sd):
        for _ in range(5):  # noda lembap sangat lembut
            x, y, r = rng.uniform(0, SS), rng.uniform(0, SS), rng.uniform(36, 78)
            col = shade(base, 0.90)[:3] + (34,)
            wrap(lambda dx, dy, x=x, y=y, r=r, col=col:
                 sd.ellipse([x + dx - r, y + dy - r, x + dx + r, y + dy + r], fill=col))
    img = with_overlay(img, stains)
    d = ImageDraw.Draw(img)
    if motif == "diamond":
        col = shade(base, 1.38)
        for gy in range(0, SS, 64):
            for gx in range(0, SS, 64):
                cx, cy = gx + 32, gy + 32
                d.polygon([(cx, cy - 17), (cx + 17, cy), (cx, cy + 17), (cx - 17, cy)],
                          outline=col, width=4)
                d.ellipse([cx - 3, cy - 3, cx + 3, cy + 3], fill=col)
    if motif == "panel":
        for x in (0, 128):
            d.line([(x, 0), (x, SS)], fill=shade(base, .78), width=5)
            d.line([(x + 5, 0), (x + 5, SS)], fill=shade(base, 1.14), width=3)
    cracks(d, rng, 2, shade(base, .84), 2)
    speckles(d, rng, 160, [shade(base, .94), shade(base, 1.05)], 1, 2.4)
    return img


def t_white_wall(rng):
    return _plaster(rng, C("#E9DEC6"))


def t_purple_wall(rng):
    return _plaster(rng, C("#6B4E7E"), motif="diamond")


def t_teal_wall(rng):
    return _plaster(rng, C("#2E6E6A"), motif="panel")


def t_gold(rng):
    img = canvas(C("#B98A2E"))
    d = ImageDraw.Draw(img)
    bevel(d, [4, 4, SS - 4, SS - 4], C("#D9AC44"), r=10, w=8)
    bevel(d, [34, 34, SS - 34, SS - 34], C("#E3BC55"), r=8, w=6)
    img = with_overlay(img, lambda sd: sd.polygon(
        [(0, SS), (64, SS), (SS, 84), (SS, 0), (206, 0), (0, 206)],
        fill=C("#FFF0BE", 40)))  # sheen diagonal
    d = ImageDraw.Draw(img)
    for x, y in ((20, 20), (SS - 20, 20), (20, SS - 20), (SS - 20, SS - 20)):
        d.ellipse([x - 6, y - 6, x + 6, y + 6], fill=C("#8C6A20"))
        d.ellipse([x - 3, y - 4, x + 1, y], fill=C("#F4DC96"))
    return grade(img, rng, 0.05, octaves=(4, 8))


def t_lamp(rng):
    img = canvas(C("#5A4028"))
    d = ImageDraw.Draw(img)
    # cahaya kertas hangat radial
    for r in range(120, 0, -6):
        t = 1 - r / 120
        col = mix(C("#E8A84E"), C("#FFE9B0"), t)
        d.ellipse([SS/2 - r, SS/2 - r, SS/2 + r, SS/2 + r], fill=col)
    for x in (SS/3, 2 * SS/3):  # kisi kayu
        d.line([(x, 12), (x, SS - 12)], fill=C("#6E4F30"), width=9)
    d.line([(12, SS/2), (SS - 12, SS/2)], fill=C("#6E4F30"), width=7)
    d.rectangle([0, 0, SS - 1, SS - 1], outline=C("#4E3822"), width=20)
    d.rectangle([10, 10, SS - 11, SS - 11], outline=C("#8A653C"), width=4)
    return img


def _carpet(rng, base, accent, motif="diamond"):
    img = grade(canvas(base), rng, 0.07)
    d = ImageDraw.Draw(img)
    # anyaman: garis halus dua arah
    for i in range(0, SS, 6):
        d.line([(i, 0), (i, SS)], fill=shade(base, .94), width=2)
        d.line([(0, i), (SS, i)], fill=shade(base, 1.04), width=2)
    d.rectangle([12, 12, SS - 13, SS - 13], outline=accent, width=7)
    d.rectangle([28, 28, SS - 29, SS - 29], outline=shade(accent, .8), width=4)
    cx = cy = SS / 2
    if motif == "diamond":
        for r, col in ((62, accent), (44, shade(base, 1.25)), (26, accent)):
            d.polygon([(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)],
                      outline=col, width=6)
        d.ellipse([cx - 8, cy - 8, cx + 8, cy + 8], fill=accent)
    else:  # gelombang sungai
        for row in range(4):
            y = 58 + row * 46
            pts = [(x, y + 11 * math.sin(x / 26.0 + row)) for x in range(34, SS - 33, 6)]
            d.line(pts, fill=accent, width=6)
    for gx in (44, SS - 44):
        for gy in (44, SS - 44):
            d.polygon([(gx, gy - 13), (gx + 13, gy), (gx, gy + 13), (gx - 13, gy)],
                      fill=accent)
    return img


def t_carpet_red(rng):
    return _carpet(rng, C("#9C4238"), C("#E3C98F"))


def t_carpet_purple(rng):
    return _carpet(rng, C("#5E4470"), C("#D9B96A"))


def t_carpet_teal(rng):
    return _carpet(rng, C("#27625E"), C("#E8DCC0"), motif="wave")


def t_bookshelf(rng):
    img = canvas(C("#6E4F30"))
    d = ImageDraw.Draw(img)
    cols = [C("#A8563F"), C("#2E6E6A"), C("#C99A3C"), C("#6B4E7E"), C("#557D46"),
            C("#8C5A72"), C("#3E5E7E"), C("#B47A45")]
    for shelf in range(3):
        y0 = shelf * 86
        d.rectangle([8, y0 + 6, SS - 8, y0 + 78], fill=C("#4A3420"))
        x = 16
        while x < SS - 34:
            w = rng.uniform(15, 26)
            h = rng.uniform(48, 66)
            col = rng.choice(cols)
            d.rectangle([x, y0 + 78 - h, x + w, y0 + 78], fill=col)
            d.line([(x + 3, y0 + 78 - h), (x + 3, y0 + 78)], fill=shade(col, 1.25), width=3)
            d.rectangle([x + 4, y0 + 78 - h + 9, x + w - 4, y0 + 78 - h + 17],
                        fill=C("#EFE3CC", 210))
            d.line([(x + 4, y0 + 64), (x + w - 4, y0 + 64)], fill=shade(col, .7), width=3)
            x += w + rng.uniform(2, 6)
        d.rectangle([0, y0 + 78, SS, y0 + 88], fill=C("#7D5F3E"))
        d.line([(0, y0 + 79), (SS, y0 + 79)], fill=C("#9A7A52"), width=3)
    d.rectangle([0, 0, 10, SS], fill=C("#7D5F3E"))
    d.rectangle([SS - 10, 0, SS, SS], fill=C("#7D5F3E"))
    return grade(img, rng, 0.05, octaves=(4, 8))


def t_screen(rng):
    img = canvas(C("#14242E"))
    d = ImageDraw.Draw(img)
    for i in range(1, 6):  # grid grafik
        d.line([(i * 42, 18), (i * 42, SS - 40)], fill=C("#23404E"), width=2)
        d.line([(18, i * 42), (SS - 18, i * 42)], fill=C("#23404E"), width=2)
    bars = [70, 105, 88, 140, 122, 168]
    for i, h in enumerate(bars):
        x = 30 + i * 36
        d.rectangle([x, SS - 42 - h, x + 22, SS - 42],
                    fill=C("#2E6E6A") if i % 2 else C("#3E8A84"))
    pts = [(30 + i * 36 + 11, SS - 60 - h) for i, h in enumerate(bars)]
    d.line(pts, fill=C("#E8C46A"), width=6, joint="curve")
    for x, y in pts:
        d.ellipse([x - 6, y - 6, x + 6, y + 6], fill=C("#FFE9B0"),
                  outline=C("#C99A3C"), width=3)
    d.rectangle([0, 0, SS - 1, SS - 1], outline=C("#0C161C"), width=16)
    img = with_overlay(img, lambda sd: sd.polygon(
        [(0, SS), (70, SS), (SS, 40), (SS, 0), (200, 0), (0, 200)],
        fill=C("#FFFFFF", 26)))
    return img


def _tuft(rng, flower=None):
    img = canvas((0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for i in range(46):
        x0 = SS / 2 + rng.gauss(0, 42)
        h = rng.uniform(90, 205)
        lean = rng.uniform(-46, 46)
        col = rng.choice([C("#4E7F3A"), C("#67964C"), C("#7FB45E"), C("#557D46")])
        pts = [(x0 + lean * (t ** 1.6), SS - h * t) for t in
               [j / 12 for j in range(13)]]
        d.line(pts, fill=col, width=rng.randint(5, 8))
    if flower:
        for fx, fy, r in ((SS/2, 62, 34), (SS/2 - 62, 108, 24), (SS/2 + 66, 96, 26)):
            for k in range(8):
                a = k * math.tau / 8
                px, py = fx + r * .72 * math.cos(a), fy + r * .72 * math.sin(a)
                d.ellipse([px - r * .48, py - r * .48, px + r * .48, py + r * .48],
                          fill=flower)
                d.ellipse([px - r * .3, py - r * .34, px + r * .18, py + r * .1],
                          fill=shade(flower, 1.18))
            d.ellipse([fx - r * .34, fy - r * .34, fx + r * .34, fy + r * .34],
                      fill=C("#E8B84E"))
            speckles_c = [(fx + rng.uniform(-r*.25, r*.25), fy + rng.uniform(-r*.25, r*.25))
                          for _ in range(9)]
            for sx, sy in speckles_c:
                d.ellipse([sx - 2.4, sy - 2.4, sx + 2.4, sy + 2.4], fill=C("#B47A2E"))
    return img


def t_plant(rng):
    return _tuft(rng)


def t_flower_red(rng):
    return _tuft(rng, C("#C0524A"))


def t_flower_yellow(rng):
    return _tuft(rng, C("#E8C46A"))


def t_snow(rng):
    img = grade(canvas(C("#EDF2F2")), rng, 0.05)
    d = ImageDraw.Draw(img)
    def drifts(sd):
        for _ in range(8):
            x, y, r = rng.uniform(0, SS), rng.uniform(0, SS), rng.uniform(30, 70)
            wrap(lambda dx, dy, x=x, y=y, r=r:
                 sd.ellipse([x + dx - r, y + dy - r * .6, x + dx + r, y + dy + r * .6],
                            fill=C("#C8DCE4", 66)))
    img = with_overlay(img, drifts)
    d = ImageDraw.Draw(img)
    speckles(d, rng, 90, [C("#FFFFFF"), C("#C8DCE4")], 1.2, 2.8)
    return img


def t_snow_side(rng):
    img = _dirt_body(rng)
    d = ImageDraw.Draw(img)
    pts = [(0, 0), (SS, 0)]
    for x in range(SS, -1, -8):
        pts.append((x, 52 + 14 * math.sin(x / 27.0) + rng.uniform(-6, 10)))
    d.polygon(pts, fill=C("#EDF2F2"))
    for x in range(6, SS, 18):  # tetesan salju
        y = 54 + 14 * math.sin(x / 27.0)
        d.line([(x, y), (x, y + rng.uniform(12, 34))], fill=C("#E2ECEE"), width=8)
    return img


def t_gravel(rng):
    img = grade(canvas(C("#6E675C")), rng, 0.10)
    d = ImageDraw.Draw(img)
    for _ in range(150):
        x, y = rng.uniform(0, SS), rng.uniform(0, SS)
        r = rng.uniform(7, 17)
        col = rng.choice([C("#9B948A"), C("#847E74"), C("#A99F92"), C("#7A7268"),
                          C("#96887A"), C("#6E6A62")])
        def stone(dx, dy, x=x, y=y, r=r, col=col):
            d.ellipse([x + dx - r, y + dy - r * .78, x + dx + r, y + dy + r * .78],
                      fill=col, outline=shade(col, .62), width=3)
            d.arc([x + dx - r + 3, y + dy - r * .78 + 3, x + dx + r - 3, y + dy + r * .78 - 3],
                  150, 330, fill=shade(col, 1.22), width=3)
        wrap(stone)
    speckles(d, rng, 120, [C("#5E584E"), C("#B4AA9C")], 1, 2.4)
    return img


# ----------------------------------------------------------- tile 31..63
# Baru di M9: variasi anti-tiling + material usaha/kota yang belum ada.

def t_grass_b(rng):
    return t_grass_top(rng, 1)


def t_grass_c(rng):
    return t_grass_top(rng, 2)


def t_path_b(rng):
    return _paving(rng, worn=True)


def t_dirt_path(rng):
    img = _dirt_body(rng, C("#97754F"))
    d = ImageDraw.Draw(img)
    speckles(d, rng, 60, [C("#B08E62"), C("#7E5E3E")], 2, 5)
    return img


def t_stone_bricks(rng):
    return _brick(rng, [C("#8D8B84"), C("#7E7C74"), C("#98968E"), C("#84827C")],
                  C("#5F5D58"), bh=64, bw=128)


def t_concrete(rng):
    img = grade(canvas(C("#A9A69C")), rng, 0.07)
    d = ImageDraw.Draw(img)
    d.line([(0, 2), (SS, 2)], fill=C("#BCB9AE"), width=4)
    d.line([(2, 0), (2, SS)], fill=C("#BCB9AE"), width=4)
    d.line([(0, SS - 3), (SS, SS - 3)], fill=C("#8A877E"), width=5)
    d.line([(SS - 3, 0), (SS - 3, SS)], fill=C("#8A877E"), width=5)
    for x, y in ((26, 26), (SS - 26, 26), (26, SS - 26), (SS - 26, SS - 26)):
        d.ellipse([x - 5, y - 5, x + 5, y + 5], fill=C("#7E7B72"))  # lubang bekisting
    cracks(d, rng, 3, C("#8A877E", 170), 2)
    speckles(d, rng, 200, [C("#98958B"), C("#B8B5AB")], 1, 2.4)
    return img


def _asphalt(rng, line=False):
    img = grade(canvas(C("#4A4A4E")), rng, 0.09)
    d = ImageDraw.Draw(img)
    speckles(d, rng, 520, [C("#5C5C60"), C("#3C3C40"), C("#6E6A62"), C("#8A8578")], 1, 2.6)
    cracks(d, rng, 3, C("#333338", 200), 3)
    if line:  # marka tengah jalan (sengaja tidak seamless vertikal)
        d.rectangle([SS/2 - 11, 18, SS/2 + 11, SS - 18], fill=C("#E8D98A"))
        d.rectangle([SS/2 - 11, 18, SS/2 - 5, SS - 18], fill=C("#F4E8AC"))
        speckles(d, rng, 60, [C("#4A4A4E", 160)], 1, 3)
    return img


def t_asphalt(rng):
    return _asphalt(rng)


def t_road_line(rng):
    return _asphalt(rng, line=True)


def t_metal(rng):
    img = canvas(C("#8E9AA0"))
    d = ImageDraw.Draw(img)
    for x in range(0, SS, 32):  # seng gelombang
        for i in range(32):
            f = 0.66 + 0.5 * math.sin(math.pi * i / 32)
            d.line([(x + i, 0), (x + i, SS)], fill=shade(C("#93A3AA"), f))
        d.line([(x + 1, 0), (x + 1, SS)], fill=C("#5E6E74"), width=3)
    for y in (28, SS - 28):
        for x in range(16, SS, 64):
            d.ellipse([x - 5, y - 5, x + 5, y + 5], fill=C("#5E6E74"))
            d.ellipse([x - 2, y - 3, x + 1, y], fill=C("#C4D2D8"))
    speckles(d, rng, 46, [C("#A87A52", 130), C("#7E8E94", 150)], 1.5, 5)  # karat tipis
    return grade(img, rng, 0.05, octaves=(4, 8, 16))


def _awning(rng, stripe):
    img = canvas(C("#EFE3CC"))
    d = ImageDraw.Draw(img)
    for i, x in enumerate(range(0, SS, 32)):
        col = stripe if i % 2 == 0 else C("#EFE3CC")
        d.rectangle([x, 0, x + 32, SS], fill=col)
        d.line([(x + 3, 0), (x + 3, SS)], fill=shade(col, 1.14), width=5)
        d.line([(x + 29, 0), (x + 29, SS)], fill=shade(col, .78), width=6)
    img = with_overlay(img, lambda wd: [wd.line([(0, i), (SS, i)],
                        fill=C("#000000", 16), width=2) for i in range(0, SS, 5)])
    d = ImageDraw.Draw(img)
    # gelombang lipatan kain
    arr = np.asarray(img).astype(np.float64)
    xs = np.arange(SS)
    f = 1 + 0.07 * np.sin(xs / SS * math.tau * 2)
    arr[..., :3] *= f[None, :, None]
    return grade(Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA"),
                 rng, 0.04, octaves=(4, 8))


def t_awning_red(rng):
    return _awning(rng, C("#B44A3E"))


def t_awning_teal(rng):
    return _awning(rng, C("#2E6E6A"))


def t_awning_mustard(rng):
    return _awning(rng, C("#D9A441"))


def t_wood_dark(rng):
    return _planks(rng, [C("#6E4F30"), C("#64482C"), C("#775636"), C("#5A4028")])


def t_bamboo(rng):
    img = canvas(C("#8A7A4E"))
    d = ImageDraw.Draw(img)
    x = 0
    while x < SS:
        w = rng.uniform(30, 42)
        col = rng.choice([C("#C2B078"), C("#B4A468"), C("#CBB982")])
        for i in range(int(w)):
            f = 0.72 + 0.42 * math.sin(math.pi * i / w)
            d.line([(x + i, 0), (x + i, SS)], fill=shade(col, f))
        y = rng.uniform(40, 120)
        for yy in (y, y + 128):  # ruas bambu
            d.line([(x, yy), (x + w, yy)], fill=shade(col, .62), width=7)
            d.line([(x, yy + 6), (x + w, yy + 6)], fill=shade(col, 1.16), width=4)
        x += w
    return grade(img, rng, 0.05, octaves=(4, 8, 16))


def t_terracotta_floor(rng):
    img = grade(canvas(C("#8C6A52")), rng, 0.08)
    d = ImageDraw.Draw(img)
    for cy in (0, 128):
        for cx in (0, 128):
            col = rng.choice([C("#B4714E"), C("#A86644"), C("#BC7A54")])
            bevel(d, [cx + 4, cy + 4, cx + 124, cy + 124], col, r=6, w=5)
            cxm, cym = cx + 64, cy + 64
            d.polygon([(cxm, cym - 30), (cxm + 30, cym), (cxm, cym + 30), (cxm - 30, cym)],
                      outline=shade(col, .74), width=5)
            d.ellipse([cxm - 6, cym - 6, cxm + 6, cym + 6], fill=shade(col, 1.16))
    speckles(d, rng, 140, [C("#9C5E3E"), C("#C88A62")], 1.2, 3)
    return img


def t_ceramic_teal(rng):
    img = canvas(C("#D8D2C0"))
    d = ImageDraw.Draw(img)
    for cy in range(0, SS, 64):
        for cx in range(0, SS, 64):
            col = rng.choice([C("#2E6E6A"), C("#357A74"), C("#27625E")])
            bevel(d, [cx + 3, cy + 3, cx + 61, cy + 61], col, r=5, w=4, hi=1.3)
            mx, my = cx + 32, cy + 32
            d.polygon([(mx, my - 15), (mx + 15, my), (mx, my + 15), (mx - 15, my)],
                      outline=C("#E8DCC0", 220), width=4)
            d.ellipse([mx - 3.5, my - 3.5, mx + 3.5, my + 3.5], fill=C("#E8C46A"))
    return grade(img, rng, 0.04, octaves=(4, 8))


def t_door(rng):
    img = _planks(rng, [C("#7D5A38"), C("#755232"), C("#86623C")], rows=4, vertical=True)
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, SS - 1, SS - 1], outline=C("#4E3822"), width=16)
    for y in (52, SS - 52):  # engsel besi
        d.rectangle([8, y - 10, 74, y + 10], fill=C("#3E3A36"))
        for x in (22, 46, 66):
            d.ellipse([x - 4, y - 4, x + 4, y + 4], fill=C("#8A8578"))
    d.ellipse([SS - 52, SS/2 - 17, SS - 18, SS/2 + 17], outline=C("#C99A3C"), width=8)
    d.ellipse([SS - 42, SS/2 - 27, SS - 28, SS/2 - 13], fill=C("#8C6A20"))
    # jendela kecil atas
    d.rectangle([78, 34, SS - 78, 96], fill=C("#9CC4CC", 200), outline=C("#4E3822"), width=9)
    d.line([(SS/2, 34), (SS/2, 96)], fill=C("#4E3822"), width=7)
    return img


def t_window(rng):
    img = canvas(C("#A8CCD4", 190))
    d = ImageDraw.Draw(img)
    for y in range(0, SS, 4):  # gradasi langit di kaca
        d.line([(0, y), (SS, y)], fill=mix(C("#C4E2E8", 200), C("#7FB0C0", 200), y / SS))
    d.polygon([(0, SS), (80, SS), (SS, 50), (SS, 0), (185, 0), (0, 185)],
              fill=C("#FFFFFF", 74))
    frame = C("#5A4028")
    d.rectangle([0, 0, SS - 1, SS - 1], outline=frame, width=22)
    d.line([(SS/2, 0), (SS/2, SS)], fill=frame, width=13)
    d.line([(0, SS/2), (SS, SS/2)], fill=frame, width=13)
    d.rectangle([11, 11, SS - 12, SS - 12], outline=C("#8A653C"), width=4)
    d.rectangle([0, SS - 16, SS, SS], fill=C("#6E4F30"))  # ambang
    return img


def t_crate(rng):
    img = _planks(rng, [C("#B08658"), C("#A67E52"), C("#BC9663")], rows=3)
    d = ImageDraw.Draw(img)
    d.rectangle([6, 6, SS - 7, SS - 7], outline=C("#6E4F30"), width=22)
    d.line([(17, 17), (SS - 17, SS - 17)], fill=C("#7D5A38"), width=24)
    d.line([(SS - 17, 17), (17, SS - 17)], fill=C("#86623C"), width=24)
    d.line([(17, 10), (SS - 17, SS - 24)], fill=C("#A67E52"), width=5)
    for x, y in ((20, 20), (SS - 20, 20), (20, SS - 20), (SS - 20, SS - 20), (SS/2, SS/2)):
        d.ellipse([x - 5, y - 5, x + 5, y + 5], fill=C("#5A4A3A"))
    # stempel motif generik (bukan logo): lingkaran + daun
    d.ellipse([SS/2 - 30, SS/2 - 30, SS/2 + 30, SS/2 + 30],
              outline=C("#6E4F30", 190), width=5)
    return img


def t_barrel_side(rng):
    img = _planks(rng, [C("#8A653C"), C("#7D5A38"), C("#93703F")], rows=5, vertical=True)
    d = ImageDraw.Draw(img)
    arr = np.asarray(img).astype(np.float64)  # lengkung tong: tepi lebih gelap
    xs = np.arange(SS)
    f = 0.62 + 0.45 * np.sin(np.pi * xs / SS)
    arr[..., :3] *= f[None, :, None]
    img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA")
    d = ImageDraw.Draw(img)
    for y in (34, SS / 2, SS - 34):  # gelang besi
        d.rectangle([0, y - 11, SS, y + 11], fill=C("#3E3A36"))
        d.line([(0, y - 8), (SS, y - 8)], fill=C("#6E6A62"), width=4)
        for x in range(24, SS, 52):
            d.ellipse([x - 4, y - 4, x + 4, y + 4], fill=C("#9A948A"))
    return img


def t_barrel_top(rng):
    img = _planks(rng, [C("#9C7448"), C("#93703F"), C("#A67E52")], rows=4)
    d = ImageDraw.Draw(img)
    d.ellipse([4, 4, SS - 5, SS - 5], outline=C("#3E3A36"), width=16)
    d.ellipse([16, 16, SS - 17, SS - 17], outline=C("#6E4F30"), width=6)
    return img


def t_sign(rng):
    img = _planks(rng, [C("#8A653C"), C("#7D5A38")], rows=3)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([18, 30, SS - 19, SS - 31], 12, fill=C("#EFE3CC"))
    d.rounded_rectangle([18, 30, SS - 19, SS - 31], 12, outline=C("#6E4F30"), width=7)
    d.rounded_rectangle([32, 44, SS - 33, SS - 45], 8, outline=C("#C99A3C"), width=4)
    for x in (34, SS - 34):
        d.ellipse([x - 5, 44, x + 5, 54], fill=C("#5A4A3A"))
    return img  # kosong: teks nama toko digambar engine di atasnya


def t_banner(rng):
    img = grade(canvas(C("#5E4470")), rng, 0.06)
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, SS, 20], fill=C("#4A3560"))
    for x in range(16, SS, 32):
        d.ellipse([x - 5, 5, x + 5, 15], fill=C("#C99A3C"))
    cx = SS / 2
    for r, col in ((58, C("#E8C46A")), (42, C("#EFE3CC")), (26, C("#E8C46A"))):
        d.polygon([(cx, 128 - r), (cx + r, 128), (cx, 128 + r), (cx - r, 128)],
                  outline=col, width=6)
    d.ellipse([cx - 9, 119, cx + 9, 137], fill=C("#E8C46A"))
    img = with_overlay(img, lambda wd: [wd.line([(i, 20), (i, SS)],
                        fill=C("#000000", 18), width=2) for i in range(0, SS, 5)])
    d = ImageDraw.Draw(img)
    # rumbai bawah
    for x in range(0, SS, 16):
        d.polygon([(x, SS - 26), (x + 16, SS - 26), (x + 8, SS)], fill=C("#4A3560"))
    return img


def t_lantern_paper(rng):
    img = canvas(C("#8C4430"))
    d = ImageDraw.Draw(img)
    for r in range(118, 0, -6):
        col = mix(C("#D98A4E"), C("#FFEDBE"), 1 - r / 118)
        d.ellipse([SS/2 - r, SS/2 - r * 1.04, SS/2 + r, SS/2 + r * 1.04], fill=col)
    for k in range(-3, 4):  # rusuk lampion
        x = SS / 2 + k * 30
        pts = [(SS/2 + (x - SS/2) * math.sin(math.pi * t / SS) ** .6, t)
               for t in range(14, SS - 13, 8)]
        d.line(pts, fill=C("#B45F45", 170), width=4)
    d.rectangle([SS/2 - 34, 0, SS/2 + 34, 20], fill=C("#6E3526"))
    d.rectangle([SS/2 - 34, SS - 20, SS/2 + 34, SS], fill=C("#6E3526"))
    cx = SS / 2  # motif matahari generik
    d.ellipse([cx - 17, 111, cx + 17, 145], fill=C("#B44A3E"))
    for k in range(8):
        a = k * math.tau / 8
        d.line([(cx + 24 * math.cos(a), 128 + 24 * math.sin(a)),
                (cx + 34 * math.cos(a), 128 + 34 * math.sin(a))],
               fill=C("#B44A3E"), width=6)
    return img


def t_palm_leaves(rng):
    return t_leaves(rng, palm=True)


def t_sandstone(rng):
    img = _brick(rng, [C("#D8C49A"), C("#CFB98C"), C("#E2CFA6")], C("#B8A078"),
                 bh=64, bw=128)
    d = ImageDraw.Draw(img)
    speckles(d, rng, 180, [C("#B8A078"), C("#EFE0B8")], 1.2, 3)
    return img


def t_marble(rng):
    img = grade(canvas(C("#EDE8DC")), rng, 0.05)
    d = ImageDraw.Draw(img)
    for _ in range(9):  # urat marmer
        x, y = rng.uniform(0, SS), 0
        pts = []
        while y < SS:
            pts.append((x, y))
            x += rng.uniform(-26, 26)
            y += rng.uniform(18, 40)
        wrap(lambda dx, dy, pts=pts:
             d.line([(px + dx, py + dy) for px, py in pts],
                    fill=rng.choice([C("#B8B2A2", 170), C("#C9A86A", 130)]), width=3))
    d.rectangle([0, 0, SS - 1, SS - 1], outline=C("#CFC8B4"), width=5)
    return img


def t_wall_trim(rng):
    img = _plaster(rng, C("#E9DEC6"))
    d = ImageDraw.Draw(img)
    d.rectangle([0, SS - 58, SS, SS], fill=C("#2E6E6A"))  # lis bawah teal
    d.line([(0, SS - 58), (SS, SS - 58)], fill=C("#C99A3C"), width=6)
    d.line([(0, SS - 48), (SS, SS - 48)], fill=C("#4E9791"), width=4)
    return img


def t_wall_sage(rng):
    return _plaster(rng, C("#8FA87E"), motif="panel")


def t_roof_teal(rng):
    return t_roof(rng, [C("#2E6E6A"), C("#357A74"), C("#27625E"), C("#3E8A84")])


def t_thatch(rng):
    """Atap rumbia/nipah: serat vertikal berlapis (khas Kalimantan)."""
    img = canvas(C("#7A6538"))
    d = ImageDraw.Draw(img)
    for row in range(4):
        y0 = row * 64
        for _ in range(240):
            x = rng.uniform(0, SS)
            ln = rng.uniform(46, 78)
            col = rng.choice([C("#A68C4E"), C("#96804A"), C("#B89C5E"),
                              C("#7E6A3E"), C("#C2A86A")])
            d.line([(x, y0 + rng.uniform(-6, 10)),
                    (x + rng.uniform(-7, 7), y0 + ln)], fill=col, width=4)
        d.line([(0, y0 + 62), (SS, y0 + 62)], fill=C("#5E4E2C", 200), width=7)
    return grade(img, rng, 0.07, octaves=(4, 8, 16))


def t_overlay_moss(rng):
    """Overlay alpha: lumut + retak untuk decal dinding/jalan (opsional)."""
    img = canvas((0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for _ in range(60):
        x, y = rng.uniform(0, SS), rng.uniform(SS * .35, SS)
        r = rng.uniform(8, 30)
        col = rng.choice([C("#557D46", 150), C("#4E7F3A", 130), C("#6FA855", 110)])
        wrap(lambda dx, dy, x=x, y=y, r=r, col=col:
             d.ellipse([x + dx - r, y + dy - r * .7, x + dx + r, y + dy + r * .7], fill=col))
    cracks(d, rng, 6, C("#3A3630", 170), 3)
    return img


TILES = [
    (0, "grass_top", "Rumput atas", t_grass_top),
    (1, "grass_side", "Sisi rumput/tanah", t_grass_side),
    (2, "dirt", "Tanah", t_dirt),
    (3, "stone", "Batu alam", t_stone),
    (4, "sand", "Pasir", t_sand),
    (5, "log_side", "Kulit kayu", t_log_side),
    (6, "log_top", "Ujung kayu", t_log_top),
    (7, "leaves", "Daun pohon", t_leaves),
    (8, "planks", "Papan kayu", t_planks),
    (9, "glass", "Kaca", t_glass),
    (10, "brick", "Bata merah", t_brick),
    (11, "roof_clay", "Genteng tanah liat", t_roof),
    (12, "paving", "Paving plaza", t_path),
    (13, "water", "Air sungai/kolam", t_water),
    (14, "cobble", "Batu bulat", t_cobble),
    (15, "wall_cream", "Dinding plester krem", t_white_wall),
    (16, "wall_plum", "Dinding plum motif", t_purple_wall),
    (17, "wall_teal", "Dinding teal panel", t_teal_wall),
    (18, "gold_block", "Blok emas/kuningan", t_gold),
    (19, "lamp", "Lampu kisi kayu", t_lamp),
    (20, "carpet_red", "Karpet merah", t_carpet_red),
    (21, "carpet_plum", "Karpet plum", t_carpet_purple),
    (22, "carpet_teal", "Karpet teal gelombang", t_carpet_teal),
    (23, "bookshelf", "Rak buku", t_bookshelf),
    (24, "screen", "Layar grafik usaha", t_screen),
    (25, "plant", "Rumpun rumput", t_plant),
    (26, "flower_red", "Bunga merah", t_flower_red),
    (27, "flower_yellow", "Bunga kuning", t_flower_yellow),
    (28, "snow", "Salju", t_snow),
    (29, "snow_side", "Sisi salju", t_snow_side),
    (30, "gravel", "Kerikil", t_gravel),
    (31, "grass_top_b", "Rumput variasi B", t_grass_b),
    (32, "grass_top_c", "Rumput berbunga C", t_grass_c),
    (33, "paving_b", "Paving aus berlumut B", t_path_b),
    (34, "dirt_path", "Jalan tanah padat", t_dirt_path),
    (35, "stone_bricks", "Bata batu", t_stone_bricks),
    (36, "concrete", "Beton", t_concrete),
    (37, "asphalt", "Aspal", t_asphalt),
    (38, "road_line", "Aspal marka jalan", t_road_line),
    (39, "metal_corrugated", "Seng gelombang", t_metal),
    (40, "awning_red", "Kain lapak merah-krem", t_awning_red),
    (41, "awning_teal", "Kain lapak teal-krem", t_awning_teal),
    (42, "awning_mustard", "Kain lapak mustard-krem", t_awning_mustard),
    (43, "planks_dark", "Papan kayu gelap", t_wood_dark),
    (44, "bamboo", "Bambu", t_bamboo),
    (45, "terracotta_floor", "Lantai terakota", t_terracotta_floor),
    (46, "ceramic_teal", "Keramik teal motif", t_ceramic_teal),
    (47, "door", "Pintu kayu", t_door),
    (48, "window", "Jendela kayu-kaca", t_window),
    (49, "crate", "Peti kayu", t_crate),
    (50, "barrel_side", "Tong sisi", t_barrel_side),
    (51, "barrel_top", "Tong atas", t_barrel_top),
    (52, "sign_blank", "Papan nama kosong", t_sign),
    (53, "banner_plum", "Spanduk plum", t_banner),
    (54, "lantern_paper", "Lampion kertas", t_lantern_paper),
    (55, "palm_leaves", "Daun palem", t_palm_leaves),
    (56, "sandstone", "Batu pasir", t_sandstone),
    (57, "marble", "Marmer krem", t_marble),
    (58, "wall_cream_trim", "Dinding krem lis teal", t_wall_trim),
    (59, "wall_sage", "Dinding sage", t_wall_sage),
    (60, "roof_teal", "Genteng glasir teal", t_roof_teal),
    (61, "thatch", "Atap rumbia", t_thatch),
    (62, "overlay_moss_cracks", "Overlay lumut+retak (alpha)", t_overlay_moss),
    (63, "grass_side_b", "Sisi rumput variasi B", t_grass_side),
]


# ------------------------------------------------------------------- UI
ICON = 512  # supersample, final 128


def _icon_canvas():
    return Image.new("RGBA", (ICON, ICON), (0, 0, 0, 0))


def _icon_finish(img):
    return img.resize((128, 128), Image.LANCZOS)


def _badge(d, fill):
    d.rounded_rectangle([36, 36, ICON - 36, ICON - 36], 96, fill=fill,
                        outline=C("#2A2233"), width=14)
    d.rounded_rectangle([58, 58, ICON - 58, ICON - 58], 78,
                        outline=mix(fill, C("#FFFFFF"), .35), width=8)


def icon_koin(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.ellipse([86, 86, 426, 426], fill=C("#D9AC44"), outline=C("#8C6A20"), width=18)
    d.ellipse([126, 126, 386, 386], outline=C("#F4DC96"), width=14)
    d.polygon([(256, 168), (282, 232), (350, 236), (298, 278), (316, 344),
               (256, 306), (196, 344), (214, 278), (162, 236), (230, 232)],
              fill=C("#FFF0BE"), outline=C("#B98A2E"), width=8)
    return img


def icon_tas(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.arc([156, 66, 356, 266], 180, 360, fill=C("#6E4F30"), width=34)
    d.rounded_rectangle([96, 176, 416, 446], 36, fill=C("#B44A3E"),
                        outline=C("#2A2233"), width=14)
    d.rectangle([96, 176, 416, 248], fill=C("#EFE3CC"))
    d.ellipse([226, 286, 286, 346], fill=C("#E8C46A"), outline=C("#8C6A20"), width=8)
    return img


def icon_grafik(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    _badge(d, C("#1E4F4C"))
    for i, h in enumerate((110, 170, 140, 230)):
        x = 116 + i * 76
        d.rounded_rectangle([x, 396 - h, x + 52, 396], 12,
                            fill=C("#4E9791") if i % 2 else C("#E8C46A"))
    d.line([(104, 330), (196, 262), (272, 296), (404, 150)], fill=C("#FFE9B0"),
           width=20, joint="curve")
    d.polygon([(404, 150), (356, 156), (392, 198)], fill=C("#FFE9B0"))
    return img


def icon_misi(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.rounded_rectangle([116, 76, 396, 436], 28, fill=C("#EFE3CC"),
                        outline=C("#2A2233"), width=14)
    d.ellipse([86, 56, 176, 116], fill=C("#D9C49A"), outline=C("#2A2233"), width=10)
    d.ellipse([336, 396, 426, 456], fill=C("#D9C49A"), outline=C("#2A2233"), width=10)
    for i, w in enumerate((190, 150, 175)):
        y = 156 + i * 58
        d.rounded_rectangle([156, y, 156 + w, y + 26], 13, fill=C("#8A7A5C"))
    d.ellipse([300, 300, 386, 386], fill=C("#B44A3E"), outline=C("#7E2E26"), width=8)
    d.polygon([(343, 318), (354, 338), (376, 340), (360, 354), (366, 376),
               (343, 363), (320, 376), (326, 354), (310, 340), (332, 338)],
              fill=C("#FFE9B0"))
    return img


def icon_pin(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.pieslice([116, 56, 396, 336], 0, 360, fill=C("#B44A3E"), outline=C("#2A2233"), width=14)
    d.polygon([(176, 268), (336, 268), (256, 456)], fill=C("#B44A3E"))
    d.line([(176, 268), (256, 456), (336, 268)], fill=C("#2A2233"), width=12)
    d.ellipse([186, 126, 326, 266], fill=C("#EFE3CC"))
    d.ellipse([226, 166, 286, 226], fill=C("#2E6E6A"))
    return img


def icon_kompas(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.ellipse([66, 66, 446, 446], fill=C("#EFE3CC"), outline=C("#2A2233"), width=16)
    d.ellipse([96, 96, 416, 416], outline=C("#C99A3C"), width=10)
    d.polygon([(256, 116), (296, 256), (256, 396), (216, 256)], fill=C("#B44A3E"))
    d.polygon([(116, 256), (256, 216), (396, 256), (256, 296)], fill=C("#2E6E6A"))
    d.ellipse([226, 226, 286, 286], fill=C("#D9AC44"), outline=C("#8C6A20"), width=8)
    return img


def icon_ransel(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.rounded_rectangle([196, 56, 316, 126], 30, outline=C("#4A3560"), width=26)
    d.rounded_rectangle([116, 116, 396, 446], 70, fill=C("#2E6E6A"),
                        outline=C("#2A2233"), width=14)
    d.rounded_rectangle([166, 256, 346, 416], 40, fill=C("#4E9791"),
                        outline=C("#1E4F4C"), width=10)
    d.rectangle([116, 196, 396, 240], fill=C("#D9A441"))
    d.rounded_rectangle([226, 196, 286, 240], 10, outline=C("#8C6A20"), width=10)
    return img


def icon_rumah(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.polygon([(66, 246), (256, 86), (446, 246)], fill=C("#B45F45"),
              outline=C("#2A2233"), width=14)
    d.rectangle([116, 236, 396, 436], fill=C("#EFE3CC"), outline=C("#2A2233"), width=14)
    d.rounded_rectangle([216, 306, 296, 436], 14, fill=C("#6E4F30"))
    d.ellipse([272, 366, 288, 382], fill=C("#E8C46A"))
    d.rectangle([146, 276, 196, 326], fill=C("#7FB0C0"), outline=C("#2A2233"), width=8)
    d.rectangle([316, 276, 366, 326], fill=C("#7FB0C0"), outline=C("#2A2233"), width=8)
    return img


def icon_gigi(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    cx = cy = 256
    for k in range(8):
        a = k * math.tau / 8
        x, y = cx + 148 * math.cos(a), cy + 148 * math.sin(a)
        d.rounded_rectangle([x - 42, y - 42, x + 42, y + 42], 18, fill=C("#8D8B84"),
                            outline=C("#2A2233"), width=10)
    d.ellipse([116, 116, 396, 396], fill=C("#A9A69C"), outline=C("#2A2233"), width=14)
    d.ellipse([196, 196, 316, 316], fill=C("#EFE3CC"), outline=C("#2A2233"), width=12)
    return img


def icon_suara(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    _badge(d, C("#4A3560"))
    d.polygon([(116, 216), (186, 216), (286, 136), (286, 376), (186, 296), (116, 296)],
              fill=C("#EFE3CC"))
    for r in (70, 116):
        d.arc([256 - r, 256 - r, 256 + r + 60, 256 + r], -55, 55,
              fill=C("#E8C46A"), width=22)
    return img


def icon_kamera(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.rounded_rectangle([66, 156, 446, 406], 44, fill=C("#2A2233"))
    d.rounded_rectangle([186, 106, 326, 176], 24, fill=C("#2A2233"))
    d.ellipse([176, 196, 336, 366], fill=C("#4E9791"), outline=C("#EFE3CC"), width=14)
    d.ellipse([216, 236, 296, 326], fill=C("#1E4F4C"))
    d.ellipse([236, 248, 272, 284], fill=C("#BFE0E4"))
    d.ellipse([376, 196, 406, 226], fill=C("#E8C46A"))
    return img


def icon_lompat(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    _badge(d, C("#4A7A3C"))
    d.polygon([(256, 106), (386, 256), (306, 256), (306, 396), (206, 396),
               (206, 256), (126, 256)], fill=C("#EFE3CC"), outline=C("#2A2233"), width=10)
    return img


def icon_interaksi(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.rounded_rectangle([76, 96, 436, 356], 56, fill=C("#EFE3CC"),
                        outline=C("#2A2233"), width=14)
    d.polygon([(156, 346), (256, 346), (176, 446)], fill=C("#EFE3CC"))
    d.line([(156, 346), (176, 446), (256, 346)], fill=C("#2A2233"), width=12)
    for x in (166, 256, 346):
        d.ellipse([x - 26, 200, x + 26, 252], fill=C("#2E6E6A"))
    return img


def icon_lencana(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.polygon([(196, 286), (256, 436), (316, 286), (366, 286), (306, 456),
               (256, 406), (206, 456), (146, 286)], fill=C("#B44A3E"),
              outline=C("#2A2233"), width=10)
    d.ellipse([96, 66, 416, 386], fill=C("#D9AC44"), outline=C("#8C6A20"), width=16)
    d.polygon([(256, 126), (292, 206), (378, 212), (312, 268), (332, 352),
               (256, 304), (180, 352), (200, 268), (134, 212), (220, 206)],
              fill=C("#FFF0BE"), outline=C("#B98A2E"), width=8)
    return img


def icon_buku(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.rounded_rectangle([106, 76, 406, 436], 24, fill=C("#2E6E6A"),
                        outline=C("#2A2233"), width=14)
    d.rectangle([106, 76, 156, 436], fill=C("#1E4F4C"))
    d.rounded_rectangle([186, 136, 356, 296], 16, outline=C("#E8C46A"), width=10)
    d.polygon([(271, 166), (286, 206), (328, 208), (296, 234), (306, 276),
               (271, 250), (236, 276), (246, 234), (214, 208), (256, 206)],
              fill=C("#E8C46A"))
    d.rounded_rectangle([196, 336, 346, 362], 13, fill=C("#EFE3CC"))
    return img


def icon_palu(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    _badge(d, C("#8C5A38"))
    d.line([(166, 386), (316, 236)], fill=C("#6E4F30"), width=52)
    d.line([(166, 386), (316, 236)], fill=C("#9A7448"), width=34)
    d.rounded_rectangle([236, 116, 426, 226], 26, fill=C("#A9A69C"),
                        outline=C("#2A2233"), width=12)
    d.rectangle([236, 116, 286, 226], fill=C("#8D8B84"))
    return img


def icon_daun(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    d.polygon([(126, 386), (146, 186), (256, 96), (406, 86), (396, 256),
               (306, 376), (186, 406)], fill=C("#5E9448"), outline=C("#2A4A26"), width=12)
    d.line([(146, 386), (366, 126)], fill=C("#E8F0D0"), width=14)
    for t in (0.3, 0.5, 0.7):
        x, y = 146 + 220 * t, 386 - 260 * t
        d.line([(x, y), (x + 66, y - 8)], fill=C("#7FB45E"), width=10)
        d.line([(x, y), (x - 8, y - 66)], fill=C("#7FB45E"), width=10)
    return img


def icon_matahari(rng):
    img = _icon_canvas(); d = ImageDraw.Draw(img)
    for k in range(12):
        a = k * math.tau / 12
        x1, y1 = 256 + 150 * math.cos(a), 256 + 150 * math.sin(a)
        x2, y2 = 256 + 206 * math.cos(a), 256 + 206 * math.sin(a)
        d.line([(x1, y1), (x2, y2)], fill=C("#D9A441"), width=30)
    d.ellipse([126, 126, 386, 386], fill=C("#E8C46A"), outline=C("#B98A2E"), width=14)
    d.ellipse([196, 226, 226, 262], fill=C("#8C6A20"))
    d.ellipse([286, 226, 316, 262], fill=C("#8C6A20"))
    d.arc([196, 246, 316, 336], 15, 165, fill=C("#8C6A20"), width=14)
    return img


ICONS = [
    ("koin", icon_koin), ("tas_belanja", icon_tas), ("grafik_usaha", icon_grafik),
    ("misi", icon_misi), ("pin_peta", icon_pin), ("kompas", icon_kompas),
    ("ransel", icon_ransel), ("rumah_toko", icon_rumah), ("pengaturan", icon_gigi),
    ("suara", icon_suara), ("kamera", icon_kamera), ("lompat", icon_lompat),
    ("interaksi", icon_interaksi), ("lencana", icon_lencana), ("buku", icon_buku),
    ("palu_bangun", icon_palu), ("daun", icon_daun), ("matahari", icon_matahari),
]


def ui_panel(rng):
    """Sumber 9-slice panel: sudut membulat, gradasi plum gelap, lis emas."""
    img = Image.new("RGBA", (384, 384), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for y in range(384):
        col = mix(C("#2E2440", 242), C("#1E1830", 242), y / 384)
        d.line([(0, y), (384, y)], fill=col)
    mask = Image.new("L", (384, 384), 0)
    ImageDraw.Draw(mask).rounded_rectangle([2, 2, 381, 381], 36, fill=255)
    img.putalpha(mask)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([2, 2, 381, 381], 36, outline=C("#C99A3C"), width=6)
    d.rounded_rectangle([14, 14, 369, 369], 28, outline=C("#6B4E7E", 200), width=3)
    d.line([(40, 8), (344, 8)], fill=C("#E8C46A"), width=4)
    return img


def ui_button(rng, base):
    img = Image.new("RGBA", (384, 128), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for y in range(128):
        col = mix(shade(base, 1.18), shade(base, 0.78), y / 128)
        d.line([(0, y), (384, y)], fill=col)
    mask = Image.new("L", (384, 128), 0)
    ImageDraw.Draw(mask).rounded_rectangle([2, 2, 381, 125], 30, fill=255)
    img.putalpha(mask)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([2, 2, 381, 125], 30, outline=shade(base, 0.55), width=6)
    img = with_overlay(img, lambda hd: hd.rounded_rectangle([12, 10, 371, 62], 24, fill=C("#FFFFFF", 42)))
    return img


def ui_joystick_base(rng):
    img = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.ellipse([36, 36, 476, 476], fill=C("#1E1830", 150), outline=C("#EFE3CC", 220), width=12)
    d.ellipse([96, 96, 416, 416], outline=C("#6B4E7E", 190), width=8)
    for k in range(4):
        a = k * math.tau / 4 - math.pi / 2
        x, y = 256 + 176 * math.cos(a), 256 + 176 * math.sin(a)
        d.polygon([(x + 26 * math.cos(a), y + 26 * math.sin(a)),
                   (x + 20 * math.cos(a + 2.5), y + 20 * math.sin(a + 2.5)),
                   (x + 20 * math.cos(a - 2.5), y + 20 * math.sin(a - 2.5))],
                  fill=C("#E8C46A", 230))
    return img.resize((256, 256), Image.LANCZOS)


def ui_joystick_knob(rng):
    img = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for r in range(210, 0, -8):
        col = mix(C("#4A7A3C"), C("#7FB45E"), 1 - r / 210)
        d.ellipse([256 - r, 256 - r, 256 + r, 256 + r], fill=col)
    d.ellipse([46, 46, 466, 466], outline=C("#2A4A26"), width=14)
    d.ellipse([126, 96, 300, 220], fill=mix(C("#7FB45E"), C("#FFFFFF"), .38))
    return img.resize((256, 256), Image.LANCZOS)


def sky_gradient(rng):
    img = Image.new("RGBA", (64, 512))
    d = ImageDraw.Draw(img)
    stops = [(0.0, C("#5FA8C4")), (0.45, C("#93C4D8")), (0.75, C("#CFE4DC")),
             (1.0, C("#F2E4C2"))]
    for y in range(512):
        t = y / 512
        for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
            if t0 <= t <= t1:
                d.line([(0, y), (64, y)], fill=mix(c0, c1, (t - t0) / (t1 - t0)))
                break
    return img


def cloud_sprite(rng):
    img = Image.new("RGBA", (512, 256), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for _ in range(26):
        x = rng.gauss(256, 110)
        y = rng.gauss(140, 34)
        r = rng.uniform(38, 84)
        d.ellipse([x - r, y - r * .55, x + r, y + r * .55], fill=C("#FFFFFF", 235))
    img = img.filter(ImageFilter.GaussianBlur(6))
    img = with_overlay(img, lambda sd: sd.ellipse(
        [90, 150, 422, 216], fill=C("#B8CCD8", 70)))  # bayangan bawah awan
    return img


def sun_sprite(rng):
    img = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for r in range(250, 90, -6):
        a = int(120 * (1 - (r - 90) / 160) ** 2)
        d.ellipse([256 - r, 256 - r, 256 + r, 256 + r], fill=C("#FFE9B0", a))
    d.ellipse([146, 146, 366, 366], fill=C("#FFF3C8"))
    d.ellipse([166, 166, 346, 346], fill=C("#FFE9A8"))
    return img


# ------------------------------------------------------------- karakter
# Wajah + torso 128px untuk ditempel sebagai decal bidang depan NPC
# (kubus polos M8 tidak punya wajah/lengan; lihat AUDIT-VISUAL-M8.md).

def _face(rng, skin, hair, style):
    img = Image.new("RGBA", (512, 512), skin)
    d = ImageDraw.Draw(img)
    img = grade(img, rng, 0.04, octaves=(4, 8))
    d = ImageDraw.Draw(img)
    if style == "hijab":
        d.rounded_rectangle([-20, -20, 532, 532], 120, fill=hair)
        d.ellipse([96, 76, 416, 456], fill=skin)
        d.arc([96, 76, 416, 456], 180, 360, fill=shade(hair, 1.2), width=16)
    elif style == "sanggul":
        d.pieslice([-30, -160, 542, 300], 180, 360, fill=hair)
        d.ellipse([196, 6, 316, 96], fill=hair)
        d.rectangle([0, 120, 52, 400], fill=hair)
        d.rectangle([460, 120, 512, 400], fill=hair)
    elif style == "pendek":
        d.pieslice([-30, -170, 542, 290], 180, 360, fill=hair)
        for x in range(30, 490, 46):
            d.line([(x, 96), (x + 14, 150)], fill=shade(hair, 1.3), width=9)
    else:  # belah tengah panjang
        d.pieslice([-30, -160, 542, 300], 180, 360, fill=hair)
        d.rectangle([0, 110, 74, 512], fill=hair)
        d.rectangle([438, 110, 512, 512], fill=hair)
    # mata, alis, hidung, senyum, pipi
    for cx in (176, 336):
        d.ellipse([cx - 34, 238, cx + 34, 306], fill=C("#FFFFFF"))
        d.ellipse([cx - 19, 252, cx + 19, 300], fill=C("#33241C"))
        d.ellipse([cx - 6, 258, cx + 8, 274], fill=C("#FFFFFF"))
        d.arc([cx - 44, 196, cx + 44, 258], 200, 340, fill=shade(hair, .8)
              if style != "hijab" else C("#4A3428"), width=13)
        d.ellipse([cx - 62, 330, cx + 6, 372], fill=mix(skin, C("#E8A088"), .55))
    d.line([(256, 296), (244, 348), (264, 356)], fill=shade(skin, .82), width=10)
    d.arc([196, 336, 316, 428], 18, 162, fill=C("#9C4E42"), width=15)
    return img.resize((128, 128), Image.LANCZOS)


def _torso(rng, shirt, accent, kind):
    img = Image.new("RGBA", (512, 512), shirt)
    d = ImageDraw.Draw(img)
    img = grade(img, rng, 0.06, octaves=(4, 8))
    d = ImageDraw.Draw(img)
    for i in range(0, 512, 7):  # serat kain
        d.line([(i, 0), (i, 512)], fill=shade(shirt, .95), width=2)
    d.polygon([(176, 0), (336, 0), (256, 110)], fill=shade(shirt, .8))  # kerah V
    d.polygon([(196, 0), (316, 0), (256, 84)], fill=C("#E8B48E"))
    if kind == "apron":  # celemek pedagang
        d.rounded_rectangle([116, 150, 396, 512], 26, fill=accent)
        d.rectangle([116, 150, 396, 196], fill=shade(accent, .85))
        d.rounded_rectangle([186, 330, 326, 452], 20, outline=shade(accent, .7), width=10)
        d.line([(150, 150), (206, 40)], fill=accent, width=26)
        d.line([(362, 150), (306, 40)], fill=accent, width=26)
    elif kind == "vest":  # rompi mentor/bankir
        d.polygon([(0, 0), (176, 0), (216, 512), (0, 512)], fill=accent)
        d.polygon([(512, 0), (336, 0), (296, 512), (512, 512)], fill=accent)
        for y in (200, 290, 380):
            d.ellipse([238, y, 274, y + 36], fill=C("#E8C46A"),
                      outline=C("#8C6A20"), width=5)
        d.rounded_rectangle([356, 150, 446, 226], 12, outline=shade(accent, 1.35), width=8)
    elif kind == "scarf":  # syal melingkar leher + dua ujung menjuntai
        d.rounded_rectangle([146, 6, 366, 118], 52, fill=accent)
        d.rounded_rectangle([146, 6, 366, 118], 52, outline=shade(accent, .78), width=8)
        d.polygon([(196, 100), (262, 100), (250, 330), (188, 330)], fill=shade(accent, .94))
        d.polygon([(268, 100), (330, 100), (344, 292), (282, 292)], fill=accent)
        for x0, x1, y in ((192, 252, 306), (286, 342, 268)):
            d.line([(x0, y), (x1, y)], fill=C("#EFE3CC"), width=9)
    # lencana nama generik
    d.rounded_rectangle([356, 96, 456, 146], 12, fill=C("#EFE3CC"),
                        outline=C("#8A7A5C"), width=6)
    d.ellipse([376, 110, 402, 136], fill=C("#D9AC44"))
    d.rounded_rectangle([410, 116, 442, 130], 7, fill=C("#8A7A5C"))
    return img.resize((128, 128), Image.LANCZOS)


CHARACTERS = [
    # nama, kulit, rambut/kerudung, gaya, baju, aksen, jenis torso
    ("pedagang", C("#C98E64"), C("#3A2A20"), "sanggul", C("#B44A3E"), C("#EFE3CC"), "apron"),
    ("desainer", C("#DCA87C"), C("#2E6E6A"), "hijab", C("#EFE3CC"), C("#D9A441"), "scarf"),
    ("mentor", C("#B87E56"), C("#241C18"), "pendek", C("#EFE3CC"), C("#2E6E6A"), "vest"),
    ("bankir", C("#DCA87C"), C("#4A3560"), "panjang", C("#EFE3CC"), C("#4A3560"), "vest"),
    ("petani", C("#A8744A"), C("#2A2018"), "pendek", C("#557D46"), C("#D9C49A"), "apron"),
    ("pengrajin", C("#C98E64"), C("#5A4028"), "panjang", C("#D9A441"), C("#6E4F30"), "apron"),
]


# ------------------------------------------------------- preview / mock
def _font(size, bold=False):
    paths = ["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else
             "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
             "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf" if bold else
             "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"]
    for p in paths:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def contact_sheet(tiles, icons):
    """Tiap tile ditampilkan 2x2 repeat (uji tiling) + label indeks/nama."""
    cell_w, cell_h, cols = 216, 196, 8
    rows = math.ceil(len(tiles) / cols)
    head = 92
    icon_rows = math.ceil(len(icons) / 9)
    pal_h = 74 + 190  # + strip karakter
    W = cols * cell_w + 24
    H = head + rows * cell_h + 70 + icon_rows * 168 + pal_h + 30
    img = Image.new("RGBA", (W, H), C("#1E1830"))
    d = ImageDraw.Draw(img)
    d.text((24, 18), "ENTREPRENEUR WORLD — ASSET PACK ORISINAL M9", font=_font(34, True),
           fill=C("#EFE3CC"))
    d.text((24, 58), "Tile 64px (atlas 8x8) ditampilkan repeat 2x2 untuk menilai tiling. "
                     "Semua digambar prosedural, tanpa aset Mojang.",
           font=_font(19), fill=C("#B8AEC8"))
    checker = Image.new("RGBA", (128, 128), C("#3A3450"))
    cd = ImageDraw.Draw(checker)
    for yy in range(0, 128, 16):
        for xx in range(0, 128, 16):
            if (xx // 16 + yy // 16) % 2:
                cd.rectangle([xx, yy, xx + 15, yy + 15], fill=C("#2E2844"))
    for idx, name, label, _fn in tiles:
        cx = 12 + (idx % cols) * cell_w
        cy = head + (idx // cols) * cell_h
        img.paste(checker, (cx + 8, cy + 6))
        t = tiles_img[name]
        for ox in (0, 64):
            for oy in (0, 64):
                img.alpha_composite(t, (cx + 8 + ox, cy + 6 + oy))
        d.rectangle([cx + 8, cy + 6, cx + 135, cy + 133], outline=C("#6B4E7E"), width=2)
        d.text((cx + 8, cy + 140), f"{idx:02d} {name}"[:23], font=_font(16, True),
               fill=C("#E8C46A"))
        d.text((cx + 8, cy + 163), label[:30], font=_font(15), fill=C("#CFC6DE"))
    iy = head + rows * cell_h + 18
    d.text((24, iy), "IKON UI 128px", font=_font(26, True), fill=C("#EFE3CC"))
    for i, (name, _fn) in enumerate(icons):
        cx = 24 + (i % 9) * 190
        cy = iy + 44 + (i // 9) * 168
        img.alpha_composite(icons_img[name], (cx, cy))
        d.text((cx, cy + 134), name, font=_font(16), fill=C("#CFC6DE"))
    chy = iy + 44 + icon_rows * 168 + 8
    d.text((24, chy), "KARAKTER NPC (wajah + torso 128px)", font=_font(26, True),
           fill=C("#EFE3CC"))
    for i, (name, *_rest) in enumerate(CHARACTERS):
        cx = 24 + i * 282
        img.alpha_composite(char_img[name + "-wajah"], (cx, chy + 44))
        img.alpha_composite(char_img[name + "-torso"], (cx + 134, chy + 44))
        d.text((cx, chy + 178), name, font=_font(17, True), fill=C("#E8C46A"))
    py = chy + 210
    d.text((24, py), "PALET", font=_font(22, True), fill=C("#EFE3CC"))
    x = 130
    for name, hexv in PALETTE.items():
        if x > W - 120:
            break
        d.rounded_rectangle([x, py, x + 52, py + 40], 8, fill=C(hexv),
                            outline=C("#000000", 120), width=2)
        d.text((x, py + 44), name[:9], font=_font(11), fill=C("#B8AEC8"))
        x += 62
    return img


def _face_warp(canvas_img, tex, origin, u, v, shade_f):
    """Tempel tekstur ke jajar-genjang iso (atas/kiri/kanan kubus)."""
    xs = [origin[0], origin[0] + u[0], origin[0] + v[0], origin[0] + u[0] + v[0]]
    ys = [origin[1], origin[1] + u[1], origin[1] + v[1], origin[1] + u[1] + v[1]]
    x0, y0 = int(min(xs)), int(min(ys))
    w, h = int(max(xs)) - x0 + 2, int(max(ys)) - y0 + 2
    if w <= 0 or h <= 0:
        return
    # matriks output->tekstur: p = origin + s*u + t*v  =>  [s,t] = M^-1 (p-origin)
    det = u[0] * v[1] - v[0] * u[1]
    if abs(det) < 1e-6:
        return
    tw, th = tex.size
    a = (v[1] / det) * tw
    b = (-v[0] / det) * tw
    c_ = (-(v[1] * (origin[0] - x0) - v[0] * (origin[1] - y0)) / det) * tw
    dd = (-u[1] / det) * th
    e = (u[0] / det) * th
    f = (-(-u[1] * (origin[0] - x0) + u[0] * (origin[1] - y0)) / det) * th
    warped = tex.transform((w, h), Image.AFFINE, (a, b, c_, dd, e, f),
                           resample=Image.BILINEAR)
    arr = np.asarray(warped).astype(np.float64)
    arr[..., :3] *= shade_f
    warped = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA")
    canvas_img.alpha_composite(warped, (x0, y0))


def mock_plaza():
    """Mock isometrik plaza dari tile baru (bukti visual, bukan engine)."""
    W, H = 1500, 980
    img = Image.new("RGBA", (W, H), C("#93C4D8"))
    # langit gradasi + matahari + awan
    sky = sky_gradient(rng_for("sky")).resize((W, H))
    img.paste(sky, (0, 0))
    img.alpha_composite(sun_sprite(rng_for("sun")).resize((300, 300)), (1150, 10))
    cloud = cloud_sprite(rng_for("cloud"))
    img.alpha_composite(cloud.resize((460, 230)), (60, 30))
    img.alpha_composite(cloud.resize((360, 180)), (760, 70))
    d = ImageDraw.Draw(img)
    T = tiles_img
    # grid dunia kecil: (x, z, y) -> tile atas/samping
    blocks = {}

    def put(x, z, y, top, side):
        blocks[(x, z, y)] = (top, side)

    for x in range(15):
        for z in range(15):
            if x in (7, 8) or z in (7, 8):
                t = "paving" if (x + z) % 3 else "paving_b"
                put(x, z, 0, t, "dirt")
            elif 3 <= x <= 5 and 3 <= z <= 5:
                put(x, z, 0, "water", "cobble")
            else:
                t = ["grass_top", "grass_top_b", "grass_top", "grass_top_c"][(x * 7 + z * 3) % 4]
                put(x, z, 0, t, "grass_side")
    # bangunan bata + genteng (kiri belakang)
    for x in range(1, 6):
        for z in range(10, 14):
            for y in (1, 2, 3):
                side = "brick" if y < 3 else "wall_cream_trim"
                if z == 13 and y == 2 and x in (2, 4):
                    side = "window"
                if z == 13 and y == 1 and x == 3:
                    side = "door"
                put(x, z, y, "planks", side)
    for x in range(0, 7):
        for z in range(9, 15):
            put(x, z, 4, "roof_clay", "roof_clay")
    for x in range(1, 6):
        for z in range(10, 14):
            put(x, z, 5, "roof_clay", "roof_clay")
    # kios lapak kanan: tiang kayu, kain awning, peti/tong
    for (x, z) in ((11, 10), (14, 10), (11, 13), (14, 13)):
        put(x, z, 1, "log_top", "log_side")
        put(x, z, 2, "log_top", "log_side")
    for x in range(10, 15):
        for z in range(9, 14):
            put(x, z, 3, "awning_red", "awning_red")
    put(12, 11, 1, "crate", "crate"); put(13, 11, 1, "barrel_top", "barrel_side")
    put(12, 12, 1, "planks", "bookshelf"); put(13, 12, 1, "gold_block", "gold_block")
    # pohon + palem + lampu + bunga
    put(2, 2, 1, "log_top", "log_side"); put(2, 2, 2, "log_top", "log_side")
    for dx in (-1, 0, 1):
        for dz in (-1, 0, 1):
            put(2 + dx, 2 + dz, 3, "leaves", "leaves")
    put(2, 2, 4, "leaves", "leaves")
    put(1, 2, 4, "leaves", "leaves"); put(3, 2, 4, "leaves", "leaves")
    put(2, 1, 4, "leaves", "leaves"); put(2, 3, 4, "leaves", "leaves")
    put(12, 3, 1, "log_top", "log_side"); put(12, 3, 2, "log_top", "log_side")
    put(12, 3, 3, "palm_leaves", "palm_leaves")
    put(11, 3, 3, "palm_leaves", "palm_leaves"); put(13, 3, 3, "palm_leaves", "palm_leaves")
    put(12, 2, 3, "palm_leaves", "palm_leaves"); put(12, 4, 3, "palm_leaves", "palm_leaves")
    put(6, 6, 1, "log_top", "log_side"); put(6, 6, 2, "lamp", "lamp")
    put(9, 9, 1, "log_top", "log_side"); put(9, 9, 2, "lantern_paper", "lantern_paper")
    # render painter: jauh (x+z kecil di belakang) dulu
    S = 46  # setengah lebar diamond
    ox, oy = W // 2, 150

    def proj(x, z, y):
        return (ox + (x - z) * S, oy + (x + z) * S * 0.5 - y * S * 1.02)

    for (x, z, y) in sorted(blocks, key=lambda b: (b[0] + b[1], b[2])):
        top, side = blocks[(x, z, y)]
        cx, cy = proj(x, z, y)
        # muka kiri (selatan) & kanan (timur), lalu atas
        _face_warp(img, T[side], (cx - S, cy), (S, S * 0.5), (0, S * 1.02), 0.82)
        _face_warp(img, T[side], (cx, cy + S * 0.5), (S, -S * 0.5), (0, S * 1.02), 0.66)
        _face_warp(img, T[top], (cx, cy - S * 0.5), (S, S * 0.5), (-S, S * 0.5), 1.0)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([24, H - 76, 1030, H - 24], 14, fill=C("#1E1830", 215))
    d.text((44, H - 62), "Mock plaza isometrik dari tile orisinal M9 (bukan screenshot engine)",
           font=_font(23, True), fill=C("#EFE3CC"))
    return img


# ----------------------------------------------------------------- main
tiles_img = {}
icons_img = {}
char_img = {}


def save(img, rel, manifest):
    path = os.path.join(OUT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, optimize=True)
    with open(path, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    manifest.append({"file": rel, "width": img.size[0], "height": img.size[1],
                     "bytes": os.path.getsize(path), "sha256": digest})
    return path


def main():
    manifest = []
    # tile individual + atlas
    for idx, name, _label, fn in TILES:
        rng = rng_for(name)
        alpha_tile = name in ("leaves", "glass", "water", "plant", "flower_red",
                              "flower_yellow", "palm_leaves", "overlay_moss_cracks")
        img = finish(fn(rng), rng, opaque=not alpha_tile)
        tiles_img[name] = img
        save(img, f"tiles/{idx:02d}_{name}.png", manifest)

    atlas = Image.new("RGBA", (COLS * TILE, ROWS * TILE), (0, 0, 0, 0))
    for idx, name, _label, _fn in TILES:
        atlas.alpha_composite(tiles_img[name],
                              ((idx % COLS) * TILE, (idx // COLS) * TILE))
    save(atlas, "atlas/atlas-512.png", manifest)

    # atlas bergutter: tiap tile di-extrude 8px ke segala arah (sel 80px,
    # total 640x640) supaya Linear/mipmap tidak bleeding antar tile.
    G = 8
    cell = TILE + 2 * G
    gutter = Image.new("RGBA", (COLS * cell, ROWS * cell), (0, 0, 0, 0))
    for idx, name, _label, _fn in TILES:
        t = tiles_img[name]
        big = Image.new("RGBA", (cell, cell))
        big.paste(t.resize((cell, cell), Image.NEAREST), (0, 0))  # placeholder
        # extrude tepi sejati: regangkan baris/kolom tepi
        arr = np.asarray(t)
        padded = np.pad(arr, ((G, G), (G, G), (0, 0)), mode="edge")
        big = Image.fromarray(padded, "RGBA")
        gutter.alpha_composite(big, ((idx % COLS) * cell, (idx // COLS) * cell))
    save(gutter, "atlas/atlas-gutter-640.png", manifest)
    # Varian kuantisasi 256 warna: jauh lebih kecil untuk di-embed ke
    # WASM/EXE/APK (game.wasm M8 hanya ~517 KiB, atlas mentah ~512 KiB).
    for src, rel in ((atlas, "atlas/atlas-512-quant.png"),
                     (gutter, "atlas/atlas-gutter-640-quant.png")):
        q = src.quantize(colors=256, method=Image.FASTOCTREE)  # simpan mode-P (palet), decoder PNG macroquad membacanya
        save(q, rel, manifest)

    # ikon UI
    for name, fn in ICONS:
        img = _icon_finish(fn(rng_for("icon-" + name)))
        icons_img[name] = img
        save(img, f"ui/icons/{name}.png", manifest)

    # tekstur UI + langit
    save(ui_panel(rng_for("panel")), "ui/panel-9slice.png", manifest)
    for name, base in (("hijau", C("#4A7A3C")), ("teal", C("#2E6E6A")),
                       ("plum", C("#6B4E7E")), ("emas", C("#B98A2E")),
                       ("merah", C("#A8443A")), ("netral", C("#5A5468"))):
        save(ui_button(rng_for("btn-" + name), base), f"ui/button-{name}.png", manifest)
    save(ui_joystick_base(rng_for("joy-base")), "ui/joystick-base.png", manifest)
    save(ui_joystick_knob(rng_for("joy-knob")), "ui/joystick-knob.png", manifest)
    save(sky_gradient(rng_for("sky")), "sky/sky-gradient.png", manifest)
    save(cloud_sprite(rng_for("cloud")), "sky/cloud.png", manifest)
    save(sun_sprite(rng_for("sun")), "sky/sun.png", manifest)

    # karakter NPC
    for name, skin, hair, style, shirt, accent, kind in CHARACTERS:
        face = _face(rng_for("face-" + name), skin, hair, style)
        torso = _torso(rng_for("torso-" + name), shirt, accent, kind)
        char_img[name + "-wajah"] = face
        char_img[name + "-torso"] = torso
        save(face, f"characters/{name}-wajah.png", manifest)
        save(torso, f"characters/{name}-torso.png", manifest)

    # preview
    save(contact_sheet(TILES, ICONS), "preview/contact-sheet.png", manifest)
    save(mock_plaza(), "preview/mock-plaza-iso.png", manifest)

    # palet + manifest
    with open(os.path.join(OUT, "palette.json"), "w") as f:
        json.dump(PALETTE, f, indent=2, ensure_ascii=False)
        f.write("\n")
    doc = {
        "pack": "Entrepreneur World — asset pack orisinal Milestone 9",
        "generator": "tools/generate_assets.py (deterministik, seed per nama)",
        "license": "Lihat ASSET_LICENSES.md — semua orisinal buatan proyek, "
                   "tanpa aset Mojang/pihak ketiga.",
        "atlas": {"file": "atlas/atlas-512.png", "tile_px": TILE,
                  "cols": COLS, "rows": ROWS,
                  "gutter_file": "atlas/atlas-gutter-640.png",
                  "gutter_px": 8, "gutter_cell_px": 80},
        "tiles": [{"index": i, "name": n, "label": l,
                   "file": f"tiles/{i:02d}_{n}.png"} for i, n, l, _ in TILES],
        "icons": [n for n, _ in ICONS],
        "characters": [c[0] for c in CHARACTERS],
        "files": manifest,
    }
    with open(os.path.join(OUT, "manifest.json"), "w") as f:
        json.dump(doc, f, indent=2, ensure_ascii=False)
        f.write("\n")
    total = sum(m["bytes"] for m in manifest)
    print(f"{len(manifest)} berkas, {total/1024:.0f} KiB -> {OUT}")
    for m in manifest:
        print(f"  {m['file']:44s} {m['width']}x{m['height']} {m['bytes']//1024} KiB")


if __name__ == "__main__":
    main()
