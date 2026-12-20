# Kontrak Atlas Asset Pack Orisinal — Entrepreneur World (Milestone 9)

Engine (`crates/game/src/voxel.rs`) memakai satu atlas tekstur:

- Grid **8 kolom × 8 baris = 64 tile**, urutan indeks kiri→kanan, atas→bawah.
- Ukuran tile bawaan **32×32 px** (atlas 256×256). Pack orisinal boleh
  menyediakan tile resolusi lebih tinggi (mis. 64×64, atlas 512×512)
  selama grid 8×8 dan urutan indeks sama; engine menerima tile RGBA
  per indeks lewat `VoxelWorld::ganti_atlas(Some(&[(indeks, rgba)]))`
  dan jatuh kembali ke tile prosedural orisinal untuk indeks yang
  tidak disediakan pack.
- Tile dengan alpha (kaca 9, daun 7/34/35/52, tanaman silang 25/26/27/49/50,
  pagar 48) harus mempertahankan transparansi.

## Indeks tile

| Indeks | Isi | Indeks | Isi |
| ---: | --- | ---: | --- |
| 0 | Rumput atas | 32 | Rumput atas varian terang |
| 1 | Rumput samping | 33 | Rumput atas varian pekat |
| 2 | Tanah | 34 | Daun terang |
| 3 | Batu | 35 | Daun gelap |
| 4 | Pasir | 36 | Atap sirap varian |
| 5 | Kulit kayu | 37 | Jalan paving varian |
| 6 | Ujung kayu (cincin) | 38 | Papan varian |
| 7 | Daun | 39 | Bata batu (stone brick) |
| 8 | Papan | 40 | Peti kayu |
| 9 | Kaca berbingkai | 41 | Tong samping |
| 10 | Bata merah | 42 | Tong atas |
| 11 | Atap sirap merah | 43 | Papan tanda |
| 12 | Jalan paving | 44 | Pintu kayu |
| 13 | Air | 45 | Awning garis merah-putih |
| 14 | Batu bulat (cobble) | 46 | Awning garis teal-putih |
| 15 | Dinding putih | 47 | Awning garis ungu-putih |
| 16 | Dinding ungu | 48 | Pagar kayu (alpha) |
| 17 | Dinding teal | 49 | Semak berbunga (silang, alpha) |
| 18 | Emas | 50 | Bunga ungu (silang, alpha) |
| 19 | Lampu menyala | 51 | Batu karang |
| 20 | Karpet merah | 52 | Daun berbunga pink |
| 21 | Karpet ungu | 53 | Atap sirap teal |
| 22 | Karpet teal | 54 | Atap sirap slate |
| 23 | Rak buku | 55 | Dinding terakota |
| 24 | Layar grafik usaha | 56 | Dinding krem |
| 25 | Rumput tinggi (silang) | 57 | Jerami samping |
| 26 | Bunga merah (silang) | 58 | Jerami atas |
| 27 | Bunga kuning (silang) | 59 | Dinding putih varian panel |
| 28 | Salju | 60 | Dinding ungu varian |
| 29 | Salju samping | 61 | Dinding teal varian |
| 30 | Kerikil | 62 | Pasir berbatu sungai |
| 31 | Trim kayu gelap | 63 | Tanah varian pekat |

Varian tile (32/33/34/36/37/38/59/60/61/62) dipilih deterministik per
posisi blok oleh mesher untuk memecah tiling; pack yang hanya
menyediakan tile dasar tetap tampil benar (varian jatuh ke prosedural).

## Integrasi pack `assets-original/` (sudah terpasang)

Atlas pack 64px/tile (`assets-original/atlas/atlas-512-quant.png`)
di-embed ke binary dan di-downscale 64→32px per tile saat runtime
(`tiles_pack()` di `voxel.rs`, di-cache `OnceLock`). Indeks 0-30 pack
sama dengan engine; tile 31-63 pack dipetakan ulang ke indeks engine
lewat `PETA_PACK` (mis. trim engine 31 ← `planks_dark` pack 43,
awning merah 45 ← 40, atap teal 53 ← 60). Tile engine tanpa padanan
pack (pagar, semak, bunga ungu, daun berbunga/gelap, jerami, awning
ungu, varian atap) memakai tile prosedural orisinal. Urutan lapisan:
prosedural → pack orisinal → impor asset lokal pengguna (bila dipilih).
