# Audit Visual Milestone 8 — kenapa terlihat "murahan"

Sumber: screenshot `uji-visual-milestone8/` (15 berkas) + kode
`crates/game/src/voxel.rs` dan `main.rs`. Audit ini hanya diagnosis +
asset pack pengganti; engine tidak diubah di tugas ini.

## 1. Tekstur: noise per-piksel 16px, tanpa bentuk material

- Atlas lama digambar prosedural per piksel seni 16×16 (`piksel_tile`,
  `TILE_PX = 32` hanya menggandakan tiap piksel jadi blok 2×2). Di layar
  1280px satu blok dekat bisa ratusan piksel, jadi tiap "piksel seni"
  tampil sebagai kotak besar kasar.
- Variasi warnanya `variasi()`: satu delta acak yang sama ditambahkan ke
  R, G, B per piksel (salt-and-pepper). Tidak ada gumpalan/helai/serat,
  tidak ada bevel (terang kiri-atas, gelap kanan-bawah), tidak ada
  bayangan nat. Akibatnya rumput, tanah, batu, dinding semua terasa
  bahan yang sama dengan warna berbeda.
- Pola terlalu teratur dan kecil: paving = grid 2×2 yang sama persis di
  semua blok, atap = garis horizontal, bata = baris seragam. Satu tile
  yang sama dipakai untuk semua blok sejenis (tidak ada variasi per
  posisi), jadi tiling sangat kentara di plaza dan atap besar.
- `FilterMode::Nearest` tanpa mipmap: jauh = shimmer/aliasing keras
  (terlihat di `desktop-render-jauh.png`), dekat = kotak-kotak besar.

## 2. Palet: jenuh dan bertabrakan

Rumput hijau neon (95,165,55), dinding ungu polos, teal polos, emas
kuning mentah, karpet ungu/merah/teal semua tampil bersamaan dalam satu
frame tanpa hierarki. Dinding satu warna datar untuk semua muka
(`PurpleWall/TealWall/WhiteWall` tile sama atas-bawah-samping) membuat
bangunan terlihat seperti balok plastik, bukan bangunan berplester,
berlis, berjendela.

## 3. Pencahayaan & langit datar

- Faktor kardinal keras (atas 1.0, samping 0.6/0.8, bawah 0.5) dikali AO
  sampai 0.42: sisi bangunan jadi cokelat keruh, kontras antar muka
  terasa "kotor", bukan matahari tropis.
- Fog dibakar per-vertex berdasarkan jarak dari titik asal dunia (0,0),
  bukan dari kamera (`jarak` di mesher), maksimum 0.38 — tepi dunia
  memudar tidak konsisten mengikuti posisi pemain.
- Langit = satu warna `clear_background` datar; matahari dan awan =
  kubus warna polos. Tidak ada gradasi horizon, jadi dunia terasa
  ditempel di latar kosong (dan di orang-pertama, muka blok polos
  memenuhi layar: `desktop-orang-pertama.png`).

## 4. Bangunan: massa besar tanpa detail skala manusia

Atap bertumpuk slab raksasa mendominasi frame, dinding tanpa jendela/
pintu/papan nama/lis yang terbaca, lapak tanpa kain peneduh. Skala
detail (genteng, bata, paving) terlalu kecil dibanding massa bangunan,
jadi dari jauh bangunan = gumpalan warna; dari dekat = noise.

## 5. NPC placeholder

`gambar_npc` = satu kubus badan 0.8×1.6 warna polos + kubus kepala warna
kulit polos: tanpa wajah, lengan, kaki, pakaian. Avatar pemain jauh
lebih detail, jadi NPC terasa belum jadi — padahal NPC adalah wajah
misi. Di screenshot, NPC terbaca sebagai "balok ungu/biru" di tengah
plaza.

## 6. UI: persegi panjang datar, tanpa ikon, menutupi dunia

- Semua panel/tombol `draw_rectangle` + font bawaan macroquad; tidak ada
  ikon, sudut membulat, gradasi, atau bayangan. Tombol hijau jenuh
  bertumpuk (menu 8 tombol hijau identik) terlihat seperti formulir,
  bukan game.
- Kontrol sentuh (joystick, LOMPAT, INTERAKSI, AVATAR, USAHA) tampil
  juga di desktop dan bersama HUD + minimap + label NPC + banner prompt
  menutupi >50% layar. Minimap hanya garis + titik.
- Hierarki warna UI (hijau/ungu/emas/teal/abu) tidak berhubungan dengan
  palet dunia, menambah kesan tempelan.

## Kesimpulan arah perbaikan (asset pack M9)

meniru tekstur Minecraft (dibundel/ditiru persis; member
tanpa Minecraft harus tetap bisa main). Arahnya: tekstur orisinal 64px
yang digambar sebagai material sungguhan (bentuk + bevel + variasi hue
per elemen + noise bidang besar tileable), palet muted tropis
Samarinda/Mahakam yang kohesif, variasi tile anti-tiling, ikon UI,
tekstur panel/tombol, wajah+torso NPC, sprite langit. Detail dan cara
integrasi: `README.md` di folder ini. Perbaikan lighting/fog/UI-layout
tetap pekerjaan engine (usul konkret di README §5–6).
