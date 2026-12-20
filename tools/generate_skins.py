#!/usr/bin/env python3
"""Generator skin bawaan ORISINAL Entrepreneur World (Milestone 11A).

Semua skin digambar prosedural dari nol oleh skrip ini (Python stdlib saja,
PNG writer sendiri, tanpa PIL), deterministik. Tidak ada skin/piksel/aset
Mojang, Marketplace, pihak ketiga, atau skin commission yang disalin/ditiru;
wajah, rambut/kerudung/peci, dan pakaian per peran adalah desain orisinal
proyek dengan palet sendiri (muted tropis Samarinda/Mahakam, lihat
assets-original/palette.json). Format file mengikuti layout UV skin 64x64
modern yang umum (base + overlay) agar kompatibel dengan renderer voxel;
format/layout itu sendiri bukan aset gambar siapa pun.

Layout box UV modern (origin box, bukan koordinat muka):
  head (0,0) 8x8x8        hat overlay (32,0)
  torso (16,16) 8x4x12    torso overlay/jacket (16,32)
  right arm (40,16)       right sleeve overlay (40,32)
  right leg (0,16) 4x4x12 right pants overlay (0,32)
  left leg (16,48)        left pants overlay (0,48)
  left arm (32,48)        left sleeve overlay (48,48)
Lengan classic w=4,d=4,h=12; slim w=3,d=4,h=12.
Rumus muka box (u,v,w,d,h):
  top    (u+d,     v,   w x d)
  bottom (u+d+w,   v,   w x d)
  west   (u,       v+d, d x h)
  front  (u+d,     v+d, w x h)
  east   (u+d+w,   v+d, d x h)
  back   (u+d+w+d, v+d, w x h)

Jalankan:  python3 tools/generate_skins.py
Keluaran:  crates/game/assets-original/skins/*.png + manifest.json
           + contact-sheet.png (preview depan) + README.md
Skrip memvalidasi hasil baca-ulang PNG: 64x64, base opak, overlay
bertransparansi, berkas tidak kosong. Gagal validasi = exit nonzero.
"""
from __future__ import annotations

import hashlib
import json
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates", "game", "assets-original", "skins")
TRANSPARENT = (0, 0, 0, 0)

# ------------------------------------------------------------------ warna
def C(hexstr, a=255):
    h = hexstr.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)

def shade(c, f):
    return tuple(max(0, min(255, int(round(c[i] * f)))) for i in range(3)) + (c[3],)

def mix(c1, c2, t):
    return tuple(int(round(c1[i] + (c2[i] - c1[i]) * t)) for i in range(3)) + (c1[3],)

# Palet proyek (selaras palette.json) + turunan kulit/rambut orisinal.
KREM, PLASTER, PASIR = C("#EFE3CC"), C("#E7DCC4"), C("#E3D2A8")
TEAL, TEAL_G, TEAL_T = C("#2E6E6A"), C("#1E4F4C"), C("#4E9791")
PLUM, PLUM_G = C("#6B4E7E"), C("#4A3560")
TERA, TERA_G, MERAH = C("#B45F45"), C("#8C4430"), C("#B44A3E")
SAGE, SAGE_G, SAGE_T = C("#6FA055"), C("#4A7A3C"), C("#93BE6E")
KUNINGAN, EMAS = C("#C99A3C"), C("#E8C46A")
MUSTARD, KAYU, KAYU_G = C("#D9A441"), C("#9A7448"), C("#6E4F30")
BATU, BATU_G, BETON = C("#8D8B84"), C("#5F5D58"), C("#A9A69C")
AIR, AIR_G = C("#2E6E96"), C("#1E4A66")
TINTA, PUTIH = C("#2A2233"), C("#F6F1E4")
PERAK = C("#C9CBC2")          # strip reflektif (bukan neon)
NAVY = C("#2E4258")           # seragam dermaga/suit gelap redup
SLATE = C("#4E5A63")

# ------------------------------------------------------------------ PNG I/O
def write_png(path, pixels, w, h):
    """pixels: list baris, tiap baris list tuple RGBA. Filter 0 tiap baris."""
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            raw.extend(pixels[y][x])
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
           + chunk(b"IEND", b""))
    with open(path, "wb") as f:
        f.write(png)
    return len(png)

def read_png_rgba(path):
    """Baca ulang PNG hasil writer ini (RGBA 8-bit, filter 0) untuk validasi."""
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", f"{path}: bukan PNG"
    pos, idat, w, h = 8, b"", None, None
    while pos < len(data):
        (ln,) = struct.unpack(">I", data[pos:pos + 4])
        tag, body = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + ln]
        if tag == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert (depth, ctype) == (8, 6), f"{path}: bukan RGBA8"
        elif tag == b"IDAT":
            idat += body
        pos += 12 + ln
    raw = zlib.decompress(idat)
    stride = 1 + w * 4
    assert len(raw) == stride * h, f"{path}: ukuran data piksel salah"
    rows = []
    for y in range(h):
        assert raw[y * stride] == 0, f"{path}: filter tak terduga"
        row = raw[y * stride + 1:(y + 1) * stride]
        rows.append([tuple(row[i:i + 4]) for i in range(0, len(row), 4)])
    return rows, w, h

# ------------------------------------------------------------------ painter
FACE_SHADE = {"top": 1.07, "bottom": 0.55, "west": 0.86,
              "front": 1.0, "east": 0.93, "back": 0.84}

def face_rect(box, face):
    u, v, w, d, h = box
    return {
        "top":    (u + d,         v,     w, d),
        "bottom": (u + d + w,     v,     w, d),
        "west":   (u,             v + d, d, h),
        "front":  (u + d,         v + d, w, h),
        "east":   (u + d + w,     v + d, d, h),
        "back":   (u + d + w + d, v + d, w, h),
    }[face]

class Skin:
    def __init__(self, seed_name):
        self.px = [[TRANSPARENT] * 64 for _ in range(64)]
        self.seed = int(hashlib.sha256(("ew-skin-" + seed_name).encode())
                        .hexdigest()[:8], 16)

    def _tex(self, x, y):
        # Variasi sangat halus deterministik agar bidang besar tidak flat.
        n = ((x * 73856093) ^ (y * 19349663) ^ self.seed) % 5
        return 1.0 + (n - 2) * 0.011

    def raw(self, x, y, color):
        if 0 <= x < 64 and 0 <= y < 64:
            self.px[y][x] = color

    def rect(self, box, face, x, y, w, h, color, tex=None):
        fx, fy, fw, fh = face_rect(box, face)
        if tex is None:
            tex = (w * h >= 10)
        base = shade(color, FACE_SHADE[face])
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                if 0 <= xx < fw and 0 <= yy < fh:
                    gx, gy = fx + xx, fy + yy
                    self.px[gy][gx] = shade(base, self._tex(gx, gy)) if tex else base

    def pxf(self, box, face, x, y, color):
        self.rect(box, face, x, y, 1, 1, color, tex=False)

    def fill(self, box, color, faces=("top", "bottom", "west", "front", "east", "back")):
        for face in faces:
            _, _, fw, fh = face_rect(box, face)
            self.rect(box, face, 0, 0, fw, fh, color)

    def hline(self, box, face, x, y, w, color):
        self.rect(box, face, x, y, w, 1, color, tex=False)

    def vline(self, box, face, x, y, h, color):
        self.rect(box, face, x, y, 1, h, color, tex=False)

# Box origins (u, v, w, d, h); lengan menyesuaikan model.
def boxes(model):
    aw = 3 if model == "slim" else 4
    return {
        "head": (0, 0, 8, 8, 8),       "hat": (32, 0, 8, 8, 8),
        "torso": (16, 16, 8, 4, 12),   "jacket": (16, 32, 8, 4, 12),
        "rarm": (40, 16, aw, 4, 12),   "rsleeve": (40, 32, aw, 4, 12),
        "rleg": (0, 16, 4, 4, 12),     "rpants": (0, 32, 4, 4, 12),
        "lleg": (16, 48, 4, 4, 12),    "lpants": (0, 48, 4, 4, 12),
        "larm": (32, 48, aw, 4, 12),   "lsleeve": (48, 48, aw, 4, 12),
    }

# ------------------------------------------------------------------ spesifikasi
# style: short|sidepart|long|bob|bun|hijab|peci|cap|strawhat|chef|headband-bun
# pattern: kunci detail torso di draw_torso(). sleeve: short|long|three
def S(**kw):
    d = dict(model="classic", skin=C("#B97A4E"), hair=C("#2E2018"),
             eye=C("#2A1D12"), style="short", top=TEAL, bottom=NAVY,
             accent=MUSTARD, pattern="buttons", sleeve="long",
             leg="pants", shoe=C("#4A3423"), glasses=False, beard=False,
             mustache=False, blush=False, lashes=False, hijab=None,
             cap=None, apron=None, overlay_top=None)
    d.update(kw)
    return d

CHARACTERS = [
    S(id="avatar-pria", name="Avatar Pria", role="Avatar default pria",
      skin=C("#B97A4E"), hair=C("#241812"), style="short",
      top=SAGE_G, bottom=C("#5A4632"), accent=KREM, pattern="overshirt",
      sleeve="three", shoe=C("#5A3A26")),
    S(id="avatar-wanita", name="Avatar Wanita", role="Avatar default wanita",
      model="slim", skin=C("#D9A066"), hair=C("#3A2415"), style="long",
      top=TERA, bottom=TEAL_G, accent=KREM, pattern="cardigan",
      sleeve="long", blush=True, lashes=True, shoe=C("#6E4F30")),
    S(id="pedagang-galeri", name="Pedagang Galeri", role="Pedagang galeri (kerudung)",
      model="slim", skin=C("#C6864E"), style="hijab", hijab=PLUM,
      top=KREM, bottom=PLUM_G, accent=EMAS, pattern="hijab-blouse",
      sleeve="long", leg="skirt", blush=True, lashes=True, shoe=C("#4A3560")),
    S(id="bankir-kios-modal", name="Bankir Kios Modal", role="Bankir / kios modal",
      skin=C("#A96B3F"), hair=C("#1E150F"), style="sidepart",
      top=NAVY, bottom=C("#33404F"), accent=MERAH, pattern="suit",
      sleeve="long", glasses=True, shoe=C("#2E2119")),
    S(id="panitia-arena", name="Panitia Arena", role="Panitia arena",
      skin=C("#8D5A3B"), hair=C("#17100B"), style="cap", cap=TERA_G,
      top=TERA, bottom=C("#3E4A52"), accent=KREM, pattern="polo-lanyard",
      sleeve="short", shoe=C("#E7DCC4")),
    S(id="kurir", name="Kurir", role="Kurir paket",
      skin=C("#B97A4E"), hair=C("#241812"), style="cap", cap=TEAL_G,
      top=TEAL, bottom=C("#37424A"), accent=MUSTARD, pattern="courier",
      sleeve="long", shoe=C("#2E2A26")),
    S(id="desainer", name="Desainer", role="Desainer produk",
      model="slim", skin=C("#D9A066"), hair=C("#4A2C17"), style="bob",
      top=PLUM, bottom=C("#2E4A4A"), accent=MUSTARD, pattern="designer",
      sleeve="long", glasses=True, blush=True, lashes=True, shoe=C("#2A2233")),
    S(id="pengrajin-tenun", name="Pengrajin Tenun", role="Pengrajin tenun berpeci",
      skin=C("#9C6238"), hair=C("#3A2A1C"), style="peci", cap=C("#2E2438"),
      top=TEAL_G, bottom=C("#5A4632"), accent=EMAS, pattern="tenun",
      sleeve="three", mustache=True, shoe=C("#4A3423")),
    S(id="barista", name="Barista", role="Barista kedai kopi",
      model="slim", skin=C("#C6864E"), hair=C("#241812"), style="headband-bun",
      cap=TERA, top=KREM, bottom=C("#4A3A2E"), accent=TEAL,
      pattern="barista", sleeve="three", apron=TEAL_G,
      blush=True, lashes=True, shoe=C("#E7DCC4")),
    S(id="penjaga-dermaga", name="Penjaga Dermaga", role="Penjaga dermaga",
      skin=C("#8D5A3B"), hair=C("#17100B"), style="cap", cap=NAVY,
      top=NAVY, bottom=C("#2E3A44"), accent=TERA, pattern="dock",
      sleeve="long", beard=True, shoe=C("#24211E")),
    S(id="guru", name="Guru", role="Guru / fasilitator kelas",
      model="slim", skin=C("#C6864E"), hair=C("#2E2018"), style="bun",
      top=C("#5E8C4F"), bottom=PLUM_G, accent=KREM, pattern="teacher",
      sleeve="long", leg="skirt", glasses=True, blush=True, lashes=True,
      shoe=C("#4A3423")),
    S(id="mentor", name="Mentor", role="Mentor usaha senior",
      skin=C("#A96B3F"), hair=C("#8D8578"), style="sidepart",
      top=PLUM_G, bottom=C("#3A3444"), accent=KUNINGAN, pattern="mentor",
      sleeve="long", glasses=True, beard=True, shoe=C("#33241A")),
    S(id="pedagang-amplang", name="Pedagang Amplang", role="Pedagang amplang (kerudung)",
      model="slim", skin=C("#B97A4E"), style="hijab", hijab=TERA,
      top=MUSTARD, bottom=TEAL_G, accent=KREM, pattern="amplang",
      sleeve="long", leg="skirt", apron=KREM, blush=True, lashes=True,
      shoe=C("#5A3A26")),
    S(id="teknisi", name="Teknisi", role="Teknisi bengkel / peralatan",
      skin=C("#9C6238"), hair=C("#1E150F"), style="cap", cap=SLATE,
      top=SLATE, bottom=C("#3E4A52"), accent=MUSTARD, pattern="technician",
      sleeve="three", shoe=C("#2E2A26")),
    S(id="petani-logistik", name="Petani Logistik", role="Petani / logistik hasil bumi",
      skin=C("#8D5A3B"), hair=C("#241812"), style="strawhat", cap=PASIR,
      top=SAGE, bottom=C("#5F5138"), accent=TERA, pattern="farmer",
      sleeve="three", mustache=True, shoe=C("#4A3423")),
    S(id="juru-masak", name="Juru Masak", role="Juru masak kuliner",
      skin=C("#C6864E"), hair=C("#2E2018"), style="chef",
      top=PUTIH, bottom=C("#3A3F4A"), accent=MERAH, pattern="chef",
      sleeve="long", apron=PASIR, mustache=True, shoe=C("#2E2A26")),
]

# ------------------------------------------------------------------ kepala
def draw_head(sk, B, s):
    head, hat = B["head"], B["hat"]
    skin, hair = s["skin"], s["hair"]
    skin_d, skin_dd = shade(skin, 0.88), shade(skin, 0.78)
    hair_d = shade(hair, 0.75)
    sk.fill(head, skin)
    # Telinga + bayangan rahang di sisi/bawah muka depan.
    for face in ("west", "east"):
        sk.rect(head, face, 3, 3, 1, 2, skin_d, tex=False)
        sk.hline(head, face, 0, 7, 8, skin_d)
    sk.hline(head, "front", 0, 7, 8, skin_d)
    sk.hline(head, "back", 0, 7, 8, skin_d)
    sk.fill(head, skin_dd, faces=("bottom",))

    style = s["style"]
    hijab = s["hijab"] or PLUM
    cap = s["cap"] or TEAL_G

    if style == "hijab":
        # Base: kerudung menutup atas/samping/belakang, muka oval terbuka.
        sk.fill(head, hijab, faces=("top", "west", "east", "back"))
        sk.rect(head, "front", 0, 0, 8, 2, hijab)          # dahi tertutup
        sk.rect(head, "front", 0, 2, 1, 5, hijab, tex=False)
        sk.rect(head, "front", 7, 2, 1, 5, hijab, tex=False)
        sk.rect(head, "front", 0, 7, 8, 1, shade(hijab, 0.85), tex=False)  # bawah dagu
        sk.rect(head, "front", 1, 2, 6, 1, shade(hijab, 0.92), tex=False)  # bayangan tepi
        # Motif titik kecil di sisi kerudung (orisinal, sederhana).
        for face in ("west", "east", "back"):
            for (x, y) in ((1, 5), (4, 3), (6, 6), (2, 1)):
                sk.pxf(head, face, x, y, mix(hijab, EMAS, 0.45))
        # Overlay: volume kerudung + jatuhan sisi/belakang, muka tetap terbuka.
        sk.fill(hat, hijab, faces=("top", "west", "east", "back"))
        sk.rect(hat, "front", 0, 0, 8, 2, hijab)
        sk.rect(hat, "front", 0, 2, 1, 6, hijab, tex=False)
        sk.rect(hat, "front", 7, 2, 1, 6, hijab, tex=False)
        sk.hline(hat, "front", 1, 7, 6, shade(hijab, 0.9))
        for face in ("west", "east", "back"):
            sk.hline(hat, face, 0, 7, 8, shade(hijab, 0.82))
            for (x, y) in ((2, 4), (5, 2), (6, 5)):
                sk.pxf(hat, face, x, y, mix(hijab, EMAS, 0.5))
        sk.rect(hat, "top", 0, 0, 8, 1, shade(hijab, 1.08), tex=False)
    elif style in ("peci", "cap", "strawhat", "chef"):
        # Rambut pendek di bawah penutup kepala.
        sk.fill(head, hair, faces=("top", "back"))
        for face in ("west", "east"):
            sk.rect(head, face, 0, 0, 8, 3, hair)
        sk.rect(head, "front", 0, 0, 8, 1, hair)
        sk.rect(head, "back", 0, 3, 8, 2, hair)
        if style == "peci":
            sk.fill(hat, cap, faces=("top", "west", "east", "back"))
            sk.rect(hat, "front", 0, 0, 8, 2, cap)
            for face in ("west", "east", "back"):
                sk.rect(hat, face, 0, 3, 8, 5, TRANSPARENT, tex=False)
                sk.hline(hat, face, 0, 2, 8, shade(cap, 0.8))
            sk.hline(hat, "front", 0, 1, 8, mix(cap, KUNINGAN, 0.4))  # lis emas tipis
            sk.pxf(hat, "front", 3, 0, EMAS); sk.pxf(hat, "front", 4, 0, EMAS)
            sk.rect(hat, "top", 2, 2, 4, 4, shade(cap, 1.12), tex=False)
        elif style == "cap":
            sk.fill(hat, cap, faces=("top", "back"))
            for face in ("west", "east"):
                sk.rect(hat, face, 0, 0, 8, 2, cap)
            sk.rect(hat, "front", 0, 0, 8, 2, cap)
            sk.hline(hat, "front", 2, 2, 4, shade(cap, 0.8))    # lidah topi
            sk.pxf(hat, "front", 3, 0, EMAS); sk.pxf(hat, "front", 4, 0, EMAS)
            sk.vline(hat, "top", 3, 0, 8, shade(cap, 0.85))
            sk.vline(hat, "top", 4, 0, 8, shade(cap, 0.85))
        elif style == "strawhat":
            straw, straw_d = cap, shade(cap, 0.82)
            sk.fill(hat, straw, faces=("top",))
            for face in ("west", "east", "back", "front"):
                sk.rect(hat, face, 0, 0, 8, 2, straw)
                sk.hline(hat, face, 0, 2, 8, straw_d)            # tepi caping
            sk.hline(hat, "front", 0, 1, 8, TERA)                # pita
            for face in ("west", "east", "back"):
                sk.hline(hat, face, 0, 1, 8, TERA)
            for x in range(0, 8, 2):                             # anyaman atas
                sk.vline(hat, "top", x, 0, 8, straw_d)
        else:  # chef: topi koki putih mengembang
            sk.fill(hat, PUTIH, faces=("top", "west", "east", "back"))
            sk.rect(hat, "front", 0, 0, 8, 3, PUTIH)
            for face in ("west", "east", "back"):
                sk.rect(hat, face, 0, 3, 8, 5, TRANSPARENT, tex=False)
                sk.hline(hat, face, 0, 2, 8, shade(PUTIH, 0.88))
            sk.hline(hat, "front", 0, 2, 8, shade(PUTIH, 0.88))  # ban topi
            for (x, y) in ((1, 0), (6, 1), (3, 1)):
                sk.pxf(hat, "front", x, y, shade(PUTIH, 0.9))
            sk.rect(hat, "top", 1, 1, 6, 6, shade(PUTIH, 1.03), tex=False)
    else:
        # Rambut: short / sidepart / long / bob / bun / headband-bun.
        sk.fill(head, hair, faces=("top", "back"))
        side_rows = {"short": 3, "sidepart": 3, "long": 8, "bob": 6,
                     "bun": 4, "headband-bun": 4}[style]
        for face in ("west", "east"):
            sk.rect(head, face, 0, 0, 8, side_rows, hair)
            if side_rows < 8:
                sk.hline(head, face, 0, side_rows, 8, hair_d)
        if style == "sidepart":
            sk.rect(head, "front", 0, 0, 8, 2, hair)
            sk.rect(head, "front", 5, 2, 3, 1, hair, tex=False)  # belahan samping
            sk.hline(head, "front", 0, 1, 5, shade(hair, 1.25))
        elif style in ("long", "bob"):
            sk.rect(head, "front", 0, 0, 8, 2, hair)
            sk.pxf(head, "front", 3, 2, hair); sk.pxf(head, "front", 4, 2, hair)
            sk.rect(head, "front", 0, 2, 1, 6 if style == "long" else 4, hair, tex=False)
            sk.rect(head, "front", 7, 2, 1, 6 if style == "long" else 4, hair, tex=False)
            sk.hline(head, "front", 1, 0, 6, shade(hair, 1.3))
        else:
            sk.rect(head, "front", 0, 0, 8, 2, hair)
            if style == "short":
                sk.pxf(head, "front", 1, 2, hair); sk.pxf(head, "front", 6, 2, hair)
            sk.hline(head, "front", 1, 0, 5, shade(hair, 1.3))
        sk.rect(head, "back", 0, 0, 8, 8 if style in ("long", "bob") else 5, hair)
        if style not in ("long", "bob"):
            sk.hline(head, "back", 0, 5, 8, hair_d)
        # Overlay rambut: volume atas + jatuhan (transparan di muka).
        sk.fill(hat, hair, faces=("top", "back"))
        for face in ("west", "east"):
            sk.rect(hat, face, 0, 0, 8, side_rows, hair)
        sk.rect(hat, "front", 0, 0, 8, 1, hair)
        if style in ("long", "bob"):
            n = 7 if style == "long" else 5
            sk.rect(hat, "front", 0, 1, 1, n, hair, tex=False)
            sk.rect(hat, "front", 7, 1, 1, n, hair, tex=False)
            sk.pxf(hat, "front", 1, 1, hair); sk.pxf(hat, "front", 6, 1, hair)
        if style in ("bun", "headband-bun"):
            sk.rect(hat, "back", 2, 0, 4, 3, shade(hair, 1.12), tex=False)  # sanggul
            sk.rect(hat, "top", 2, 5, 4, 3, shade(hair, 1.12), tex=False)
        if style == "headband-bun":
            band = s["cap"] or TERA
            sk.hline(hat, "front", 0, 1, 8, band)
            for face in ("west", "east"):
                sk.hline(hat, face, 0, 1, 8, band)
            sk.pxf(hat, "front", 6, 1, EMAS)
        # Kilau rambut tipis di atas.
        sk.rect(hat, "top", 1, 1, 5, 2, shade(hair, 1.35), tex=False)

    # ---- wajah (muka depan base; overlay tidak menutup mata/mulut) ----
    if style not in ("hijab", "long", "bob"):
        sk.vline(head, "front", 0, 3, 4, shade(skin, 0.94))
        sk.vline(head, "front", 7, 3, 4, shade(skin, 0.94))
    brow = mix(hair, skin, 0.25) if style != "hijab" else C("#4A2C17")
    if style not in ("cap", "strawhat", "chef"):   # alis tertutup lidah/topi
        sk.hline(head, "front", 1, 2, 2, brow)
        sk.hline(head, "front", 5, 2, 2, brow)
    # Mata 2px: putih + iris gelap menghadap tengah, titik cahaya kecil.
    eye = s["eye"]
    sk.pxf(head, "front", 1, 3, PUTIH); sk.pxf(head, "front", 2, 3, eye)
    sk.pxf(head, "front", 5, 3, eye);   sk.pxf(head, "front", 6, 3, PUTIH)
    if s["lashes"]:
        sk.pxf(head, "front", 0, 3, brow); sk.pxf(head, "front", 7, 3, brow)
    # Hidung: bayangan lembut tengah + pangkal.
    sk.pxf(head, "front", 4, 4, shade(skin, 0.82))
    sk.pxf(head, "front", 3, 5, shade(skin, 0.85))
    sk.pxf(head, "front", 4, 5, shade(skin, 0.9))
    if s["blush"]:
        bl = mix(skin, TERA, 0.45)
        sk.pxf(head, "front", 1, 4, bl); sk.pxf(head, "front", 6, 4, bl)
    # Mulut: senyum 2px + sudut naik; kumis/jenggot menimpa sebagian.
    lip = mix(skin, C("#7A2E22"), 0.72)
    sk.pxf(head, "front", 3, 6, lip); sk.pxf(head, "front", 4, 6, lip)
    sk.pxf(head, "front", 2, 5, shade(lip, 1.05))
    sk.pxf(head, "front", 5, 5, shade(lip, 1.05))
    if s["mustache"]:
        sk.hline(head, "front", 2, 5, 4, hair)
        sk.pxf(head, "front", 3, 6, lip); sk.pxf(head, "front", 4, 6, lip)
    if s["beard"]:
        beard = shade(hair, 0.95)
        sk.rect(head, "front", 0, 5, 1, 3, beard, tex=False)
        sk.rect(head, "front", 7, 5, 1, 3, beard, tex=False)
        sk.pxf(head, "front", 1, 7, beard); sk.pxf(head, "front", 6, 7, beard)
        sk.hline(head, "front", 2, 7, 4, beard)
        sk.pxf(head, "front", 2, 6, beard); sk.pxf(head, "front", 5, 6, beard)
        sk.pxf(head, "front", 3, 6, lip); sk.pxf(head, "front", 4, 6, lip)
        for face in ("west", "east"):
            sk.rect(head, face, 5, 5, 3, 3, beard, tex=False)
    if s["glasses"]:
        frame = C("#6E4F30")
        for x0 in (1, 5):  # sudut bingkai saja agar mata tetap terbaca
            sk.pxf(head, "front", x0, 2, frame)
            sk.pxf(head, "front", x0 + 1, 2, frame)
            sk.pxf(head, "front", x0, 4, frame)
            sk.pxf(head, "front", x0 + 1, 4, frame)
            sk.pxf(head, "front", x0 - 1 if x0 == 1 else x0 + 2, 3, frame)
        sk.pxf(head, "front", 3, 2, frame); sk.pxf(head, "front", 4, 2, frame)

# ------------------------------------------------------------------ torso
def _collar_hem(sk, B, s, collar, hem=None):
    t = B["torso"]
    for face in ("front", "back", "west", "east"):
        _, _, fw, _ = face_rect(t, face)
        sk.hline(t, face, 0, 0, fw, collar)
        sk.hline(t, face, 0, 11, fw, hem or shade(s["top"], 0.78))
        sk.vline(t, face, 0, 1, 10, shade(s["top"], 0.9))
        sk.vline(t, face, fw - 1, 1, 10, shade(s["top"], 0.9))

def _buttons(sk, B, color, ys=range(2, 11, 2), boxname="torso"):
    for y in ys:
        sk.pxf(B[boxname], "front", 3, y, color)
        sk.pxf(B[boxname], "front", 4, y, shade(color, 1.25))

def _placket(sk, B, color):
    sk.rect(B["torso"], "front", 3, 1, 2, 10, color, tex=False)

def _tie(sk, B, color):
    t = B["torso"]
    sk.rect(t, "front", 3, 1, 2, 1, shade(color, 0.85), tex=False)  # simpul
    sk.rect(t, "front", 3, 2, 2, 5, color, tex=False)
    sk.pxf(t, "front", 3, 7, color); sk.pxf(t, "front", 4, 7, shade(color, 0.85))
    sk.pxf(t, "front", 3, 4, EMAS)  # jepit dasi

def _open_jacket(sk, B, color, lapel=None, rows=12):
    j = B["jacket"]
    lapel = lapel or shade(color, 1.18)
    sk.rect(j, "front", 0, 0, 2, rows, color)
    sk.rect(j, "front", 6, 0, 2, rows, color)
    sk.rect(j, "front", 2, 5, 1, rows - 5, color, tex=False)
    sk.rect(j, "front", 5, 5, 1, rows - 5, color, tex=False)
    sk.rect(j, "back", 0, 0, 8, rows, color)
    for face in ("west", "east"):
        sk.rect(j, face, 0, 0, 4, rows, color)
    # Lapel diagonal + kantong + kancing jaket.
    for i in range(5):
        sk.pxf(j, "front", 2, i, lapel); sk.pxf(j, "front", 5, i, lapel)
    sk.hline(j, "front", 0, 9, 2, shade(color, 0.8))
    sk.hline(j, "front", 6, 9, 2, shade(color, 0.8))
    sk.pxf(j, "front", 2, 7, EMAS); sk.pxf(j, "front", 5, 7, EMAS)
    sk.hline(j, "back", 0, rows - 1, 8, shade(color, 0.8))

def _apron(sk, B, color, bib_top=2, pocket=True):
    j = B["jacket"]
    strap = shade(color, 0.85)
    sk.rect(j, "front", 2, bib_top, 4, 3, color)          # dada celemek
    sk.rect(j, "front", 1, 5, 6, 7, color)                # badan celemek
    sk.vline(j, "front", 2, 0, bib_top, strap)            # tali leher
    sk.vline(j, "front", 5, 0, bib_top, strap)
    sk.hline(j, "front", 1, 11, 6, shade(color, 0.82))    # kelim
    if pocket:
        sk.rect(j, "front", 2, 8, 4, 3, shade(color, 0.92), tex=False)
        sk.hline(j, "front", 2, 8, 4, shade(color, 0.75))
        sk.vline(j, "front", 3, 9, 2, shade(color, 0.8))
    # Tali bahu + tali pinggang + simpul di belakang (bersih, terbaca).
    sk.vline(j, "back", 2, 0, 7, strap)
    sk.vline(j, "back", 5, 0, 7, strap)
    sk.hline(j, "back", 0, 7, 8, strap)
    sk.rect(j, "back", 3, 8, 2, 2, strap, tex=False)
    for face in ("west", "east"):
        sk.rect(j, face, 1, 5, 2, 7, color)

def _hijab_drape(sk, B, color):
    """Jatuhan kerudung di dada/punggung (overlay torso)."""
    j = B["jacket"]
    sk.rect(j, "front", 0, 0, 8, 2, color)
    sk.rect(j, "front", 1, 2, 6, 1, color, tex=False)
    sk.rect(j, "front", 2, 3, 4, 1, color, tex=False)
    sk.pxf(j, "front", 3, 4, color); sk.pxf(j, "front", 4, 4, color)
    sk.rect(j, "back", 0, 0, 8, 6, color)
    sk.hline(j, "back", 0, 6, 8, shade(color, 0.85))
    for face in ("west", "east"):
        sk.rect(j, face, 0, 0, 4, 5, color)
    for (x, y) in ((1, 1), (6, 2), (3, 3)):
        sk.pxf(j, "front", x, y, mix(color, EMAS, 0.5))

def _diamond_band(sk, B, face, y, base, motif):
    sk.hline(B["torso"], face, 0, y, 8, base)
    sk.hline(B["torso"], face, 0, y + 1, 8, base)
    for x in (1, 4, 6):
        sk.pxf(B["torso"], face, x, y, motif)
        sk.pxf(B["torso"], face, x, y + 1, shade(motif, 0.85))

def draw_torso(sk, B, s):
    t, j = B["torso"], B["jacket"]
    top, accent, skin = s["top"], s["accent"], s["skin"]
    sk.fill(t, top)
    p = s["pattern"]
    _collar_hem(sk, B, s, shade(top, 0.85))
    # Leher kulit di kerah depan (kecuali turtleneck/kerudung/chef scarf).
    if p not in ("designer", "hijab-blouse", "amplang", "chef"):
        sk.rect(t, "front", 3, 0, 2, 1, skin, tex=False)

    if p == "overshirt":            # avatar pria: kemeja luar terbuka + kaos krem
        sk.rect(t, "front", 2, 1, 4, 10, KREM)
        sk.pxf(t, "front", 3, 4, TERA); sk.pxf(t, "front", 4, 4, TERA)  # motif kaos
        sk.pxf(t, "front", 3, 5, MUSTARD); sk.pxf(t, "front", 4, 5, MUSTARD)
        _open_jacket(sk, B, top)
        sk.hline(t, "front", 0, 10, 8, KAYU_G)             # ikat pinggang
        sk.rect(t, "front", 3, 10, 2, 1, KUNINGAN, tex=False)
    elif p == "cardigan":           # avatar wanita
        sk.rect(t, "front", 2, 1, 4, 10, KREM)
        _diamond_band(sk, B, "front", 6, KREM, TERA)
        _open_jacket(sk, B, shade(TERA, 0.92), lapel=MUSTARD)
    elif p == "hijab-blouse":       # pedagang galeri
        _placket(sk, B, shade(top, 0.94)); _buttons(sk, B, PLUM)
        _diamond_band(sk, B, "front", 9, PLUM_G, EMAS)     # ban tenun pinggang
        _diamond_band(sk, B, "back", 9, PLUM_G, EMAS)
        _hijab_drape(sk, B, s["hijab"])
        sk.pxf(j, "front", 5, 6, EMAS); sk.pxf(j, "front", 2, 6, PLUM)  # bros
    elif p == "suit":               # bankir
        sk.rect(t, "front", 2, 1, 4, 10, PUTIH)
        _tie(sk, B, accent)
        _open_jacket(sk, B, top, lapel=shade(top, 1.3))
        sk.rect(j, "front", 0, 3, 2, 1, EMAS, tex=False)   # papan nama
        sk.pxf(j, "front", 6, 4, KREM)                     # sapu tangan saku
    elif p == "mentor":
        sk.rect(t, "front", 2, 1, 4, 10, KREM)
        _tie(sk, B, accent)
        _open_jacket(sk, B, top, lapel=shade(top, 1.25))
        sk.pxf(j, "front", 6, 4, EMAS)
        sk.hline(j, "front", 0, 8, 2, shade(top, 0.75))    # saku buku catatan
    elif p == "polo-lanyard":       # panitia arena
        sk.hline(t, "front", 2, 1, 4, KREM)                # kerah polo
        sk.hline(t, "front", 0, 4, 8, KREM)                # garis dada
        sk.hline(t, "back", 0, 4, 8, KREM)
        for i in range(4):                                 # lanyard V
            sk.pxf(t, "front", 2 + (i // 2), 2 + i, TINTA)
            sk.pxf(t, "front", 5 - (i // 2), 2 + i, TINTA)
        sk.rect(t, "front", 3, 6, 2, 3, PUTIH, tex=False)  # kartu panitia
        sk.hline(t, "front", 3, 6, 2, EMAS)
        sk.pxf(t, "front", 3, 8, TEAL); sk.pxf(t, "front", 4, 8, TEAL)
        sk.rect(j, "front", 0, 0, 1, 12, shade(top, 0.88), tex=False)  # panel sisi
        sk.rect(j, "front", 7, 0, 1, 12, shade(top, 0.88), tex=False)
        sk.rect(j, "back", 2, 5, 4, 4, KREM, tex=False)    # papan nama belakang
        sk.hline(j, "back", 2, 6, 4, TERA_G)
        sk.hline(j, "back", 3, 7, 2, TEAL)
    elif p == "courier":            # kurir: rompi reflektif + ransel belakang
        _placket(sk, B, shade(top, 0.88)); _buttons(sk, B, PERAK)
        sk.rect(j, "front", 0, 1, 3, 11, MUSTARD)
        sk.rect(j, "front", 5, 1, 3, 11, MUSTARD)
        for y in (4, 8):                                   # strip reflektif perak
            sk.hline(j, "front", 0, y, 8, PERAK)
            sk.hline(j, "front", 0, y + 1, 8, shade(PERAK, 0.85))
            for face in ("west", "east"):
                sk.hline(j, face, 0, y, 4, PERAK)
        for face in ("west", "east"):
            sk.rect(j, face, 0, 1, 4, 11, MUSTARD)
        sk.rect(j, "back", 1, 2, 6, 8, TERA)               # ransel paket
        sk.rect(j, "back", 1, 2, 6, 2, TERA_G, tex=False)  # tutup ransel
        sk.hline(j, "back", 1, 7, 6, PERAK)
        sk.pxf(j, "back", 3, 5, KREM); sk.pxf(j, "back", 4, 5, KREM)
        sk.pxf(j, "back", 3, 6, KREM); sk.pxf(j, "back", 4, 6, KREM)
        sk.rect(j, "front", 0, 6, 2, 2, shade(MUSTARD, 0.88), tex=False)  # saku
    elif p == "designer":
        sk.hline(t, "front", 2, 0, 4, shade(top, 1.15))    # turtleneck
        sk.hline(t, "front", 2, 1, 4, shade(top, 1.05))
        for i in range(7):                                 # meteran kain diagonal
            x, y = 1 + i, 3 + i
            if x < 8 and y < 12:
                sk.pxf(t, "front", x, y, MUSTARD)
                if i % 2 == 0:
                    sk.pxf(t, "front", x, y - 1, shade(MUSTARD, 0.8))
        sk.rect(j, "front", 0, 9, 8, 3, PLASTER)           # celemek pendek desainer
        sk.hline(j, "front", 0, 9, 8, EMAS)
        sk.rect(j, "front", 5, 10, 2, 2, PLUM, tex=False)
        sk.pxf(j, "front", 1, 10, PERAK)                   # gunting kecil (kilau)
        sk.rect(j, "back", 0, 9, 8, 3, PLASTER)
    elif p == "tenun":              # pengrajin: selempang tenun diagonal
        _placket(sk, B, shade(top, 1.1)); _buttons(sk, B, KAYU)
        for i in range(8):                                 # selempang motif belah ketupat
            x, y = i, 9 - i
            if 2 <= y < 11:
                sk.pxf(j, "front", x, y, C("#8A6AA0"))
                sk.pxf(j, "front", x, y + 1, PLUM)
                if i % 2 == 1:
                    sk.pxf(j, "front", x, y, EMAS)
                    sk.pxf(j, "front", x, y + 1, EMAS)
            yb = 3 + i
            if yb < 11:
                sk.pxf(j, "back", x, yb, PLUM)
                sk.pxf(j, "back", x, yb + 1, PLUM_G)
        _diamond_band(sk, B, "front", 10, TEAL_G, EMAS)
        _diamond_band(sk, B, "back", 10, TEAL_G, EMAS)
        sk.rect(j, "front", 0, 5, 2, 3, shade(top, 0.85), tex=False)  # saku benang
        sk.pxf(j, "front", 0, 5, MERAH); sk.pxf(j, "front", 1, 5, MUSTARD)
    elif p == "barista":
        _placket(sk, B, shade(top, 0.94)); _buttons(sk, B, KAYU_G)
        sk.pxf(t, "front", 3, 1, TERA); sk.pxf(t, "front", 4, 1, TERA)  # syal leher
        sk.pxf(t, "front", 3, 2, TERA_G); sk.pxf(t, "front", 4, 2, TERA_G)
        _apron(sk, B, s["apron"])
        sk.pxf(j, "front", 4, 3, KREM)                     # logo cangkir sederhana
        sk.pxf(j, "front", 3, 4, KREM); sk.pxf(j, "front", 4, 4, KREM)
    elif p == "amplang":
        _placket(sk, B, shade(top, 0.9)); _buttons(sk, B, KAYU_G)
        _apron(sk, B, s["apron"], bib_top=4)
        for (x, y) in ((3, 6), (4, 7), (3, 7)):            # motif ikan abstrak di celemek
            sk.pxf(j, "front", x, y, TERA)
        _hijab_drape(sk, B, s["hijab"])
    elif p == "dock":               # penjaga dermaga: rompi pelampung
        _placket(sk, B, shade(top, 1.12)); _buttons(sk, B, PERAK)
        sk.rect(j, "front", 0, 1, 3, 10, TERA)
        sk.rect(j, "front", 5, 1, 3, 10, TERA)
        sk.rect(j, "back", 0, 1, 8, 10, TERA)
        for face in ("west", "east"):
            sk.rect(j, face, 0, 1, 4, 10, TERA)
        for y in (4, 8):                                   # tali + gesper perak
            sk.hline(j, "front", 0, y, 8, TINTA)
            sk.hline(j, "back", 0, y, 8, TINTA)
            sk.rect(j, "front", 3, y, 2, 1, PERAK, tex=False)
        sk.hline(j, "front", 0, 2, 3, PERAK)               # strip bahu reflektif
        sk.hline(j, "front", 5, 2, 3, PERAK)
        sk.rect(j, "front", 6, 6, 2, 1, EMAS, tex=False)   # lencana
    elif p == "teacher":
        sk.rect(t, "front", 2, 1, 4, 10, KREM)
        _diamond_band(sk, B, "front", 5, KREM, SAGE_G)
        _open_jacket(sk, B, top, lapel=SAGE_T)
        sk.pxf(j, "front", 1, 3, EMAS)                     # bros
        sk.rect(j, "front", 6, 7, 1, 3, PUTIH, tex=False)  # pulpen di saku
    elif p == "technician":
        _placket(sk, B, shade(top, 0.88)); _buttons(sk, B, PERAK)
        for x0 in (0, 6):                                  # saku dada berkancing
            sk.rect(t, "front", x0, 3, 2, 3, shade(top, 0.92), tex=False)
            sk.hline(t, "front", x0, 3, 2, shade(top, 0.75))
            sk.pxf(t, "front", x0 + (1 if x0 == 0 else 0), 4, MUSTARD)
        sk.hline(t, "front", 0, 2, 8, MUSTARD)             # garis kerja
        sk.hline(t, "back", 0, 2, 8, MUSTARD)
        sk.rect(j, "front", 0, 10, 8, 2, KAYU_G)           # sabuk perkakas
        sk.rect(j, "back", 0, 10, 8, 2, KAYU_G)
        for face in ("west", "east"):
            sk.rect(j, face, 0, 10, 4, 2, KAYU_G)
        sk.rect(j, "front", 0, 10, 2, 2, KAYU, tex=False)  # kantong alat
        sk.rect(j, "front", 6, 10, 2, 2, KAYU, tex=False)
        sk.pxf(j, "front", 3, 10, PERAK); sk.pxf(j, "front", 4, 10, PERAK)  # gesper
        sk.pxf(j, "front", 1, 9, PERAK)                    # kunci pas menyembul
    elif p == "farmer":
        for x in (1, 4, 6):                                # kemeja kotak-kotak
            sk.vline(t, "front", x, 1, 10, shade(top, 0.82))
            sk.vline(t, "back", x, 1, 10, shade(top, 0.82))
        for y in (3, 6, 9):
            sk.hline(t, "front", 0, y, 8, mix(top, KREM, 0.35))
            sk.hline(t, "back", 0, y, 8, mix(top, KREM, 0.35))
        _placket(sk, B, shade(top, 0.95)); _buttons(sk, B, KAYU_G)
        for x0 in (1, 6):                                  # suspender
            sk.rect(j, "front", x0, 1, 1, 10, KAYU_G, tex=False)
            sk.rect(j, "back", x0, 1, 1, 10, KAYU_G, tex=False)
        sk.hline(j, "front", 0, 11, 8, KAYU_G)
        sk.rect(j, "front", 5, 5, 2, 2, shade(top, 0.9), tex=False)  # saku biji
        sk.pxf(j, "front", 5, 5, EMAS); sk.pxf(j, "front", 6, 5, EMAS)
    elif p == "chef":
        sk.rect(t, "front", 2, 1, 4, 2, MERAH, tex=False)  # syal leher koki
        sk.rect(t, "front", 3, 3, 2, 2, TERA_G, tex=False)
        for y in range(4, 11, 2):                          # kancing ganda
            sk.pxf(t, "front", 2, y, TINTA); sk.pxf(t, "front", 5, y, TINTA)
        sk.vline(t, "front", 3, 4, 7, shade(top, 0.9))
        sk.vline(t, "front", 4, 4, 7, shade(top, 0.9))
        _apron(sk, B, s["apron"], bib_top=7, pocket=True)
        sk.hline(j, "front", 1, 7, 6, TERA)                # tali pinggang celemek
        sk.hline(j, "front", 1, 11, 6, shade(PASIR, 0.8))
    else:  # buttons generik
        _placket(sk, B, shade(top, 0.92)); _buttons(sk, B, accent)

# ------------------------------------------------------------------ lengan & kaki
def draw_arm(sk, B, s, side):
    box, over = B[side + "arm"], B[side + "sleeve"]
    _, _, w, _, _ = box
    skin, top = s["skin"], s["top"]
    # Warna lengan mengikuti pakaian luar bila ada.
    sleeve_color = {"overshirt": SAGE_G, "cardigan": shade(TERA, 0.92),
                    "suit": NAVY, "mentor": PLUM_G, "teacher": C("#5E8C4F"),
                    "courier": TEAL, "dock": NAVY}.get(s["pattern"], top)
    if s["pattern"] in ("hijab-blouse",):
        sleeve_color = C("#7A5A8C")  # lengan blus plum, kontras dari badan krem
    length = {"short": 5, "three": 8, "long": 10}[s["sleeve"]]
    sk.fill(box, skin)
    for face in ("west", "front", "east", "back"):
        _, _, fw, _ = face_rect(box, face)
        sk.rect(box, face, 0, 0, fw, length, sleeve_color)
        sk.hline(box, face, 0, length - 1, fw, shade(sleeve_color, 0.8))  # manset
        sk.hline(box, face, 0, 11, fw, shade(skin, 0.9))                  # ujung jari
        sk.vline(box, face, 0, length, 12 - length, shade(skin, 0.92))
    sk.fill(box, sleeve_color, faces=("top",))
    sk.fill(box, shade(skin, 0.85), faces=("bottom",))
    # Overlay lengan: volume jaket/rompi atau manset; tangan tetap terbuka.
    over_len = {"short": 4, "three": 7, "long": 9}[s["sleeve"]]
    if s["pattern"] == "courier":
        for face in ("west", "front", "east", "back"):
            _, _, fw, _ = face_rect(over, face)
            sk.rect(over, face, 0, 0, fw, over_len, MUSTARD)
            sk.hline(over, face, 0, 4, fw, PERAK)
    elif s["pattern"] == "dock":
        for face in ("west", "front", "east", "back"):
            _, _, fw, _ = face_rect(over, face)
            sk.rect(over, face, 0, 0, fw, 4, TERA)
            sk.hline(over, face, 0, 2, fw, PERAK)
    else:
        for face in ("west", "front", "east", "back"):
            _, _, fw, _ = face_rect(over, face)
            sk.rect(over, face, 0, 0, fw, over_len, shade(sleeve_color, 1.04))
            sk.hline(over, face, 0, over_len - 1, fw, shade(sleeve_color, 0.82))
    sk.fill(over, shade(sleeve_color, 1.04), faces=("top",))

def draw_leg(sk, B, s, side):
    box, over = B[side + "leg"], B[side + "pants"]
    bottom, shoe, skin = s["bottom"], s["shoe"], s["skin"]
    if s["leg"] == "skirt":
        sk.fill(box, skin)
        for face in ("west", "front", "east", "back"):
            sk.rect(box, face, 0, 0, 4, 8, bottom)                 # rok panjang
            sk.hline(box, face, 0, 7, 4, shade(bottom, 0.8))       # kelim
            sk.pxf(box, face, 1, 6, mix(bottom, EMAS, 0.5))        # motif kelim
            sk.pxf(box, face, 2, 6, mix(bottom, EMAS, 0.35))
            sk.rect(box, face, 0, 10, 4, 2, shoe)                  # sepatu
            sk.hline(box, face, 0, 10, 4, shade(shoe, 1.2))
        sk.fill(box, bottom, faces=("top",))
        # Overlay kelim rok (transparan di betis/sepatu).
        for face in ("west", "front", "east", "back"):
            sk.rect(over, face, 0, 5, 4, 3, shade(bottom, 1.05))
            sk.hline(over, face, 0, 7, 4, mix(bottom, EMAS, 0.45))
    else:
        sk.fill(box, bottom)
        for face in ("west", "front", "east", "back"):
            sk.vline(box, face, 0, 0, 10, shade(bottom, 0.88))     # jahitan sisi
            sk.hline(box, face, 0, 9, 4, shade(bottom, 0.82))      # lipatan celana
            sk.rect(box, face, 0, 10, 4, 2, shoe)
            sk.hline(box, face, 0, 10, 4, shade(shoe, 1.25))       # kilau sepatu
            sk.hline(box, face, 0, 11, 4, shade(shoe, 0.7))        # sol
        sk.pxf(box, "front", 0, 1, shade(bottom, 0.8))             # saku celana
        sk.pxf(box, "front", 3, 1, shade(bottom, 0.8))
        # Overlay celana: manset + detail peran.
        for face in ("west", "front", "east", "back"):
            sk.rect(over, face, 0, 8, 4, 2, shade(bottom, 1.06))
        if s["pattern"] == "courier":
            for face in ("west", "front", "east", "back"):
                sk.hline(over, face, 0, 8, 4, PERAK)
        if s["pattern"] in ("technician", "farmer"):
            sk.rect(over, "front", 1, 5, 2, 3, shade(bottom, 0.85), tex=False)  # tambalan lutut
    # Celemek panjang menjuntai ke paha depan.
    if s["pattern"] in ("barista", "chef", "amplang") and s["apron"]:
        sk.rect(over, "front", 0, 0, 4, 5, s["apron"])
        sk.hline(over, "front", 0, 4, 4, shade(s["apron"], 0.82))
    sk.fill(box, shade(shoe, 0.55), faces=("bottom",))             # sol bawah

def build_skin(s):
    sk = Skin(s["id"])
    B = boxes(s["model"])
    draw_head(sk, B, s)
    draw_torso(sk, B, s)
    draw_arm(sk, B, s, "r"); draw_arm(sk, B, s, "l")
    draw_leg(sk, B, s, "r"); draw_leg(sk, B, s, "l")
    return sk.px

# ------------------------------------------------------------------ contact sheet
FONT = {
    "A": (".#.", "#.#", "###", "#.#", "#.#"), "B": ("##.", "#.#", "##.", "#.#", "##."),
    "C": (".##", "#..", "#..", "#..", ".##"), "D": ("##.", "#.#", "#.#", "#.#", "##."),
    "E": ("###", "#..", "##.", "#..", "###"), "F": ("###", "#..", "##.", "#..", "#.."),
    "G": (".##", "#..", "#.#", "#.#", ".#."), "H": ("#.#", "#.#", "###", "#.#", "#.#"),
    "I": ("###", ".#.", ".#.", ".#.", "###"), "J": ("..#", "..#", "..#", "#.#", ".#."),
    "K": ("#.#", "#.#", "##.", "#.#", "#.#"), "L": ("#..", "#..", "#..", "#..", "###"),
    "M": ("#.#", "###", "###", "#.#", "#.#"), "N": ("#.#", "###", "###", "#.#", "#.#"),
    "O": (".#.", "#.#", "#.#", "#.#", ".#."), "P": ("##.", "#.#", "##.", "#..", "#.."),
    "Q": (".#.", "#.#", "#.#", "##.", ".##"), "R": ("##.", "#.#", "##.", "#.#", "#.#"),
    "S": (".##", "#..", ".#.", "..#", "##."), "T": ("###", ".#.", ".#.", ".#.", ".#."),
    "U": ("#.#", "#.#", "#.#", "#.#", ".#."), "V": ("#.#", "#.#", "#.#", "#.#", ".#."),
    "W": ("#.#", "#.#", "###", "###", "#.#"), "X": ("#.#", "#.#", ".#.", "#.#", "#.#"),
    "Y": ("#.#", "#.#", ".#.", ".#.", ".#."), "Z": ("###", "..#", ".#.", "#..", "###"),
    " ": ("...", "...", "...", "...", "..."), "-": ("...", "...", "###", "...", "..."),
    "/": ("..#", "..#", ".#.", "#..", "#.."),
}

def _front(pixels, box):
    fx, fy, fw, fh = face_rect(box, "front")
    return [[pixels[fy + y][fx + x] for x in range(fw)] for y in range(fh)]

def _paste(dst, src, ox, oy):
    for y, row in enumerate(src):
        for x, c in enumerate(row):
            if c[3] > 0:
                dst[oy + y][ox + x] = c

def front_figure(pixels, model):
    """Rakit tampang depan 16x32: kepala+badan+lengan+kaki, overlay di atas base."""
    B = boxes(model)
    fig = [[TRANSPARENT] * 16 for _ in range(32)]
    aw = 3 if model == "slim" else 4
    _paste(fig, _front(pixels, B["rarm"]), 4 - aw, 8)
    _paste(fig, _front(pixels, B["rsleeve"]), 4 - aw, 8)
    _paste(fig, _front(pixels, B["larm"]), 12, 8)
    _paste(fig, _front(pixels, B["lsleeve"]), 12, 8)
    _paste(fig, _front(pixels, B["rleg"]), 4, 20)
    _paste(fig, _front(pixels, B["rpants"]), 4, 20)
    _paste(fig, _front(pixels, B["lleg"]), 8, 20)
    _paste(fig, _front(pixels, B["lpants"]), 8, 20)
    _paste(fig, _front(pixels, B["torso"]), 4, 8)
    _paste(fig, _front(pixels, B["jacket"]), 4, 8)
    _paste(fig, _front(pixels, B["head"]), 4, 0)
    _paste(fig, _front(pixels, B["hat"]), 4, 0)
    return fig

def _text(img, x, y, text, color, scale=2):
    cx = x
    for ch in text.upper():
        glyph = FONT.get(ch, FONT[" "])
        for gy, row in enumerate(glyph):
            for gx, bit in enumerate(row):
                if bit == "#":
                    for dy in range(scale):
                        for dx in range(scale):
                            img[y + gy * scale + dy][cx + gx * scale + dx] = color
        cx += 4 * scale
    return cx - x - scale

def contact_sheet(skins):
    cols, scale = 4, 8
    cell_w, cell_h = 168, 308
    rows = (len(skins) + cols - 1) // cols
    W, H = cols * cell_w, rows * cell_h
    img = [[C("#EFE7D3")] * W for _ in range(H)]
    for i, (s, pixels) in enumerate(skins):
        cx, cy = (i % cols) * cell_w, (i // cols) * cell_h
        card = C("#FBF7EA") if i % 2 == 0 else C("#F3EAD2")
        for y in range(cy + 6, cy + cell_h - 6):
            for x in range(cx + 6, cx + cell_w - 6):
                img[y][x] = card
        fig = front_figure(pixels, s["model"])
        ox, oy = cx + (cell_w - 16 * scale) // 2, cy + 12
        # Bayangan tanah sederhana.
        for y in range(oy + 32 * scale, oy + 32 * scale + 6):
            for x in range(ox + 18, ox + 16 * scale - 18):
                img[y][x] = C("#D8CBA9")
        for fy in range(32):
            for fx in range(16):
                c = fig[fy][fx]
                if c[3] == 0:
                    continue
                for dy in range(scale):
                    for dx in range(scale):
                        img[oy + fy * scale + dy][ox + fx * scale + dx] = c
        label = s["name"].upper()
        tw = len(label) * 8 - 2
        _text(img, cx + (cell_w - tw) // 2, cy + cell_h - 34, label, C("#2A2233"))
        sub = s["model"].upper()
        _text(img, cx + (cell_w - (len(sub) * 8 - 2)) // 2,
              cy + cell_h - 20, sub, C("#6B5A44"), scale=1)
    return img, W, H

# ------------------------------------------------------------------ validasi
def validate(path, model):
    pixels, w, h = read_png_rgba(path)
    assert (w, h) == (64, 64), f"{path}: {w}x{h}, harus 64x64"
    assert os.path.getsize(path) > 200, f"{path}: berkas terlalu kecil/kosong"
    B = boxes(model)
    for name in ("head", "torso", "rarm", "larm", "rleg", "lleg"):
        for face in ("top", "bottom", "west", "front", "east", "back"):
            fx, fy, fw, fh = face_rect(B[name], face)
            for y in range(fy, fy + fh):
                for x in range(fx, fx + fw):
                    assert pixels[y][x][3] == 255, \
                        f"{path}: base {name}/{face} tidak opak di ({x},{y})"
    overlay_alpha = []
    for name in ("hat", "jacket", "rsleeve", "lsleeve", "rpants", "lpants"):
        for face in ("top", "bottom", "west", "front", "east", "back"):
            fx, fy, fw, fh = face_rect(B[name], face)
            overlay_alpha += [pixels[y][x][3]
                              for y in range(fy, fy + fh) for x in range(fx, fx + fw)]
    assert 0 in overlay_alpha, f"{path}: overlay tidak punya transparansi"
    assert 255 in overlay_alpha, f"{path}: overlay kosong"
    # Muka depan overlay tidak boleh menutup mata (baris mata kepala).
    hx, hy, _, _ = face_rect(B["hat"], "front")
    for x in (1, 2, 5, 6):
        assert pixels[hy + 3][hx + x][3] == 0, f"{path}: overlay menutup mata"
    return {"overlay_transparan": overlay_alpha.count(0),
            "overlay_opak": overlay_alpha.count(255),
            "bytes": os.path.getsize(path)}

README = """# Skin bawaan orisinal — Entrepreneur World

Skin karakter bawaan game, digambar prosedural dari nol oleh
`tools/generate_skins.py` (Python stdlib saja, deterministik). Wajah,
rambut/kerudung/peci/topi, dan pakaian per peran adalah desain orisinal
proyek dengan palet sendiri; tidak meniru Steve/Alex, skin Mojang,
Marketplace, atau pihak ketiga mana pun, dan tidak ada piksel yang disalin
dari skin mana pun. Format berkas mengikuti layout UV skin 64x64 modern
(base + overlay) supaya kompatibel dengan renderer voxel proyek.

## Isi

`manifest.json` mendaftar tiap berkas, nama, peran, dan model
(`classic` lengan lebar 4 / `slim` lengan lebar 3). `contact-sheet.png`
adalah preview tampang depan (kepala+badan+lengan+kaki, overlay di atas
base) untuk penilaian visual.

## Layout UV (origin box)

| Bagian | Base | Overlay |
|---|---|---|
| Kepala | (0,0) 8x8x8 | hat (32,0) |
| Torso | (16,16) 8x4x12 | jacket (16,32) |
| Lengan kanan | (40,16) | sleeve (40,32) |
| Kaki kanan | (0,16) 4x4x12 | pants (0,32) |
| Kaki kiri | (16,48) | pants (0,48) |
| Lengan kiri | (32,48) | sleeve (48,48) |

Rumus muka box `(u,v,w,d,h)`: top `(u+d,v,w×d)`, bottom `(u+d+w,v,w×d)`,
west `(u,v+d,d×h)`, front `(u+d,v+d,w×h)`, east `(u+d+w,v+d,d×h)`,
back `(u+d+w+d,v+d,w×h)`. Lengan classic `w=4,d=4,h=12`; slim `w=3,d=4,h=12`.
Base layer opak penuh; overlay memakai transparansi (mis. muka tetap
terbuka, tangan/betis tidak tertutup).

## Regenerasi & validasi

```
python3 tools/generate_skins.py
```

Skrip menulis ulang semua PNG + manifest + contact sheet, lalu memvalidasi
baca-ulang tiap berkas: ukuran 64x64, base opak di semua region wajib,
overlay punya piksel transparan dan opak, overlay tidak menutup mata,
berkas tidak kosong. Kegagalan validasi membuat exit nonzero.

## Provenance & skin commission

Skin di folder ini adalah karya orisinal proyek dan boleh dipakai,
diubah, dan didistribusikan bersama game/LMS proyek ini (termasuk build
EXE/APK/WASM untuk member), dengan catatan provenance ini dipertahankan.

Skin custom hasil commission milik Fajar **belum** ada di folder ini dan
tidak diambil dari perangkatnya. Fajar menyatakan skin commission tersebut
mempunyai hak pakai penuh untuk proyek Entrepreneur World; bila berkasnya
dikirim oleh Fajar, skin itu dapat diintegrasikan sebagai skin bawaan
sesuai pernyataan hak pakai penuh tersebut, dengan nama pembuat/atribusi
dicatat di sini dan di `../ASSET_LICENSES.md` bila ia memberikannya.
Skin commission/Marketplace/pihak ketiga lain tidak dibundel tanpa
provenance dan izin eksplisit yang tercatat.
"""

def main():
    os.makedirs(OUT, exist_ok=True)
    manifest, skins, report = [], [], []
    for s in CHARACTERS:
        pixels = build_skin(s)
        fname = s["id"] + ".png"
        path = os.path.join(OUT, fname)
        write_png(path, pixels, 64, 64)
        v = validate(path, s["model"])
        skins.append((s, pixels))
        manifest.append({
            "file": fname, "name": s["name"], "role": s["role"],
            "model": s["model"], "size": "64x64", "original": True,
            "generator": "tools/generate_skins.py",
            "sha256": hashlib.sha256(open(path, "rb").read()).hexdigest(),
        })
        report.append((fname, s["model"], v))
    with open(os.path.join(OUT, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump({"format": "skin-64x64-modern-base-overlay",
                   "count": len(manifest), "skins": manifest},
                  f, ensure_ascii=False, indent=2)
        f.write("\n")
    img, W, H = contact_sheet(skins)
    write_png(os.path.join(OUT, "contact-sheet.png"), img, W, H)
    with open(os.path.join(OUT, "README.md"), "w", encoding="utf-8") as f:
        f.write(README)
    for fname, model, v in report:
        print(f"OK {fname:28s} {model:7s} {v['bytes']:6d}B "
              f"overlay transparan={v['overlay_transparan']} opak={v['overlay_opak']}")
    print(f"Total {len(report)} skin 64x64 valid; contact-sheet {W}x{H}; "
          f"manifest.json + README.md tertulis di {OUT}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
