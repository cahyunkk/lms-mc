# Milestone 11 — Skin karakter + dunia luas (paket uji, menunggu testimoni Fajar)

Testimoni pemicu: world sudah oke, karakter belum; tempat masih
kurang luas. Skin commission Fajar: hak pakai penuh untuk proyek
menurut pernyataan Fajar.

## Skin karakter
- Renderer format skin Minecraft (`crates/game/src/karakter.rs`):
  64x64 modern + overlay kepala/badan/lengan/kaki, classic 4px /
  slim 3px, proporsi 8/12/12/12 diskala 1,8 blok, pivot bahu/
  pinggul, animasi jalan/lari/idle napas/lompat/interaksi, kepala
  menoleh, bayangan tanah. Avatar + 25 NPC + NPC interior sama.
- 26 skin bawaan: 16 orisinal per peran (prosedural dari nol,
  `assets-original/skins/`) + 10 skin commission Fajar disediakan
  2026-12-19, hak pakai penuh menurut pernyataannya, pembuat/
  atribusi belum diberikan (`assets-original/skins-fajar/`,
  desain tidak diubah, sha256 identik unggahan). Model terdeteksi:
  slim = Red Coat White Hair, Pink Slim, Gradient Dark, Blindfold
  Dress, Black Hair Black Hoodie, Axolotl Pink; classic = Purple
  Lava, Girl Emo, Girl Anime, Black And White Faceless.
  NPC cocok: Bima=Black Hair Black Hoodie, Maya=Girl Anime,
  Nadia=Axolotl Pink; peran formal tetap skin orisinal.
- Panel AVATAR (V): pratinjau DEPAN/SAMPING/BELAKANG, daftar
  8/halaman, MODEL Classic/Slim, IMPOR BERKAS/FOLDER, DETEKSI
  LOKAL, PAKAI KE NPC TERDEKAT, RESET KE BAWAAN, pilihan tersimpan.

## Importer skin lokal (`skin_lokal.rs`)
PNG 64x64 modern, 64x32 legacy (mirror per muka), HD kelipatan 64
downscale, zip multi-skin, Bedrock .mcpack/.zip (skins.json/
manifest.json), folder PNG, deteksi Horizon/.minecraft (EXE).
Validasi ukuran/format + error Indonesia, batas 64 skin, zip-slip
diabaikan, alpha base dipaksa opak (perilaku Java), overlay
dipertahankan. Cache lokal saja (IndexedDB web/APK, berkas native),
tidak diunggah/dibagikan. Fallback skin bawaan bila impor hilang.
Tidak ada skin Mojang/Marketplace/pihak ketiga tanpa hak di paket.

## Dunia luas (`voxel.rs`)
80x80 -> 256x256 (10,24x luas), tinggi 48, area main +-119,
chunk 16x16 total 256 (sebelumnya 36), streaming maks 2 mesh/frame
+ cache 176 chunk, render distance Dekat/Sedang/Jauh tetap.
18 distrik: Plaza Pusat, Galeri & Kios, Pasar Besar, Bank &
Koperasi, Gudang & Logistik, Sentra Kuliner, Studio Kreatif,
Permukiman Barat, Ruko Timur, Taman Kota, Dermaga Mahakam,
Kampung Tepi Mahakam, Pertanian, Perkebunan Timur, Hutan Pinus
Barat, Gunung Utara/Barat/Timur. 87 bangunan berfondasi, jalan
poros/cabang, kanal kota + Sungai Mahakam + 3 jembatan, lampu,
pohon, penanda. 25 NPC tersebar (13 distrik baru berdialog).
Peta besar (N) 256x256 + fast travel klik distrik, minimap lokal
112 blok mengikuti pemain, HUD distrik, kompas/misi jarak-arah.

## Uji
- cargo fmt bersih; cargo test --workspace: game 37/37, server
  21/21 (fixture classic/slim/legacy/overlay/HD/zip/mcpack/cache,
  streaming/fast travel voxel, skin bawaan 26).
- Clippy workspace lulus (warning gaya tersisa), wasm32 check lulus.
- Browser headless (SwiftShader, bukan GPU nyata): desktop FPS hub
  3,2, distrik jauh 3,8; HP 4,5. Ganti skin orisinal/Fajar/impor
  fixture zip, model toggle, pilihan tersimpan localStorage
  [1,0,-1,-1,-1], NPC/dialog, peta, fast travel Pasar/Dermaga/
  Gudang/Kuliner/Pertanian/Gunung, render distance, joystick HP.
  33 screenshot `uji-visual-milestone11/`.
- Belum teruji di PC/HP Fajar: FPS GPU nyata, pointer lock,
  multi-touch, file picker Android, deteksi skin Horizon nyata.

## Paket
dist-app/EntrepreneurWorld-App-Mandiri.zip root langsung:
BACA-DULU.txt, EntrepreneurWorld.exe (PE32+ GUI, belum
ditandatangani), EntrepreneurWorld.apk v0.11.0 code 11
(debug-signed, apksigner v2/v3 terverifikasi).
Zip 2.218.718 byte sha256
bd0dd1d43a67927fb7188bbf541ec000f4bfb490e811c58fd183121340a34cb9
EXE 3.561.984 byte sha256
c11cd3b445184f28d1fe428df57aec1dec51063d4c6d8b301f28b5c14b9caedf
APK 549.562 byte sha256
a482944344e342d2951103a015ea15e405fc84af9e6fcf95bd5aed479cca00b6
Tidak deploy; server/domain tidak disentuh. LMS penuh belum
tertanam di EXE/APK (demo lokal + progres lokal).
