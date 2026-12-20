# Milestone 14 — Pintu 1×2 Minecraft, Teks Papan Tanda, Alpha Aset (20 Desember 2026)

Status: **terbukti di mesin build CI** (fmt + test + clippy + WASM +
EXE + APK + e2e LMS), **belum teruji di PC Fajar / Samsung Fajar**.
Hasil uji perangkat Fajar tetap penentu akhir.

## Cakupan

### 1. Pintu base model Minecraft (prioritas 2)

- Bukaan **1 kolom × 2 tinggi** (standar Minecraft), bukan custom
  2×3: `bangunan_tinggi` membuka 1×2, kusen di px±1 y<3, keset/gudang
  trim 3-wide px±1.
- Blokstate `facing` + `hinge` per sel daun (`ArahPintu`,
  `EngselPintu`, `StatePintu` di `pintu_state`, dibersihkan saat
  `taruh` menimpa). Engsel parity `pintu_x % 2 == 0 → Kiri` (deterministik).
- Daun tertutup = slab 3/16 rata sisi hadap (UV proporsional);
  daun terbuka = strip 3/16 di tepi engsel, sisi lain kosong penuh
  (bisa dilewati). Split tile atas/bawah `y - y_dasar >= 1 → 64
  (oak_door_top) else 44 (oak_door_bottom)` seperti MC.
- `bersihkan_jalur_pintu` skip dz=0 (daun/kusen tidak dimakan).
  `toggel_pintu` re-mesh chunk sendiri; `pintu_terdekat` by1+2.0.
- Radius `jalan()` tes = **0,30** (identik AABB pemain gameplay
  0,6 blok = Minecraft) supaya jalur yang diuji = jalur sungguhan.

### 2. Teks papan tanda (prioritas 2)

- Font piksel **orisinal 5×7,50 glif** (`crates/game/src/font_teks.rs`,
  generator `tools/font_teks.py`) — bukan font Mojang.
- Region font **128×48 px di bawah baris blok pada atlas yang sama**
  (tinggi atlas 288 → 336 px): satu tekstur, satu mesh, satu
  material — tidak menambah drawcall. `uv_tile` + konstanta shader
  grid air/goyangan diperbarui `9.0 → 10.5` (336/32) di GLSL &
  Metal, dijaga assertion konsistensi.
- `tambah_teks_tanda`: quad glyph jenis shader 4 (cutout biner,
  bucket opak) di muka selatan **dan** utara papan, UV tidak
  terbalik dari kedua sisi;2 baris simetris, maksimum 8
  karakter/baris (maju 6 texel × muat lebar papan 1 blok).
- `pecah_label`: wrapping kata dulu, fallback karakter seperti
  tanda Minecraft; label:13 penanda distrik (nama `DISTRIK`),
  gudang, kampus, penunjuk plaza. Fallback prosedural tile43 jadi
  papan polos (garis cat palsu dihapus).

### 3. Alpha aset (prioritas 3)

- **Akar "daun/rumput belang"**: downscale rata-rata 2×2 (64→32)
  membuat garis 1-2 px jatuh ke alpha 64-127 → di bawah ambang
  cutout shader (`alpha < 0,5`) → texel dibuang → putus-putus.
  Perbaikan: `tiles_pack()` memakai **pooling sadar-alfa** (alpha =
  maksimum kotak, warna = rata-rata berbobot alpha). Kotak opak
  penuh identik dengan rata-rata lama → nol regresi tekstur opak.
- **Importer HD** (`region_ke_tile`): dari point-sample menjadi
  **box-average sadar-alfa** per sumbu yang >32 px — tangkai 1px
  anti-alias pack HD tidak lagi hilang; sumber ≤32 px tetap
  nearest (semua fixture tes lama tidak berubah).
- Quantisasi atlas terverifikasi boundary-safe (a=0 tetap 0,
  a≥128 tetap ≥128) — bukan penyebab alpha putus.

### 4. Audit kota (prioritas 4, pembuka) — SELESAI, koridor 0 offender

- Test `jalan_bebas_dari_bangunan_terpotong`: `bersihkan_koridor_jalan`
  kini merekam material bangunan (dinding/pintu/peti/tiang — bukan
  tanah/pohon) yang dimakan koridor ke `koridor_terpotong`; test
  mengembalikan daftar koordinat + kolom y-1..y+3 lewat anotasi CI →
  diagnosa "bangunan tepi jalan terpotong" tanpa screenshot.
- Perjalanan audit (run11 → run14): **56 → 32 → 2 → 0 offender**.
  Akar + fix:
  - **Gazebo** (2 klaster, 14 blok): tapak+offset tetap tanpa cek
    jalan — kini geser otomatis ke titik terdekat yang bebas
    (apron 1 blok, max ±10) atau dilewati.
  - **Layar besar kampus** (10): papan Screen menutup arteri utara
    — kini ber-celah di sel `di_jalan`/`di_trotoar`.
  - **Bangku Taman Kota (-16,-64)** (3): loop melewati bila tapak
    `bz..bz+2` kena jalan.
  - **Tumpukan peti/tong (90,40)** (2): guard `di_jalan`.
  - **Palem perkebunan (64,112)/(64,117)** (6) + pohon daftar:
    satu-satunya loop tanpa guard `di_jalan` — ditambahkan.
  - **Rumah Perkebunan (82..87,110..115)** (16): body menimpa
    jalan vertikal x87..89 — digeser ke (81..85,110..114), termasuk
    atap menjorok +1.
  - **Lapak**: cek bebas kini mencakup peti kiri (lx-1) & tong
    kanan (lx+3) di luar badan lapak.
  - **Perahu Pelabuhan timur** (2, sisa terakhir): tiang+layar
    (Terracotta hasil konversi CarpetRed) di y2..4 jatuh di cincin
    barat — perahu digeser cx+16 → cx+22; tiang lambung lolos
    audit karena selnya dianggap area jembatan (`inti_air`).
  - **Penanda**: tolak bila berdiri di tengah ruas jalan.
- Hasil run14: **0 material bangunan di koridor jalan** — jalan
  arteri/cincin/poros bebas dari dinding, tiang, peti, layar, dan
  pohon; vegetasi/lampu jalan sudah ber-guard sejak awal.

## Perbaikan tooling/CI

- `.gitattributes`: `binary-pack/*.b64.part* -text` (mencegah CRLF
  merusak `base64 -d`), `*.sh/*.ps1/*.mjs text eol=lf`,
  `*.png/*.wasm/*.apk/*.exe binary`.
- Job EXE memakai `binary-pack/restore-binary.ps1` (pwsh, tahan CRLF)
  dengan `try/catch` + `::error::`; `.gitignore` PNG hasil restore.
- Wrapper `cargo test` (`--test-threads=1`) + grep `-A6` → kegagalan
  test muncul sebagai **anotasi ::error::** (nama test + pesan assert
  `left:/right:`) — log runner tidak bisa diunduh dari sandbox.
- Anotasi `::notice` SHA-256 game.wasm / APK / paket EXE / zip
  Installer di tiap run hijau.

## Bukti CI (cahyunkk/lms-mc, branch arena/4d01ad14-lms-mc)

| Run | Commit | Isi | Hasil |
|---|---|---|---|
| 50585611664 | 15c3abf | pipeline awal | verify/wasm/apk/e2e ✓, exe ✗ (restore CRLF) |
| 50587780223 | b85d202 | refactor pintu | test gagal, anotasi generik |
| 50588424907 | 374f18d | wrapper anotasi | gagal `pintu_interior` (radius jalan) |
| 50589230751 | ecbffcc | radius0,30 | gagal `collision_celah` (assert0,34) |
| 50589546233 | d01d1c9 | pooling alpha pack | gagal assert lama (fix menyusul) |
| 50589652764 | dea251e | collision jalan r0,30 | **SUKSES semua job** |
| 50590101875 | de3c092 | **semua pintu+alpha** | **SUKSES semua job** |
| 50593339639 | 33f14e0 | papan tanda teks | gagal2 asumsi salah di test baru |
| 50593979286 | 32df70d | **perbaikan test+wrapper** | **SUKSES semua job** |
| 50594442389 | 60ff36b | audit koridor (temuan56 blok) | verify ✗ = temuan audit (by design) |
| 50595987444 | 3d2fc84 | gazebo geser + layar celah + penanda | verify ✗ (sisa32) |
| 50599191788 | cc9685e | bangku/peti/palem/pohon/rumah/lapak | verify ✗ (sisa2) |
| 50600028568 | 2fa6e5e | **perahu digeser — koridor0 offender** | **SUKSES semua job** |

Test game **79** (`#[test]`) + server **21** (20 `#[test]` +1
`#[tokio::test]`), `cargo fmt --check` dan `cargo clippy
--workspace --all-targets` lulus di CI.

## Verdict jujur

- **Terbukti di mesin build CI**: seluruh perubahan di atas —
  compile,79+21 test, clippy, build WASM/EXE/APK, e2e LMS
  (login→game→progres), paket + SHA-256 anotasi.
- **Belum teruji di PC Fajar**: EXE/Installer v0.13.4 batch ini.
- **Belum teruji di Samsung Fajar (SM-A155F)**: tampilan pintu
  baru, teks papan tanda, alpha daun/rumput hasil pooling, HUD.
- Belum ada perubahan gameplay online/multiplayer di milestone ini.

## Langkah berikutnya

1. ~~Perbaiki "material bangunan di jalan"~~ **SELESAI (run14 hijau,
   koridor0 offender)**.
2. Lanjut prioritas4 sisa (jembatan/dermaga/sungai/plaza/pasar
   bersih, spawn/fast travel kering, NPC, interior).
3. Prioritas2 sisa (blok custom lampu/layar/batu/dekorasi + audit
   varian), prioritas3 (tint oak + regenerasi aset — butuh numpy),
   lalu prioritas5-8: fisika/kamera sisa, HUD kontrol, online
   multiplayer server-authoritative, update map/kota Fajar.
4. Uji paket di PC + Samsung Fajar (penentu akhir).
