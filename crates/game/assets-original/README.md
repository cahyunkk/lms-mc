# Asset Pack Orisinal Entrepreneur World (Milestone 9)

Semua asset digambar prosedural dari nol oleh `tools/generate_assets.py`
(Python + PIL + numpy, seed deterministik per nama asset — jalankan ulang
menghasilkan berkas yang identik). Gunakan tekstur/model/suara/font/logo
Mojang atau pihak ketiga; lihat `ASSET_LICENSES.md`. Member tanpa
Minecraft tetap bisa main penuh dengan asset bawaan mojang.

Preview untuk dinilai: `preview/contact-sheet.png` (semua tile repeat
2×2 + ikon + karakter + palet) dan `preview/mock-plaza-iso.png`
(mock isometrik dari tile baru, bukan screenshot engine).

## Isi

| Folder | Isi |
|---|---|
| `tiles/` | 64 tile blok 64×64px (`00_…` s.d. `63_…`) |
| `atlas/` | atlas 8×8: `atlas-512.png`, `atlas-gutter-640.png` (sel 80px, gutter extrude 8px), dan varian `-quant` 256 warna |
| `ui/icons/` | 18 ikon 128×128 (koin, tas_belanja, grafik_usaha, misi, pin_peta, kompas, ransel, rumah_toko, pengaturan, suara, kamera, lompat, interaksi, lencana, buku, palu_bangun, daun, matahari) |
| `ui/` | `panel-9slice.png` 384×384, `button-{hijau,teal,plum,emas,merah,netral}.png` 384×128, `joystick-base/knob.png` 256×256 |
| `sky/` | `sky-gradient.png` 64×512, `cloud.png` 512×256, `sun.png` 512×512 |
| `characters/` | 6 peran NPC × wajah+torso 128×128 (pedagang, desainer, mentor, bankir, petani, pengrajin) |
| `palette.json`, `manifest.json` | palet + daftar berkas (ukuran, sha256, indeks tile) |

Teknik tile: digambar supersample 256px → downscale 64px (tepi
anti-aliased), value-noise fBm tileable untuk variasi bidang besar,
bevel per elemen (bata/genteng/paving/batu), variasi hue per elemen,
grain akhir sangat halus. Tile opak dijamin alpha 255 penuh; yang
beralpha hanya daun, kaca, air (218 rata), tanaman/bunga, overlay.

## 1. Integrasi atlas — opsi A (drop-in minimal)

Indeks tile 0–30 **sengaja sama semantiknya** dengan atlas lama
(`Block::tiles()` di `voxel.rs`), jadi mapping tidak berubah:

| Lama | Baru (indeks sama) | | Lama | Baru |
|---|---|---|---|---|
| 0 rumput atas | 0 `grass_top` | | 16 dinding ungu | 16 `wall_plum` |
| 1 sisi rumput | 1 `grass_side` | | 17 dinding teal | 17 `wall_teal` |
| 2 tanah | 2 `dirt` | | 18 emas | 18 `gold_block` |
| 3 batu | 3 `stone` | | 19 lampu | 19 `lamp` |
| 4 pasir | 4 `sand` | | 20–22 karpet | 20–22 karpet motif |
| 5 kulit kayu | 5 `log_side` | | 23 rak buku | 23 `bookshelf` |
| 6 ujung kayu | 6 `log_top` | | 24 layar | 24 `screen` |
| 7 daun | 7 `leaves` | | 25 tanaman | 25 `plant` |
| 8 papan | 8 `planks` | | 26/27 bunga | 26/27 bunga |
| 9 kaca | 9 `glass` | | 28/29 salju | 28/29 salju |
| 10 bata | 10 `brick` | | 30 kerikil | 30 `gravel` |
| 11 atap sirap | 11 `roof_clay` (genteng lengkung) | | | |
| 12 paving | 12 `paving` | | 13 air | 13 `water` |
| 14 cobble | 14 `cobble` | | 15 dinding putih | 15 `wall_cream` |

Perubahan engine minimal: ganti `buat_atlas()` prosedural dengan embed
PNG, `TILE_PX = 64`, tinggi atlas `8 * TILE_PX` (bukan 4 baris):

```rust
fn buat_atlas() -> Texture2D {
    let bytes = include_bytes!("../assets-original/atlas/atlas-512-quant.png");
    let tekstur = Texture2D::from_file_with_format(bytes, None);
    tekstur.set_filter(FilterMode::Nearest); // atau Linear, lihat opsi B
    tekstur
}
```

Pakai varian `-quant` (111 KiB) untuk embed: `game.wasm` M8 hanya
~517 KiB, atlas mentah 501 KiB akan menggandakannya. Decoder PNG
macroquad (crate `image`) membaca PNG palet 256 warna + transparansi.

## 2. Integrasi atlas — opsi B (disarankan: gutter + Linear)

`atlas-gutter-640-quant.png` (117 KiB): tiap tile 64px di tengah sel
80px dengan tepi di-extrude 8px, sehingga filter Linear tidak bleeding
antar tile. UV:

```rust
const SEL: f32 = 80.0; const GUTTER: f32 = 8.0; const ATLAS: f32 = 640.0;
fn uv_tile(tile: usize) -> (f32, f32, f32, f32) {
    let (kolom, baris) = ((tile % 8) as f32, (tile / 8) as f32);
    let u0 = (kolom * SEL + GUTTER + 0.5) / ATLAS;
    let u1 = (kolom * SEL + GUTTER + 63.5) / ATLAS;
    let v0 = (baris * SEL + GUTTER + 0.5) / ATLAS;
    let v1 = (baris * SEL + GUTTER + 63.5) / ATLAS;
    (u0, v0, u1, v1)
}
```

Catatan jujur: `Texture2D::set_filter` macroquad memaksa
`MipmapFilterMode::None`, jadi Linear tanpa mipmap tetap aliasing di
jarak jauh (lebih lembut dari Nearest, tapi tidak hilang). Mipmap
sungguhan butuh jalur miniquad mentah/material kustom — pekerjaan
engine terpisah. Uji A/B Nearest vs Linear+gutter di perangkat Fajar.

## 3. Tile baru 31–63 (usul pemakaian)

- **Anti-tiling variasi posisi** (hash `x,z` di mesher memilih tile):
  rumput 0/31 `grass_top_b`/32 `grass_top_c` (berbunga, jarang),
  paving 12/33 `paving_b` (aus berlumut), sisi rumput 1/63.
  Tambahan murah: putar UV 0/90/180/270° per hash untuk rumput, batu,
  pasir, kerikil, tanah.
- **Material kota/usaha**: 34 jalan tanah, 35 bata batu, 36 beton,
  37 aspal, 38 aspal marka, 39 seng gelombang, 43 papan gelap,
  44 bambu, 45 lantai terakota, 46 keramik teal, 56 batu pasir,
  57 marmer (bank), 58 dinding krem lis teal, 59 dinding sage,
  60 genteng glasir teal, 61 atap rumbia/nipah.
- **Lapak/toko**: 40–42 kain lapak merah/teal/mustard-krem (satu warna
  per lapak), 47 pintu, 48 jendela, 49 peti, 50/51 tong, 52 papan nama
  kosong (teks nama toko digambar engine di atasnya), 53 spanduk plum,
  54 lampion kertas, 55 daun palem.
- 62 `overlay_moss_cracks` alpha: decal lumut+retak untuk dinding/jalan
  tua (butuh pass decal/quad offset di engine; opsional).

Usul varian `Block` baru mengikuti pola yang ada (tiles atas/bawah/
samping), mis. `AwningRed => (40,40,40)`, `Door => (47,47,47)`,
`Window => (48,48,48)`, `Crate => (49,49,49)`,
`Barrel => (51,51,50)`, `Sign => (52,8,52)`, `Concrete => (36,36,36)`,
`Asphalt => (37,37,37)`, `Thatch => (61,61,61)`, dst. Pintu/jendela/
papan nama idealnya hanya di muka depan bangunan (butuh orientasi blok
atau penempatan khusus di builder dunia, bukan semua muka).

## 4. NPC, UI, langit

- **NPC**: jangan tempel wajah ke kubus (semua muka sama). Gambar kotak
  kepala warna rambut/kulit + quad bidang depan bertekstur
  `characters/<peran>-wajah.png`, torso serupa dengan
  `<peran>-torso.png`, lengan/kaki kotak warna dari palet. Itu mengubah
  NPC dari balok polos jadi orang yang terbaca dari jauh.
- **UI**: panel dari `panel-9slice.png` (gambar 9 potong atau stretch
  sederhana), tombol dari `button-*.png` + ikon 128px di kiri label,
  joystick dari sprite-nya. Sembunyikan kontrol sentuh di desktop dan
  kecilkan HUD — layout tetap keputusan engine, assetnya siap.
- **Langit**: quad layar-penuh `sky-gradient.png` di belakang dunia
  (atau campur warna clear ke horizon krem `#F2E4C2`), `sun.png` +
  `cloud.png` sebagai billboard, menggantikan kubus matahari/awan.

## 5. Usul lighting/fog (engine, bukan asset)

- Kardinal lebih lembut + hangat: atas 1.0, utara/selatan 0.88,
  barat/timur 0.74, bawah 0.58; lantai AO 0.55 (bukan 0.42).
- Fog dari jarak kamera (bukan asal dunia), warna horizon langit.
- Warna vertex jangan dikali abu murni: beri tint hangat tipis di muka
  terkena matahari, dingin tipis di muka teduh.

## 6. Panduan palet/material

Palet lengkap di `palette.json`. Aturan pakai: dasar dunia sage/krem/
terakota; teal dan plum hanya aksen (lis, kain lapak, spanduk, karpet);
emas kuningan untuk penanda penting (koin, lencana, lis panel) — bukan
bidang besar. Satu bangunan = satu warna dinding + satu warna atap +
lis kontras; jangan campur ungu+teal+merah dalam satu fasad.

## Regenerasi

```bash
python3 tools/generate_assets.py   # deterministik, ±11 detik
```

Mengubah palet/bentuk: edit fungsi tile di skrip itu, jangan edit PNG
hasilnya langsung (akan tertimpa dan provenance hilang).
