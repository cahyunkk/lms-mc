# Milestone 13 — Spawn Aman, Fisika Air Minecraft, UI Override Lokal

Versi **v0.13.0** (Cargo `0.13.0`, APK versionCode **13** / versionName `0.13.0`).
Tidak deploy, server/domain tidak disentuh, dashboard tidak diupdate.
Tidak ada aset/skin Mojang/Marketplace/repo eksternal yang dibundel:
tekstur Minecraft/Horizon hanya dibaca lokal dari instalasi legal
pengguna saat runtime.

## Testimoni pemicu (Fajar)

Screenshot spawn di kanal, karakter tenggelam/di air sulit keluar,
air/daun tampak glitch atau berlapis, dan permintaan agar parameter
pemain/air disamakan dengan Minecraft Java. Ditambah UI lokal
(`assets-lokal/ui/`) yang benar-benar aktif.

## 1. Spawn dan posisi aman

- `VoxelWorld::posisi_aman` memvalidasi posisi kaki: di dalam dunia,
  berdiri di permukaan padat kering, AABB pemain 0,6×1,8 tidak
  menabrak, badan/mata tidak di air.
- `titik_spawn_aman(target, radius)` mencari titik aman terdekat
  (menolak kanopi/atap untuk distrik datar, depenetration, clamp batas)
  dengan fallback plaza; dipakai saat spawn awal, kembali ke plaza,
  keluar ruangan, fast travel peta, dan muat posisi tersimpan.
- `bagian_di_air` / `titik_di_air` memakai permukaan air 0,875 blok
  untuk menentukan bagian badan dan mata di air.

## 2. Fisika pemain dan renang ala Minecraft Java

Parameter pemain disamakan dengan Java Edition sejauh engine mampu:

- AABB pemain 0,6×1,8 blok, mata 1,62 di atas kaki; FOV 70°;
  kamera orang ketiga 4 blok.
- Jalan 4,317 blok/dtk, sprint 5,612 blok/dtk, lompat awal 8,4,
  gravitasi 32 blok/dtk².
- Di air: drag + buoyancy (tenggelam perlahan), tahan Space untuk
  berenang naik, Shift untuk sprint renang 3,9 blok/dtk, maju+Space
  di tepi naik ke tanggul 1 blok. Bukan simulasi tick-per-tick
  Minecraft; tidak ada level aliran air.
- Test `parameter_pemain_disamakan_minecraft_java` mengunci
  konstanta-konstanta tersebut.

## 3. Render air, daun, dan kaca

- Hanya blok air voxel yang digambar sebagai kubus transparan
  (lapisan kubus tambahan penyebab air berlapis dihapus), permukaan
  air 14/16 = 0,875 blok, sisi internal tidak digambar, alpha akhir
  ~0,80 (`ALPHA_VERTEX_AIR` 240/255 × alpha tile), fog biru + jarak
  pandang pendek saat mata di bawah air.
- Frame animasi air (`water_still`/`water_flow`, maks 32 frame) kini
  benar-benar diputar: `putar_frame_air` memanggil
  `VoxelWorld::perbarui_tile(13, frame)` tiap 0,15 dtk memakai
  `Texture2D::update_part` (hanya region tile 13 yang di-upload ulang,
  tanpa membuat tekstur/mesh baru). `water_flow` dipakai sebagai
  fallback bila `water_still` tidak ada.
- Daun: alpha cutout tegas + tint hijau jenuh; kaca transparansi
  benar; tekstur nearest-neighbor (pixel tegas).
- Dasar kanal kota batu/gravel + tangga keluar berkala, bukan
  hamparan pasir raksasa.

## 4. UI override lokal (11 slot)

- Hotbar 9 slot gaya inventory di bawah layar + panel/tombol bevel.
- `assets-lokal/ui/` dan struktur `textures/gui` pengguna meng-override
  11 slot: `panel`, `button`, `button_hover`
  (`button_highlighted`), `button_disabled`, `hotbar`,
  `hotbar_selection`, `icon_coin`, `icon_map`, `icon_mission`,
  `icon_avatar`, `icon_business`. Prioritas `ui/` >
  `textures/gui` > `assets/minecraft/textures/gui`.
- Semua 11 slot benar-benar terpakai: `TeksturUi` memuat
  `icon_avatar` dan `icon_business`, dan `gambar_hotbar` menggambar
  5 ikon di slot 1–5 (koin, peta, misi, avatar, usaha). Status
  "UI x/11" di MENU bisa mencapai 11/11 secara visual.
- Atlas lama `widgets.png` dipotong otomatis; PNG rusak fallback ke
  UI bawaan dengan pesan status, bukan crash.
- Reload tanpa restart: MENU > MUAT ULANG ASSET LOKAL.

## 5. Importer Minecraft/Horizon dan auto-pakai

- `jelajah_sumber` memakai batas kedalaman 8 khusus untuk jalur
  `/.horizon-cache/mod-content` (jalur lain tetap 5 + batas 4000
  folder), sehingga cache Horizon 26.4
  (`.horizon-cache/mod-content/<hash>/assets/minecraft/textures/block`
  di kedalaman 7) ditemukan. Test regresi
  `impor_horizon_cache_mod_content_dalam` (fixture kedalaman 7).
- Uji impor nyata terhadap cache Horizon di mesin pengembang:
  `impor_otomatis()` berhasil (~2–3 dtk), **63/63 tile**, 0 gagal,
  0 galat, 64 nama tekstur, **32 frame** `animasi_air` dan 32 frame
  `animasi_air_flow` (satu frame 4096 byte = 16×16 RGBA), tile 13
  identik dengan frame pertama.
- UI dari `textures/gui` Minecraft asli: 5/11 slot terisi
  (`button`, `button_hover`, `button_disabled` 200×20, `hotbar`
  182×22, `hotbar_selection` 24×23); `panel` dan 5 ikon memang hanya
  dari `assets-lokal/ui/`.
- Startup PC: bila Minecraft/Horizon terdeteksi dan pengguna belum
  pernah memilih mode asset, game langsung menjalankan
  `impor_otomatis()` dan menyimpan pilihan `asset_minecraft = true`
  (tanpa prompt). Prompt "Minecraft lokal ditemukan" hanya muncul
  bila impor gagal. Pilihan "Bawaan" yang tersimpan tetap dihormati
  dan bisa diganti di MENU > ASSET.

## 5b. Resource pack Minecraft terbundel (Opsi B)

Atas permintaan pemilik paket, resource pack Minecraft ikut
didistribusikan bersama rilis, bukan hanya dibaca dari perangkat:

- EXE PC: `minecraft-assets-26.4.1.zip` (434.313.431 byte, SHA-256
  `92d56a44…`) disertakan di root paket. `kandidat_deteksi()`
  mencoba `minecraft-assets.zip` dan
  `minecraft-assets-26.4.1.zip` di samping EXE. Smoke test:
  cache importer muncul 5 dtk setelah start, 520.562 byte, sumber
  tercatat `minecraft-assets-26.4.1.zip`.
- Batas ukuran paket importer dinaikkan 256 MB → 1 GB agar pack
  penuh diterima.
- APK/Web: subset 57 PNG tekstur blok + air yang benar-benar dipakai
  engine (`assets-bundel/minecraft-assets-siap.zip`, 29.083 byte)
  di-embed ke wasm lewat `include_bytes!` dan juga disalin ke
  `static/game/`. `index.html` memuatnya otomatis bila belum ada
  pilihan/cache pengguna; pilihan "Bawaan" yang tersimpan tetap
  dihormati. APK berisi `assets/game/minecraft-assets-siap.zip`.
- Isi pack di luar tekstur blok + GUI (model, item, entity, suara,
  bahasa) tetap disertakan di paket PC, tetapi belum dibaca engine.
- Perubahan kode: `MAKS_UKURAN_PAKET` 1 GB, `impor_bundel()` untuk
  wasm, daftar kandidat nama pack, startup wasm memakai paket
  terbundel, `build-game.sh` menyalin subset, `build-apk.sh`
  memasukkan subset ke APK.

## 6. Perbaikan hasil audit M13

Audit sebelum rilis menemukan dan memperbaiki:

- Importer tidak menemukan cache Horizon (kedalaman 7 > batas 5) →
  batas kedalaman khusus + test regresi.
- NPC pejalan ambient bisa masuk dasar kanal → gerak pejalan
  memvalidasi posisi akhir terhadap `titik_di_air` dan kembali ke
  posisi semula bila masuk air (`pejalan_ambient_bergerak_tanpa_nyangkut`).
- Clippy `erasing_op` di `asset_lokal.rs` (`0 * TILE_PX`).
- Bug A: 32 frame air diekstrak tetapi `putar_frame_air` tidak pernah
  dipanggil → `perbarui_tile` + hook di loop render.
- Bug B: `icon_avatar`/`icon_business` dimuat tetapi tidak tersambung
  ke `TeksturUi`/gambar → 11 slot benar-benar terpakai.
- Bug C: doc comment menempel di `thread_local!` → dipindah.
- 25 warning clippy/dead code (unused assignments, metode/konstanta
  mati, `chunks_exact` → `as_chunks`, `manual_is_multiple_of`,
  `manual_range_contains`, `doc_lazy_continuation`, dll.) → bersih.
- Verifikasi EXE/APK rilis menemukan paket APK Windows dari `aapt2`
  menulis entri `assets/game\game.wasm` (backslash) dan MainActivity
  membuka `android_asset/www/index.html` padahal aset berada di akar
  `assets/` → `build-apk.sh` kini menambahkan aset lewat `zip`
  (entri selalu `/`) dan MainActivity membuka
  `file:///android_asset/index.html`. Diverifikasi: 0 entri
  backslash, `assets/game/game.wasm` ada dan hash-nya sama dengan
  `static/game/game.wasm`.

## Bukti test, build, dan screenshot

- `cargo fmt --all -- --check`: bersih (EXIT 0).
- `cargo test --workspace --no-fail-fast`: game **48/48**, LMS server
  **21/21** (EXIT 0).
- `cargo clippy --workspace --all-targets`: EXIT 0, **0 warning**.
- `cargo check -p entrepreneur-world --target wasm32-unknown-unknown`:
  EXIT 0 (18 warning dead-code khusus wasm: API UI lokal memang hanya
  dipakai jalur desktop).
- Build WASM release (`build-game.sh`): `game.wasm` **1.114.464**
  byte (sebelum bundel M13: 1.081.836 byte), SHA-256
  `ca75e74ddb259ea41bb0a5fafad6a5784bbf982406d146f5f03addeae6228e9a`
  (sebelum perbaikan bug ujung blok + pintu: 1.111.513 byte /
  `b61ee56f83f1b13b05add7e58e25dd26b0e2bb618c3a074fe2d9a947119c884e`);
  `minecraft-assets-siap.zip` 29.083 byte
  (`c06a1f1b3e59f2a2972cd93b35642e2933828c37de83c0826ea19823d86b4f6e`).
- Build EXE rilis native (host GNU, gcc w64devkit):
  `cargo build --release -p entrepreneur-world`, PE32+ Windows GUI
  subsystem 2, belum ditandatangani.
- Build APK (`app-android/build-apk.sh` dengan JDK 17.0.21.1 +
  Android SDK build-tools 35.0.0 + platform android-35):
  `apksigner verify` v2/v3 true, debug-signed; APK memuat
  `assets/game/game.wasm` dan `assets/game/minecraft-assets-siap.zip`.
- Smoke test EXE (salinan sementara + `assets-lokal/` +
  `minecraft-assets-26.4.1.zip`): proses hidup, jendela
  `Entrepreneur World` tampil (GUI subsystem 2), cache importer
  `entrepreneur-world-asset-cache.bin` 520.562 byte muncul 5 dtk
  dengan sumber `minecraft-assets-26.4.1.zip`; proses dimatikan
  setelah cek.
- Verifikasi APK: `aapt2 dump badging` package
  `id.mulaiusaha.entrepreneurworld` versionCode 13 / versionName
  0.13.0, targetSdk 35; `apksigner verify` v2/v3 true; semua entri
  aset memakai `/`; `assets/game/game.wasm` 1.111.513 byte identik
  dengan `static/game/game.wasm`.
- Harness browser CDP `tools/ew-m13.mjs` (Chrome Windows, SwiftShader
  headless) EXIT 0: spawn aman + hotbar, masuk kanal + kamera orang
  pertama di air, renang naik + keluar tepi, fast travel Galeri/Pasar/
  Pelabuhan mendarat kering, menu UI, HP portrait hub + peta besar,
  HP landscape minimap + joystick. Screenshot di
  `uji-visual-milestone13/` (12 berkas: `desktop-spawn-aman-hotbar.png`,
  `desktop-kanal-tepi.png`, `desktop-kanal-di-air.png`,
  `desktop-keluar-kanal.png`, `desktop-fast-travel-galeri-kering.png`,
  `desktop-pasar-ramai-npc.png`, `desktop-distrik-pelabuhan.png`,
  `desktop-menu-ui.png`, `hp-hub-hotbar.png`, `hp-peta-besar.png`,
  `hp-landscape-minimap.png`, `hp-joystick.png`).
  FPS headless SwiftShader (bukan GPU Fajar): desktop spawn 11,4;
  Galeri 11,2; Pasar 12,3; Pelabuhan 10,7; HP hub 16,9; muat+generasi
  headless ~9,0 dtk.

## Bukti uji Opsi B (uji ulang, 19 Des 2026)

Verifikasi ulang khusus artefak yang benar-benar dikirim, bukan hanya
build lokal. Semua langkah EXIT 0.

- **Web/wasm dari `static/game`** (`tools/ew-m13.mjs`): judul
  `Entrepreneur World`, canvas 1280×720, WebGL 2.0. Menu menampilkan
  `Asset aktif 63 dari 63 tile (0 fallback)` → subset tekstur
  tertanam benar-benar dipakai saat pertama buka tanpa pack eksternal.
  Alur lolos: spawn plaza, kanal, kamera orang pertama di air, renang
  naik + keluar tepi, fast travel Galeri/Pasar/Pelabuhan, menu,
  HP portrait/landscape + joystick. 12 screenshot terisi
  (250–614 KB/berkas). FPS headless SwiftShader 9,1–10,4 (desktop),
  15,1 (HP) — bukan angka GPU perangkat.
- **APK nyata** (aset diekstrak dari `EntrepreneurWorld.apk` lalu
  disajikan sebagai webview, bukan dari `static/`):
  `apksigner verify` sertifikat `CN=Entrepreneur World Debug` valid;
  `assets/game/game.wasm` SHA-256 `8422737b…` identik dengan
  `static/game/game.wasm`; `assets/game/minecraft-assets-siap.zip`
  SHA-256 `c06a1f1b…` (29.083 byte). Hasil visual identik web:
  63/63 tile, spawn/kanal/kamera/menu/joystick normal, 12 screenshot
  terisi.
- **Pemasangan APK hasil perbaikan di HP nyata** (20 Des 2026,
  SM-A155F / Android 16): `adb install -r` -> `Success` tanpa
  uninstall (data demo tetap), versionCode 13 / versionName 0.13.0,
  lastUpdateTime 2026-12-20 02:28:48; proses
  id.mulaiusaha.entrepreneurworld hidup setelah am start.
- **EXE dengan pack penuh** (salinan bersih di folder sementara):
  proses hidup, jendela `Entrepreneur World` tampil, cache importer
  520.562 byte dibuat, isi cache menyebut sumber
  `minecraft-assets-26.4.1.zip` dan tidak menyebut `horizon`.
- **EXE tanpa pack** (uji fallback): tetap hidup dan membuka jendela,
  cache 520.542 byte dengan sumber Horizon lokal → menghapus pack
  penuh memang mengembalikan EXE ke asset instalasi lokal, bukan
  crash.
- **EXE benar-benar merender** (bukan hanya proses hidup):
  `tools/capture-exe-flow.ps1` menjalankan EXE di folder bersih berisi
  pack penuh + `assets-lokal/`, lalu menangkap jendela lewat Win32
  `PrintWindow` (PW_RENDERFULLCONTENT). Jendela `Entrepreneur World`
  terbukti menggambar dunia 3D bertekstur Minecraft (bukan layar
  gelap), `exe-01-spawn.png`, `exe-02-menu.png`,
  `exe-03-setelah-jalan.png`. Klik mouse dan tombol keyboard yang
  dikirim ke jendela itu mengubah tampilan (logika input desktop
  bekerja), dan EXE dimatikan bersih setelah uji.
- **Sentuh nyata ala Pixel 6** (`tools/ew-hp-touch.mjs`, hanya event
  `Input.dispatchTouchEvent`, tanpa keyboard): 412×915 dpr 2,625 dan
  915×412 landscape. Koordinat tombol dihitung dari rumus layout engine
  itu sendiri (`kolom_w`, `kolom_x`, tinggi baris, tombol X panel), bukan
  tebakan, sehingga tap benar-benar mendarat di tombol.
  - Joystick: dorong kiri menyamping (`touch-02`), dorong atas maju
    (`touch-03`) — posisi kamera dan NPC berubah, jadi gerak bekerja.
  - `PETA (N)` → panel peta Samarinda 512×512 + 28 tombol distrik +
    fast travel terbuka (`touch-04`).
  - `AVATAR (V)` → panel avatar & skin, pratinjau karakter, 3 tab arah,
    pilihan skin, tombol impor (`touch-05`).
  - `USAHA (B)` → panel bursa & toko: koin 120, inventaris 28, nilai
    usaha 148, 5 komoditas dengan BELI/JUAL, 2 resep produksi
    (`touch-06`).
  - `INTERAKSI` (setara F) → target NPC berganti dari "Sapa warga"
    menjadi "Bicara dengan Bima (Kurir UMKM)" (`touch-07`).
  - Dua jari: joystick + LOMPAT serentak (`touch-08`), lalu landscape
    `touch-09`/`touch-10` — semua tombol tetap di tempat, tidak tumpang
    tindih, joystick dan LOMPAT pindah benar.
  - Catatan jujur: `window.__ewStatus` tidak dipakai game (selalu
    "Game aktif. ..."), jadi status tiap panel dibuktikan dari isi
    screenshot, bukan dari teks itu.
- **Pemasangan nyata di HP Android** (Samsung SM-A155F, Android 16,
  1080×2340): HP pengguna sudah punya versi lama
  `versionName=0.11.0` (versionCode 11), lalu `adb install -r` APK
  rilis menaikkannya ke `versionName=0.13.0` (versionCode 13) dengan
  `Success` — tanda tangan debug sama (`CN=Entrepreneur World Debug`),
  jadi upgrade di tempat (tanpa uninstall, data demo lama tetap)
  terbukti berhasil. Catatan jujur: buka-game di HP itu tidak bisa
  diabadikan screenshot karena layar sedang dipakai pengguna, sehingga
  bukti render pada perangkat tetap dari APK-asli-di-webview dan
  harness Pixel 6; tidak ada klaim tangkapan layar HP.
- Screenshot tersimpan di `uji-visual-opsi-b/` (17 berkas: 14 web/desktop
  + 3 EXE), `uji-visual-opsi-b/apk/` (12 dari APK) dan
  `uji-visual-opsi-b/touch/` (10 berkas sentuh portrait+landscape).
  Hitungan ini sudah dicocokkan dengan isi folder, bukan ditulis dari
  ingatan. Folder sementara uji EXE, hasil ekstrak APK, dan
  tangkapan layar HP dihapus setelah verifikasi.

## Perbaikan bug laporan uji (20 Des 2026)

Dua bug yang dilaporkan pemilik produk: "di ujung blok pasti glitch" dan
"bangunan belum ada pintu". Keduanya diperbaiki di source, diuji, lalu
artefak dibangun ulang.

### Glitch di ujung blok

Penyebab: step-assist lama mengangkat kaki ke `posisi.y + 1,02` lalu
menyerahkan sisanya pada gravitasi, sehingga pemain melayang sesaat di
tepi blok dan tampak "bergetar"/jatuh lagi. Selain itu, gerak jatuh
memakai satu langkah per frame sehingga kecepatan tinggi bisa melompati
batas permukaan (menembus ujung blok).

Perbaikan:

- `VoxelWorld::atas_rintangan()` baru: menghitung puncak blok padat
  di dalam AABB tujuan, lalu `gerak_dengan_collision` menempelkan kaki
  tepat di puncak itu (bukan melayang 1,02 lalu jatuh).
- `VoxelWorld::gerak_vertikal()` baru: gerak vertikal dibagi
  sub-langkah maksimal 0,2 blok, dipakai fisika pemain di `main.rs`.
- Test regresi:
  - `jatuh_cepat_tidak_menembus_ujung_blok` lolos.
  - `step_satu_blok_menempel_di_permukaan` lolos.
  - `collision_celah_sempit_pintu_dan_sliding` (test lama) tetap lolos
    dengan perilaku baru.

### Bangunan belum punya pintu

Penyebab: bukaan pintu 2x3 blok sudah ada di fasad, tetapi daun pintu
hanya diletakkan di `z1 - 1` (di dalam fasad), sehingga dari luar terbaca
lubang kosong. Diagnosa: 128 pintu, `bukaan_kosong=128/128` - geometri
bukaan benar, yang hilang adalah daunnya.

Perbaikan:

- `Block::Door` masuk daftar tidak solid (`solid()`), jadi bukaan tetap
  bisa dilewati.
- Pass baru `pasang_daun_pintu()` (dipanggil setelah
  `bersihkan_jalur_pintu()`) memasang daun 2 blok x 3 tinggi tepat di
  bidang fasad `z1`.
- Daun dirender sebagai panel tipis 0,12 blok (`tambah_daun_pintu()`)
  agar terbaca sebagai pintu, bukan tambalan dinding; tekstur memakai
  tile pintu (44 = `oak_door_bottom`) dari paket Minecraft Opsi B.
- Test regresi: `setiap_bangunan_punya_pintu_terlihat_dan_bisa_dilewati`
  lolos (semua bangunan utama punya `Block::Door` di fasad dan bukaannya
  bukan solid). Test lama `pintu_dua_blok_interior_dan_jalur_masuk`
  disesuaikan (sel Air atau Door, wajib `!solid()`), lolos.

### Bug ikutan: kaki tertanam saat mendarat cepat

Saat mengaudit ulang jalur fisika ditemukan satu bug lain di kode
pendaratan (`main.rs`). Setelah `gerak_vertikal` berhenti, pendaratan
lama hanya menempelkan kaki bila permukaan blok berada di atas kaki:

```rust
let permukaan = dunia_aktif.permukaan_bawah(pemain.x, pemain.z, pemain.y + 0.01);
if permukaan <= pemain.y + 0.01 {
    pemain.y = permukaan;
}
```

Bila jatuh cepat membuat kaki berhenti dengan sebagian badan sudah
masuk KE DALAM blok lantai (mis. kaki 0,10 pada lantai berpermukaan
1,0), syarat itu tidak terpenuhi: pemain tetap tertanam, seluruh gerak
mendatar langsung menabrak, dan di layar terlihat seperti "glitch
diam di ujung blok".

Perbaikan: helper baru `VoxelWorld::tempelkan_permukaan()` selalu
mengangkat kaki ke permukaan blok padat di bawahnya (dengan cek agar
tidak menabrak bila langit-langit sangat rendah), dan fisika pemain
memakainya menggantikan blok pendaratan lama.

Test regresi: `pendaratan_cepat_mengeluarkan_kaki_yang_tertanam_di_blok`
(memastikan kaki 0,10 pada lantai 1,0 berakhir tepat di 1,0 dan tidak
menabrak lagi) dan `tempelkan_permukaan_tidak_merusak_pendaratan_normal`.

### Gate setelah perbaikan

- `cargo fmt --all`: bersih.
- `cargo test -p entrepreneur-world --offline`: **60 passed, 0 failed**.
- `cargo clippy -p entrepreneur-world --offline --all-targets -- -D warnings`:
  EXIT 0, 0 warning.
- `build-game.sh` (WASM) + `cargo build --release` (EXE) +
  `app-android/build-apk.sh` (APK): semua EXIT 0, artefak di tabel
  "Paket final".
- APK hasil perbaikan dipasang ulang di SM-A155F (`adb install -r`,
  `Success`, data demo tetap).
- Bukti visual pintu terlihat (`uJI-visual-opsi-b/baru-sepi/`):
  `dekat-01-orang-pertama.png` memperlihatkan daun pintu kayu 2 blok
  lebar x 3 tinggi terpasang di bidang fasad bangunan CreamWall di
  distrik (x -76..-68, z -20..-12), lengkap dengan kusen Log dan
  ambang merah; `dekat-02-pandangan-naik.png` menegaskan panel pintu
  menutup bukaan (bukan lubang kosong). Bidikan memakai spawn
  sementara di depan fasad, lalu `TITIK_SPAWN` dikembalikan ke
  `(0,0,8)` sebelum build final (WASM/EXE hash identik dengan build
  perbaikan, membuktikan spawn sementara tidak terbawa).
- Test mesh baru `daun_pintu_benar_benar_digambar_enam_muka`:
  `Block::Door` menghasilkan 6 muka per daun (18 muka untuk pintu
  3 tinggi), jadi pintu bukan sekadar data benar tetapi betul
  menghasilkan geometri yang digambar.
- Bukti visual tambahan di `uJI-visual-opsi-b/baru/`: 12 screenshot

### Bug laporan uji lanjutan: NPC terbang & rumput

Keluhan: "npc ada yang terbang" dan "rumput masih ngebug".

- NPC terbang terbukti lewat simulasi, bukan dugaan: menjalankan
  primitif loop pejalan selama 60 dtk menghasilkan **18 dari 118**
  pejalan dengan y di atas permukaan (terburuk 9 blok). Penyebabnya
  snap lama hanya jalan bila selisih tinggi <= 1,05 blok, sedangkan
  pejalan tidak punya kecepatan vertikal: begitu naik teras/undakan
  lalu melangkah keluar tepi, y-nya tertinggal.
- Perbaikan: `tempelkan_kaki_pejalan()` menempelkan kaki ke permukaan
  dan menolak langkah yang berakhir tanpa pijakan (jatuh > 1 tingkat
  atau kaki di air), sehingga NPC berhenti lalu memilih rute lain
  seperti perlakuan air. Spawn pejalan juga memakai `permukaan_bawah`
  mulai ketinggian rumah, bukan blok padat tertinggi (kanopi pohon).
- Hasil: simulasi 120 dtk -> **0/118 pejalan melayang**, jarak tempuh
  tetap wajar (4.973 blok/30 dtk), tes NPC lama tetap lulus.
- Tes regresi baru: `pejalan_tidak_melayang_setelah_lama_berjalan`,
  `pejalan_di_atas_teras_turun_setelah_keluar_tepi`.
- Rumput diaudit sampai angka: tile atas hasil impor `(84,109,51)`
  hijau merata, sisi baris atas `(88,115,54)` hijau lalu baris bawah
  `(136,99,70)` tanah - sudah sesuai model Minecraft (kubus dasar +
  overlay sisi bertint yang memang dipakai `susun_tile`). Tidak ada
  override rumput di `assets-lokal`, jadi tampilan murni dari pack.
- Tes regresi baru: `tile_rumput_atas_hijau_sisi_hijau_atas_tanah_bawah`.
- Bukti visual: `uji-rumput-taman/` (rumput Taman Kota pandangan
  bawah + sisi blok), `uji-rumput-sudut/` (rumput, air kanal, pagar,
  pohon dari dekat). Spawn sementara `(-26,0,-66)` dikembalikan ke
  `(0,0,8)` sebelum build final.

### Laporan lanjutan: "rumput tembus pandang" & folder pack editable

Keluhan pengguna setelah build pertama: "rumputnya itu seperti tembus
pandang", disertai daftar folder pack yang ingin bisa diedit sendiri.

- Penyebab dibuktikan pada jalur alpha, bukan ditebak dari gambar:
  PNG rumput dari pack pengguna **opaque penuh** (tile 0/1/2/32/33 =
  1024/1024 piksel alpha 255), jadi sumbernya bukan tekstur, melainkan
  aturan impor yang membiarkan blok padat menyimpan piksel setengah
  transparan. Pipeline gambar memakai `BlendFactor::SourceAlpha`
  dengan `depth_write: true`, sehingga muka blok ber-alpha sebagian
  diblend dan isi di belakangnya ikut terlihat.
- Perbaikan: `TILE_BERALFA` menandai hanya tile yang memang boleh
  ber-alpha (7, 9 kaca, 13 air, 25/26/27 tanaman-bunga, 34/35 daun,
  48 pagar, 49/50, 52). Semua tile blok padat lain dipaksa alpha 255
  saat impor, meniru cara Minecraft menulis blok padat ke depth
  buffer. Berlaku untuk zip penuh, folder pack, dan `assets-lokal/`.
- Tes regresi baru `blok_padat_opaque_daun_tetap_cutout`: tekstur
  rumput ber-alpha 70-90 wajib keluar opaque penuh, sedangkan daun
  wajib tetap cutout (hanya 0/255, ada lubang).
- Folder pack yang bisa diedit: `kandidat_deteksi` sekarang juga
  mencari folder `minecraft-assets-26.4.1`, `minecraft-assets`,
  `asset-pack`, `assets-minecraft` di samping EXE. `impor_otomatis`
  memproses folder sebagai lapisan tambahan lewat `gabung_tiles`,
  bukan pengganti, sehingga pack parsial (mis. hanya
  `textures/block`) tetap memakai tile lain dari zip penuh.
  Subfolder lain (`models`, `blockstates`, `atlases`, `font`, `lang`,
  `sounds`, `shaders`, `items`, `equipment`, `particles`,
  `post_effect`, `resourcepacks`, `texts`, `waypoint_style`) dan
  berkas `_all.json`, `_list.json`, `gpu_warnlist.json`,
  `regional_compliancies.json`, `sounds.json` tidak dihapus; engine
  hanya membaca `textures/block`.
- Urutan prioritas asset final: `assets-lokal/` > folder pack editable
  > zip pack penuh > importer Minecraft/Horizon lokal > bawaan.
- `assets-lokal/ui/` ternyata berisi 1.430 PNG tekstur blok sisa uji
  sebelumnya (bukan slot UI); dibersihkan supaya paket rilis hanya
  membawa `BACA.txt` sesuai kontrak.
- Bukti visual build final: `uji-rumput-final/` (5 shot termasuk dua
  NPC berjalan) dan `uji-rumput-final-sudut/` (3 shot rumput/kanal).
  Gate: **60 tes lulus**, `fmt --check` bersih, `clippy -D warnings`
  exit 0.

### Interaksi buka/tutup pintu (keluhan "pintu nggak bisa dibuka")

Keluhan: pintu bangunan tidak bisa diinteraksi. Diagnosa: daun pintu
hanya `Block::Door` dengan `solid() == false` dan panel selalu
digambar menutup penuh, jadi terlihat seperti pintu tapi bisa
ditembus dan tidak punya status.

- Varian blok baru `Block::DoorClosed`: menutup bukaan setebal daun
  0,12 blok dan **menghalangi pemain**. `Block::Door` sekarang berarti
  **terbuka** (berengsel di tepi kolom, menekuk ke dalam bangunan
  seperti pintu Minecraft 90 derajat).
- Pintu lahir **tertutup**; `pasang_daun_pintu()` hanya mengisi daun
  yang belum ada, jadi status buka/tutup pemain tidak di-reset.
- Collision `menabrak()` memakai `kotak_daun_pintu()` yang sama dengan
  meshing, jadi bentuk yang dilihat = yang menahan (pemain bisa
  berdiri di ambang, tidak tertahan seluruh kubus).
- `pintu_terdekat()` + `toggel_pintu()`: satu tombol F membuka/menutup
  **kedua** kolom pintu dobel 3 tinggi sekaligus, lalu chunk terdampak
  dimesh ulang lewat `mesh_chunk_paksa()` (jumlah muka dikoreksi agar
  tidak dobel-hitung).
- Prompt memprioritaskan "Buka pintu" di atas "Masuk ..." selama pintu
  tertutup (jalurnya memang terkunci), dan menawarkan "Tutup pintu"
  saat pintu terbuka.
- Test regresi baru: `pintu_bisa_dibuka_dan_ditutup_dengan_f` (status,
  `pintu_terdekat`, toggle bolak-balik stabil, blok non-pintu ditolak)
  dan `pemain_tertahan_pintu_tertutup_lalu_lewat_setelah_dibuka`
  (memakai `gerak_dengan_collision` yang sama dengan gameplay).
  Test lama diperbarui: 128 pintu tetap terpasang dan lahir tertutup.
- WASM hasil build baru `b13684397954ef37b3b575dd5a21825894b721468b97cd340e4f52d976f46813`
  (1.118.090 B) dan byte-identik dengan `assets/game/game.wasm` di
  dalam APK (diekstrak dari APK, bukan diasumsikan).
- APK dipasang ulang di SM-A155F dengan `adb install -r` (data demo
  tidak dihapus); `lastUpdateTime` 2026-12-20 08:37:46, versionCode 13,
  `base.apk` di HP hash-nya sama dengan rilis.
- EXE final diuji di folder bersih: proses hidup 18 detik tanpa crash,
  cache importer terbentuk (520.553 B), save terbentuk (232 B).

`dist-app/EntrepreneurWorld-App-Mandiri.zip` - root langsung berisi
`BACA-DULU.txt`, `EntrepreneurWorld.exe`, `EntrepreneurWorld.apk`,
`minecraft-assets-26.4.1.zip`, dan folder template `assets-lokal/`
(tanpa folder nested pembungkus).

| Berkas | Ukuran | SHA-256 |
| --- | ---: | --- |
| EntrepreneurWorld.exe (PE32+ GUI x86-64, belum ditandatangani) | 4.933.152 | `d810d7e04b522c69616b0c08f5e56cae65762c572b2ab79d2dfb5f87cda282d5` |
| EntrepreneurWorld.apk (v0.13.0 code 13, debug-signed, v2/v3 verify) | 619.307 | `4070eb49cd1764ae34b0962bb0014541dd02cbae6f7427ec75f649acafc13860` |
| minecraft-assets-26.4.1.zip (resource pack penuh) | 434.313.431 | `92d56a449db6867cb3ffc032e61a8dd8e2c9d96e100480b7bc76c18ba41cfa1e` |
| BACA-DULU.txt (changelog + skenario uji, termasuk skenario pintu no. 12) | 8.250 | `d479a46104fa2d0548ca68e86ae1fd590d8a66376ba0d8ea511572aa553152e9` |
| EntrepreneurWorld-App-Mandiri.zip | 436.838.049 | `0b4f79e94d9b2abad72898c6313c7f4a01ff806a1e928991949af46ff8480569` |
| WASM di dalam APK (`assets/game/game.wasm`) | 1.118.090 | `b13684397954ef37b3b575dd5a21825894b721468b97cd340e4f52d976f46813` |

## Batas jujur

- Belum teruji di PC/HP Fajar; hasil testimoni Fajar mengalahkan test
  offline ini.
- EXE belum ditandatangani (SmartScreen: More info → Run anyway), APK
  debug-signed.
- Bukan klon Minecraft penuh: tidak ada menaruh/memecah blok, air
  mengalir, crafting, atau hunger; hotbar hanya dekoratif; drag/
  buoyancy disederhanakan.
- Resource pack Minecraft penuh ikut dibundel dengan izin pemilik
  paket (Opsi B). APK/Web hanya menyematkan subset tekstur yang
  dipakai engine agar ukuran tetap wajar; sisa pack (model, item,
  entity, suara, bahasa) belum dibaca engine.
- Target wasm masih punya 17 warning dead-code (API UI lokal khusus
  desktop), tidak mengganggu build.
- FPS headless SwiftShader bukan angka perangkat Fajar.
