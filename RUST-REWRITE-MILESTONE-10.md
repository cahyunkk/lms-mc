# Milestone 10 — Importer Auto-Detect + Visual Bawaan Dibersihkan

Tanggal: 19 Desember 2026. Status: paket uji terbuild dan teruji di mesin
Linux/browser headless; **belum teruji di PC/HP Fajar** — testimoni Fajar
adalah gerbang berikutnya. Dashboard 75% -> 85% (bukan 90+ sebelum uji
perangkat). Tidak deploy, server/domain tidak disentuh.

## Testimoni pemicu

Fajar atas M9: "masih jelek.. udah di bilang pake aja assetnya.. lu nggak
mau.. kocak lahh". Batasan tetap: asset Mojang tidak dibundel/disalin/
didistribusikan ke repo/EXE/APK/zip/server/screenshot publik dan app tidak
mengunduh asset Mojang untuk member. Jalur yang di-ACC Fajar tetap:
importer lokal dari instalasi legal pengguna + asset orisinal bawaan.
M10 membuat jalur Minecraft asli di PC pemiliknya terasa "tinggal pakai"
dan membersihkan visual bawaan.

## Diagnosis kenapa M9 masih jelek / importer terasa tidak ada

1. Importer M9 tersembunyi: tidak ada prompt pertama buka; pengguna harus
   berburu MENU > ASSET sendiri, dan mode bawaan adalah default diam-diam.
2. Deteksi M9 hanya `.minecraft` standar — folder `horizon`
   (%APPDATA%\horizon, tempat Horizon Fajar) dan instance launcher umum
   tidak dicari. Folder instance bersarang tidak dijelajahi.
3. Mapping M9 hanya tile 0-30. Tile dekorasi/fasad/varian 31-63 yang
   benar-benar terlihat (peti, tong, pintu, awning, pagar, semak, atap
   varian, jerami, dinding varian) tetap asset bawaan, jadi mode
   Minecraft lokal pun campur aduk separuh kota.
4. Status M9 tidak menyebut sumber terdeteksi maupun hitungan tile
   berhasil/gagal; error tidak menyebut folder yang dicari.
5. Visual bawaan M9: palet jenuh/ramai, dekorasi menumpuk di spawn,
   NPC/avatar raksasa ~2,4 blok, HUD desktop memakai joystick +
   tombol sentuh raksasa seperti HP, minimap besar.

## Importer auto-detect (M10)

- Deteksi saat pertama buka (native/EXE): `%APPDATA%\.minecraft`,
  `%APPDATA%\horizon`, `%LOCALAPPDATA%` yang sama, data `horizon-launcher`, instance Modrinth/
  Prism/MultiMC/ATLauncher/GDLauncher/CurseForge, jalur macOS/Linux,
  env `EW_MINECRAFT_JAR/DIR`, `minecraft-lokal.txt`, jar di samping game.
- Bila ditemukan dan pengguna belum pernah ditanya: prompt satu klik
  "Minecraft lokal ditemukan — Pakai tekstur Minecraft dari PC ini?"
  (PAKAI TEKSTUR MINECRAFT / PAKAI BAWAAN). Pilihan + flag "sudah
  ditanya" tersimpan; prompt tidak muncul berulang.
- Folder dijelajahi terbatas (kedalaman 5, lewati saves/logs): folder
  `assets/minecraft/textures/block(s)` dan jar/zip kandidat dicoba,
  yang tile-nya paling banyak menang (jar versi resmi diprioritaskan;
  jar mod kecil tidak mengalahkan jar Minecraft).
- Mapping lengkap: 63 dari 64 tile (semua kecuali tile 24 layar grafik
  usaha yang sengaja orisinal), termasuk varian kayu/batu/jalan/daun/
  kaca/air/pintu/peti/tong/awning/pagar/tanaman/jerami, nama modern +
  lama, tint biome, frame pertama animasi, fallback per tile.
- MENU: ASSET (pakai/kembali bawaan), DETEKSI ULANG / PILIH MANUAL
  (refresh auto-detect; dialog berkas Windows hanya bila auto gagal).
  Status menyebut sumber terdeteksi dan "x dari 63 tile (y tetap
  bawaan)". Error menyebut folder yang dicari + cara memilih manual.
- Cache hanya lokal di perangkat pengguna; tidak ada asset Mojang di
  repo/paket. Test hanya fixture jar/folder buatan sendiri berisi PNG
  dummy orisinal, termasuk struktur Horizon bersarang + jar mod
  pengganggu (`deteksi_dan_impor_struktur_horizon_fixture`,
  `mapping_mencakup_semua_tile_terlihat`).

## Visual bawaan dibersihkan

- Palet bawaan diharmoniskan di atlas (desaturasi lembut + hangat);
  tile impor pengguna tidak diubah.
- Clutter spawn/plaza dikurangi (tanaman/bunga/semak lebih jarang,
  area tengah plaza bersih), koin bonus lebih kecil.
- NPC/avatar diskalakan ke proporsi manusiawi ~1,9 blok (dari ~2,4).
- HUD desktop ringkas: joystick + tombol LOMPAT hanya tampil di mode
  sentuh/HP; kolom tombol PC lebih kecil, kartu misi dan minimap
  lebih ringkas. Tombol HP tetap besar.
- Screenshot sebelum: `uji-visual-milestone9-engine/`; sesudah:
  `uji-visual-milestone10-engine/` (hub/pasar/sungai/NPC/menu/panel/
  HP + 17 screenshot input). Penilaian jujur: HUD desktop jauh lebih
  bersih dan karakter proporsional; dunia bawaan masih ramai di pasar
  dan palet awning masih kuat — penilaian final testimoni Fajar.

## Bukti uji

- `cargo fmt --all -- --check` bersih; `cargo test --workspace`
  game **22/22** + server **21/21**.
- WASM `game.wasm` 863.005 byte; browser headless desktop+HP input
  nyata (diagonal, sprint, lompat, menu, panel kontrol tersimpan
  13 nilai, panel usaha, multi-touch HP) selesai tanpa error.
- FPS headless SwiftShader software rendah (desktop 2,5; HP 5,7) —
  bukan GPU nyata.
- Harness screenshot/input disalin dari /tmp ke `tools/ew-shot.mjs`
  dan `tools/ew-input.mjs` agar tidak hilang.
- Paket `dist-app/` zip root langsung 3 file: BACA-DULU.txt +
  EntrepreneurWorld.exe 3.248.128 byte (PE32+ GUI x86-64, belum
  code-signed) + EntrepreneurWorld.apk 443.066 byte v0.10.0
  debug-signed (apksigner v2+v3 lulus). Zip SHA-256
  `ce25fad98e7b0c4d3d648e3da7b4e1bd771442e3017d7bd63b41620028d32dec`.
  Tidak ada asset Mojang di paket.

## Cara testimoni (sederhana)

1. Ekstrak zip, klik dua kali `EntrepreneurWorld.exe`
   (SmartScreen: More info -> Run anyway).
2. Bila prompt "Minecraft lokal ditemukan" muncul, klik
   **PAKAI TEKSTUR MINECRAFT**, lalu screenshot hasilnya.
3. Bila prompt tidak muncul: MENU > DETEKSI ULANG / PILIH MANUAL,
   pilih `.jar` di `.minecraft\versions\<versi>\` atau folder
   `.minecraft`/`horizon`; status menu menunjukkan sumber + x/63 tile.

## Batasan jujur

Belum teruji di PC/HP Fajar: apakah auto-detect menemukan instalasi
Horizon/Minecraft Fajar yang sebenarnya, rasa controller, dialog
Windows/file chooser APK, performa GPU nyata, gamepad nyata. Di
web/APK browser tidak bisa auto-detect folder (tetap pilih berkas
manual). Font masih bawaan macroquad; papan tanda blank; tombol
INTERAKSI HP portrait sebagian tertutup (landscape disarankan). LMS
server penuh belum tertanam di EXE/APK (demo lokal + progres lokal;
sinkron di versi web).
