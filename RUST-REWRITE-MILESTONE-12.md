# Milestone 12 — Fondasi: Anti-Nyangkut, Pintu/Interior, NPC Hidup, Dunia 512, Peta Jelas, Folder Asset

Versi **v0.12.0** (Cargo `0.12.0`, APK versionCode **12** / versionName `0.12.0`).
Tidak deploy, server/domain tidak disentuh, dashboard tidak diupdate.
Tidak ada aset/skin Mojang/Marketplace/repo eksternal yang dibundel —
termasuk repo `InventivetalentDev/minecraft-assets` yang dicek README-nya
berisi aset hasil ekstrak `.jar` Minecraft tanpa LICENSE: **tidak diunduh,
tidak dibundel**. Jalur asset tetap importer instalasi legal pengguna +
asset bawaan orisinal + folder `assets-lokal/` milik pengguna sendiri.

## Testimoni pemicu (Fajar)

Karakter kadang nyangkut di tempat kecil, sering glitch, misi kurang
banyak (boleh lanjut nanti), bangunan tidak ada pintu, kota tidak ada NPC
jalan-jalan/sepi, world masih sangat kecil, peta/map tidak jelas.
Ditambah keputusan Fajar: folder asset bisa diganti tanpa build ulang.

## 1. Collision / movement / glitch

Penyebab utama yang ditemukan dan diperbaiki:

- `menabrak` memakai batas AABB **inklusif**: blok yang hanya menyentuh
  tepi AABB ikut dihitung menabrak → snagging/jitter saat meluncur di
  dinding, celah 1 blok, dan kusen pintu. Sekarang batas eksklusif
  dengan epsilon `0.0001`.
- Bukaan pintu lama hanya 1 blok dan daun pintu padat berdiri di jalur
  masuk (lihat §2).
- Tidak ada depenetration: sekarang ada `posisi_bebas_terdekat`
  (naik bertahap, lalu cincin menyebar radius 3 blok, turun ke permukaan
  aman) yang dijalankan otomatis bila posisi pemain menabrak.
- Gerak bersama `gerak_dengan_collision` untuk pemain, NPC pejalan, dan
  test: collision per sumbu (sliding dinding), step assist naik 1 blok,
  corner assist geser tegak lurus ±0,18/±0,34 agar tidak nyangkut di
  kusen/sudut/celah.
- Gerak pemain memakai sub-langkah adaptif maks ±0,22 blok/langkah
  (clamp 1–8) agar sprint/dt besar tidak menembus dinding/pintu;
  kecepatan sumbu yang tidak maju dimatikan hanya pada sumbu itu.
- Landing snap memakai `permukaan_bawah` (permukaan tepat di bawah
  kaki), bukan permukaan tertinggi kolom — tidak lagi snap ke
  atap/kanopi atau tertanam ke tepi dek jembatan.
- Kamera orang ketiga: raycast anti-clipping langkah 0,2 blok, cek
  titik tengah + offset menyamping/atas, jarak aman minimum 0,9, hasil
  smoothing yang masuk blok padat dibatalkan; avatar disembunyikan bila
  kamera <1,7 blok (interior sempit) agar kepala tidak menutup layar.
- Chunk pop-in: mesh 2 chunk/frame (sebelumnya efektif 1), cache 224,
  pencarian chunk radius hanya kotak sekitar pemain, fog mengikuti
  render distance. Atlas bleeding sudah memakai inset setengah piksel +
  filter Nearest sejak sebelumnya (diaudit, tidak diubah).

Test simulasi baru: celah 1 blok bisa dilewati, sliding diagonal tetap
maju, step naik 1 blok, tembok 2 blok tidak tertembus, depenetration
dari dalam blok, semua pintu + jalur masuk bebas, simulasi masuk
Galeri dan rumah Kota Satelit, jembatan luar, pusat distrik luar bebas
fast travel/NPC.

## 2. Pintu dan interior

- **190 bangunan** terhitung generasi; **128 berpintu dan berinterior**.
  Sisanya lapak, gazebo, dan struktur terbuka lain yang memang bukan
  bangunan tertutup — rasio jujurnya **128/190**, bukan semua.
- Semua bangunan `bangunan_tinggi`: bukaan pintu **2 blok lebar × 3 blok
  tinggi**, kusen dua sisi, daun pintu terbuka rata dinding di sisi
  dalam (tidak menghalangi jalur), awning/papan/lampu menyesuaikan,
  karpet keset + paving jalur masuk, planter fasad dijauhkan dari jalur.
- Interior berfungsi: lantai karpet jalur tengah + terakota/papan tepi,
  counter belakang berpajangan, rak buku/etalase dinding sisi, meja,
  kursi peti, tanaman sudut, lampu gantung; perabot hanya di tepi agar
  lorong pintu→counter tidak terblokir. Gudang bukaan bongkar-muat 4×3.
- `bersihkan_jalur_pintu` setelah vegetasi: bukaan, ambang, dan jalur
  3 blok di depan pintu dibersihkan dari pohon/daun/pagar/peti/tong/
  semak/tanaman/bunga/batu/jerami/lereng; pijakan papan bila menghadap
  air/lubang. Layar raksasa Studio Kreatif dipindah agar tidak menutup
  jalur pintu.
- 6 NPC pejalan interior (Galeri, Bank, aula Pasar, Kuliner, rumah Kota
  Satelit, Studio). Test membuktikan 128 bukaan bebas 2×3 dan jalur
  masuk 2 blok ke depan bebas collision.

## 3. NPC hidup

- **35 NPC bernama** (naik dari 25; 10 baru di distrik luar memakai 10
  skin commission Fajar indeks 16–25: Bu Lastri, Dr. Nadia, Pak
  Bambang, Sinta Danau, Pak Kardi, Kapten Rudi, Bu Tini, Pak Warto,
  Mbak Rara, Bu Cengkeh). NPC misi tetap di pos agar mudah ditemukan.
- **118 NPC pejalan ambient** (total **153 NPC**): 3 per distrik datar +
  keramaian ekstra plaza/pasar/kuliner/dermaga/satelit/grosir + 6
  interior. Semua 26 skin bergiliran (16 orisinal + 10 Fajar).
- Pejalan: waypoint deterministik (LCG) mengutamakan poros
  jalan/trotoar, target divalidasi bebas collision/permukaan
  rendah/bukan air (interior: tidak menabrak perabot), bergerak dengan
  collision yang sama dengan pemain, step-assist hanya dari tanah agar
  tidak memanjat lapak/atap, berhenti/jeda acak, menoleh perlahan,
  hadap berputar halus, berhenti + menghadap pemain bila sangat dekat,
  rute macet 3× → jeda + depenetration + target baru, anti-menumpuk
  (dorong halus <0,75 blok bila hasil bebas).
- LOD update: jarak >170 tidak diupdate, >85 update 1 dari 15 frame
  (dt terakumulasi), dekat tiap frame; digambar hanya dalam render
  radius + 8; fase animasi mengikuti jarak tempuh nyata.
- Pemain bisa menyapa pejalan terdekat dengan F/INTERAKSI (6 sapaan
  warga) bila tidak ada aksi misi/NPC bernama yang lebih prioritas.
- Simulasi test 30 detik game: 118 pejalan menempuh total 5.241 blok,
  tidak ada yang berakhir menabrak/di air, semua 26 skin terpakai.

## 4. World 512×512

- `UKURAN_DUNIA=512`, batas ±256, area main ±247, grid chunk
  32×32=**1.024 chunk**, cache 224, mesh 2/frame, grid blok
  512×48×512 ≈ 12,6 juta blok. Kota lama + misi tetap di koordinat
  semula di tengah.
- **28 distrik** (naik dari 18). 10 distrik cincin luar baru: Desa
  Tenun Barat (-176,-176), Kampus & Perpustakaan (0,-192), Kawasan
  Industri Timur (176,-176), Taman Danau Barat (-176,-64), Bukit &
  Kebun Timur (192,-64), Pelabuhan Barat (-192,48), Pasar Grosir Timur
  (192,48), Sawah Barat Daya (-176,176), Kota Satelit Selatan (0,192),
  Kebun Rempah Tenggara (176,176).
- Jalan arteri utara–selatan + barat–timur, jalan cincin empat sisi,
  cabang distrik; sungai besar melintasi world 512; jembatan tambahan
  x=-176, 176, 88, -88; danau barat; punggungan gunung Gaussian yang
  menurun lagi ke dataran luar dengan koridor jalan landai menembusnya;
  puncak luar di sudut/sisi; pagar batas ±248; vegetasi ±250.
- Distrik luar bervariasi: permukiman, kampus bertingkat, industri/
  pelabuhan/grosir bergudang, taman danau gazebo/dermaga, sawah/kebun/
  rempah berpetak tani, pelabuhan pier/perahu; bangunan berfondasi
  berpintu, lapak, penanda, NPC per area.
- Angka terukur: chunk awal termesh sekitar spawn 40/1.024 (44.909
  muka); setelah fast travel Pertanian + radius 50: 86 chunk, 93.181
  muka. Generasi + mesh awal release native **429,9 ms** (test release
  tunggal di mesin agent; bukan angka loading PC/HP Fajar).

## 5. Peta besar dan minimap

- Peta besar skala 512×512: lingkaran area distrik berwarna, sungai
  Mahakam + kanal kota berkelok mengikuti pusat sungai sebenarnya,
  semua ruas jalan arteri/cabang, tanda jembatan, ikon pintu bangunan
  (dari `daftar_pintu`), titik distrik, nama distrik (zoom 1: mayor;
  zoom ≥2: semua; berbayang agar terbaca), NPC bernama biru, misi utama
  emas, misi sampingan ungu, pemain putih/merah + garis arah kamera,
  utara `U ^`, skala bar 64 blok (16 pada zoom ≥4), koordinat pemain,
  legenda (kamu/misi/sampingan/NPC/sungai/pintu), footer jumlah
  distrik/bangunan/berpintu/chunk.
- Zoom 1×–8× (tombol +/−), `PUSAT SAYA`, pan seret mouse/touch saat
  zoom >1, fast travel via tombol daftar **atau klik titik distrik di
  peta**; tujuan dicari titik amannya (menolak kanopi/atap untuk
  distrik datar, depenetration, clamp batas, siapkan chunk radius 48).
- Daftar 28 distrik: layar tinggi 2 kolom × 14 baris, layar
  pendek/landscape 4 × 7; test layout desktop 1280×720, HP portrait
  390×844, HP landscape 844×390 semua muat.
- Minimap lokal jendela 80 blok (sebelumnya 112): area distrik, jalan,
  sungai/kanal berkelok, pintu bangunan, pejalan, NPC bernama, misi
  utama, pemain + arah, utara, nama distrik terdekat. Tidak tampil pada
  lebar ≤520 (HP portrait memakai tombol PETA; landscape menampilkan).

## 6. Misi sampingan (fondasi tidak dikorbankan)

8 misi sampingan kunjungan distrik berurutan: Pasar Besar 15, Bank &
Koperasi 15, Dermaga Mahakam 20, Kampus & Perpustakaan 30, Desa Tenun
Barat 30, Pelabuhan Barat 30, Kota Satelit Selatan 30, Kebun Rempah
Tenggara 35 koin. Selesai otomatis dalam 6 blok dari target, hadiah
koin lokal + toast + suara + simpan; tidak mengubah misi utama/sync
LMS. HUD menampilkan baris sampingan + panah + jarak + hadiah. Progres
disimpan field ekonomi baru indeks 14 (`eko14` native; argumen tambahan
`ew_simpan_ekonomi` web/APK; simpanan lama tanpa field dibaca 0; reset
ekonomi mengembalikan ke 0). Misi yang lebih banyak per NPC/distrik
tetap tahap berikutnya sesuai testimoni Fajar.

## 7. Folder `assets-lokal/` — ganti asset tanpa build ulang

- Folder `assets-lokal/` di samping `EntrepreneurWorld.exe` dibaca
  **otomatis saat game dibuka** (EXE PC; web/APK tetap pemilih berkas).
- Prioritas jelas dan ditampilkan di MENU:
  **1) `assets-lokal/` pengguna > 2) importer Minecraft/Horizon lokal
  pilihan pengguna > 3) asset bawaan orisinal**, digabung per tile
  (`gabung_tiles`). Toggle ASSET mengatur lapisan importer; folder
  tetap menang walau importer mati. Reset simpanan menghapus cache
  importer, bukan folder milik pengguna.
- Struktur diterima (urutan menang per nama): `block/`,
  `textures/block/`, `assets/minecraft/textures/block/` (juga
  `textures/blocks/`), PNG langsung di akar, plus `manifest.txt`
  opsional (`nama_tile = berkas.png`, jalur `..`/absolut ditolak).
  Nama file umum Minecraft (`grass_block_top.png`, `dirt.png`,
  `stone.png`, `oak_planks.png`, …) sesuai mapping tile internal
  `PETA_TILE` yang didokumentasikan di template `manifest.txt`.
- PNG 16/32/64/HD diskalakan ke tile 32×32, strip animasi memakai
  frame pertama, tint rumput/daun otomatis, fallback per tile. Berkas
  rusak/ukuran salah/terlalu besar tidak crash: tile fallback dan
  galatnya masuk status MENU.
- Tombol **MUAT ULANG ASSET LOKAL** di MENU: baca ulang folder
  (tile + skin) dan importer tanpa restart; dialog manual hanya bila
  keduanya kosong. Status MENU (2 baris terbaca): tile aktif/total,
  fallback, prioritas, status folder (tile override, fallback, jumlah
  skin, berkas bermasalah).
- Skin PNG di `assets-lokal/skins/` (maks 64 berkas) muncul di panel
  AVATAR; skin rusak diabaikan dengan pesan; reload mengganti skin
  folder lama. Folder `ui/` disiapkan sebagai cadangan — ikon UI belum
  di-override di v0.12.0 (ditulis jujur di template).
- Paket hanya berisi template kosong + contoh **orisinal**
  (`contoh/contoh-tile-orisinal.png`, `contoh-skin-orisinal.png`).
  Asset taruhan Fajar tetap lokal di PC-nya, tidak ikut paket member.
- Test fixture PNG orisinal
  `folder_assets_lokal_override_rusak_skin_dan_reload`: override
  sebagian, `block/` menang atas struktur minecraft, manifest, berkas
  rusak → fallback + galat jelas, skin folder terdaftar, gabungan
  prioritas folder > importer, reload setelah berkas diganti, folder
  tidak ada → status jelas.
- Screenshot fixture native (Xvfb, folder fixture warna mencolok +
  `glass.png` rusak): `desktop-fixture-assets-lokal.png` (dunia
  override magenta/cyan/kuning/ungu/oranye/hijau) dan
  `desktop-menu-status-assets-lokal.png` (label ASSET: FOLDER
  assets-lokal/, tombol MUAT ULANG ASSET LOKAL, status 15 dari 63 tile,
  48 fallback, 1 skin folder).

### Langkah persis Windows untuk Fajar

1. Ekstrak `EntrepreneurWorld-App-Mandiri.zip`; pastikan folder
   `assets-lokal\` sefolder dengan `EntrepreneurWorld.exe`.
2. Salin PNG tekstur blok milikmu ke `assets-lokal\block\` dengan nama
   umum Minecraft (atau salin struktur `assets\minecraft\textures\
   block\` milikmu ke dalam `assets-lokal\`).
3. Skin PNG 64×64 taruh di `assets-lokal\skins\`.
4. Buka game, atau bila sudah jalan: MENU (Esc/P) > **MUAT ULANG
   ASSET LOKAL**. Cek status di bawah MENU.
5. Uji cepat: salin `assets-lokal\contoh\contoh-tile-orisinal.png`
   menjadi `assets-lokal\block\stone.png`, muat ulang, batu berubah
   magenta/cyan. Hapus salinan untuk kembali bawaan.

## Bukti test dan screenshot

- `cargo fmt` bersih.
- `cargo test --workspace`: game **42/42**, LMS server **21/21**.
- `cargo clippy --workspace --all-targets`: lulus dengan warning
  gaya/dead-code lama (tidak ada error).
- Build wasm release (`build-game.sh`): `game.wasm` 1.061.658 byte.
- Harness browser CDP headless Chromium SwiftShader
  (`tools/ew-m12.mjs`, input keyboard/mouse/touch nyata): plaza ramai
  NPC + minimap, peta besar, PUSAT SAYA + zoom, pintu/interior/keluar,
  fast travel Pasar/Kampus/Satelit/Pelabuhan/Taman Danau/Desa
  Tenun/Gunung Utara, HP portrait hub + peta, HP landscape minimap +
  joystick. Misi sampingan Pasar selesai via fast travel (koin
  120→135/136, field ekonomi 14 tersimpan di localStorage).
- FPS headless SwiftShader (bukan GPU Fajar, jangan dipakai sebagai
  klaim perangkat): desktop plaza 2,9; pasar 2,8; kampus 2,6; satelit
  3,5; pelabuhan 2,7; taman danau 2,6; desa tenun 2,8; gunung utara
  4,2; HP hub 5,3.
- Screenshot di `uji-visual-milestone12/`: plaza ramai NPC, peta besar,
  peta zoom 4×, pintu luar Satelit, celah pintu, interior, keluar
  pintu, pasar pejalan, distrik kampus/satelit-arteri/pelabuhan/taman
  danau/desa tenun, alam gunung utara, HP hub/peta/landscape
  minimap/joystick, fixture assets-lokal + menu status.
  Catatan jujur screenshot: interior dari kamera orang ketiga di
  bangunan kecil masih dekat dinding (avatar kini disembunyikan saat
  kamera sangat dekat); pintu + interior paling jelas terlihat di
  `desktop-celah-pintu.png`/`desktop-pintu-luar-satelit.png`.

## Paket final

`dist-app/EntrepreneurWorld-App-Mandiri.zip` — root langsung berisi
`BACA-DULU.txt`, `EntrepreneurWorld.exe`, `EntrepreneurWorld.apk`, dan
folder template `assets-lokal/` (tanpa folder nested pembungkus).

| Berkas | Ukuran | SHA-256 |
| --- | ---: | --- |
| EntrepreneurWorld.exe (PE32+ GUI x86-64, belum ditandatangani) | 3.611.648 | `cb1ff1a0d29d6f49943d5c9ef45c0168a986f20072bc5307baf4fe4d1c499b84` |
| EntrepreneurWorld.apk (v0.12.0 code 12, debug-signed, apksigner v2/v3 verify) | 561.850 | `4cec4f28427d7405938618ceeed3679465adf27cb56c1ed176bd6ec8d1be3a63` |
| EntrepreneurWorld-App-Mandiri.zip | 2.2 MB | `ff9845d8961dcbb045f43185ea8d8f72e343b3fc96a3789cbba3b21e5469fa6e` |

## Batas jujur

- Belum teruji di PC/HP Fajar. FPS GPU nyata, pointer lock, multi-touch
  nyata, file picker Android, deteksi skin Horizon nyata, dan folder
  `assets-lokal/` di Windows Fajar belum teruji di perangkatnya; hasil
  testimoni Fajar mengalahkan test offline ini.
- EXE belum ditandatangani (SmartScreen: More info → Run anyway), APK
  debug-signed.
- LMS penuh belum tertanam di EXE/APK: demo lokal + progres lokal.
- Ikon UI belum bisa di-override dari `assets-lokal/ui/`.
- Skin commission Fajar tetap dibundel atas pernyataan hak pakai penuh
  dari Fajar; atribusi pembuat belum diberikan.
- Importer skin/tekstur lokal dan folder `assets-lokal/` hanya dibaca
  lokal di perangkat pengguna, tidak diunggah/dibagikan.

## Instruksi testimoni spesifik untuk Fajar

1. Masuk-keluar beberapa pintu bangunan (Galeri, Pasar, Bank, rumah di
   Kota Satelit). Masih ada yang nyangkut/glitch? Screenshot tempatnya
   + sebut distriknya.
2. Jalan di plaza/pasar/dermaga: NPC pejalan cukup ramai? Ada yang
   menumpuk, naik lapak, masuk air, atau nyangkut di tembok?
3. Buka PETA (N): nama distrik/legenda terbaca? Coba zoom +, PUSAT
   SAYA, seret peta, klik titik distrik untuk fast travel ke Kampus,
   Pelabuhan Barat, Kota Satelit, Desa Tenun. Minimap jelas?
4. Selesaikan 1–2 misi sampingan (baris kuning di HUD).
5. Folder asset: salin contoh tile orisinal ke
   `assets-lokal\block\stone.png`, MENU > MUAT ULANG ASSET LOKAL, lalu
   coba tekstur/skin milikmu sendiri. Status MENU benar?
6. Lari jauh lewat jalan arteri/cincin, ubah jarak render (R),
   tutup-buka app (skin + progres harus tetap).
7. Kirim screenshot, FPS di PC/HP-mu, dan yang masih jelek/macet/bolong.
