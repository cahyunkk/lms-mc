# LMS Mulai Usaha Samarinda × Entrepreneur World — Rombak Rust

Rombak ulang **dari nol** memakai Rust. File zip handover hanya referensi
fitur/konten; kode Next.js lama tidak dipertahankan. Design memakai
Blocky Voxel (`DESIGN-minecraft.md`): obsidian/pasir, hijau rumput, bevel,
sudut siku-siku, tanpa aset resmi Minecraft.

## Arsitektur

| Bagian | Pilihan | Alasan |
| --- | --- | --- |
| Server LMS | Axum (Rust) | Cepat, type-safe, satu binary |
| Database | SQLite via rusqlite (bundled) | Sama seperti versi lama, tanpa server DB terpisah |
| Template | Maud server-rendered | HTML dari Rust, JavaScript nyaris nol |
| Auth | Argon2 + sesi cookie HttpOnly | Hashing standar, sesi bisa dicabut di DB |
| Game | Engine voxel kelas Horizon (chunk meshing, face culling, atlas, AO) di macroquad → WebAssembly | Basis Horizon yang diminta Fajar, diport ke WASM; lihat `THIRD_PARTY_NOTICES.md` |
| CSS | Satu file `static/app.css` | Token Blocky Voxel, tanpa framework |

Semua logika aplikasi dan game dalam Rust. JavaScript hanya glue bawaan
macroquad (`mq_js_bundle.js`) untuk memuat WASM.

## Struktur

```
crates/lms-server/   server Axum + halaman LMS
crates/game/         Entrepreneur World (macroquad, target wasm32)
static/app.css       design system Blocky Voxel
static/game/         index.html + game.wasm + mq_js_bundle.js (hasil build)
deploy/              DEPLOY.md + contoh systemd/Nginx/Caddy (subdomain LMS saja)
scripts/             backup.sh + restore.sh (SQLite + berkas unggahan)
Dockerfile           image multi-stage (game WASM + server, runtime non-root)
.env.example         contoh variabel lingkungan tanpa rahasia
build-game.sh        build ulang game WASM
```

## Menjalankan lokal

```bash
# sekali saja: toolchain Rust + target WASM
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add wasm32-unknown-unknown

./build-game.sh          # bangun game WASM ke static/game/
cargo run --release      # server di http://127.0.0.1:3100
```

Variabel lingkungan: `PORT` (default 3100), `LMS_BIND` (default
`127.0.0.1`), `LMS_DB` (default `lms.db`), `LMS_ROOT` (default `.`,
untuk menemukan `static/`), `LMS_DATA_DIR` (default `data/`, unggahan
PDF/video materi). Produksi: `LMS_ENV=production` (cookie `Secure`,
HSTS, seed demo mati), admin awal dari `LMS_ADMIN_EMAIL` +
`LMS_ADMIN_PASSWORD` (+ `LMS_ADMIN_NAME`), `LMS_TRUST_PROXY=1` hanya di
belakang reverse proxy lokal. Daftar lengkap: `.env.example` dan
`deploy/DEPLOY.md`.

Akun demo lokal (seed hanya non-produksi, atau `LMS_SEED_DEMO=1`
eksplisit): `siswa@mulaiusaha.id / siswa123`,
`instruktur@mulaiusaha.id / instruktur123`,
`admin@mulaiusaha.id / admin123`. Di produksi akun demo tidak dibuat
dan petunjuk demo tidak tampil di halaman masuk.

## Dunia bersama multiplayer (metaverse)

Pemain login memakai **akun LMS yang sama** lalu masuk kota virtual
yang sama: avatar bergerak realtime, nama di atas avatar, chat
global/distrik/bisik, emote, misi kelompok (maksimal +25 koin/akun/hari
WITA, reset 00:00), posisi terakhir tersimpan di server, dan indikator
online di dasbor. Transport = `ws://<server>:3100/ws` lokal atau
`wss://<server>/ws` HTTPS, memakai tiket sekali pakai 60 detik dari
`POST /api/ws-tiket` dengan sesi LMS, bukan token LMS di URL. Satu repo,
satu akun LMS per pengguna, satu database; progres per akun tidak
tercampur. Offline hanya cache sementara di perangkat; gamifikasi
(misi, badge, koin, kuis) bukan bukti metaverse.

```bash
LMS_SEED_DEMO=1 ./target/debug/lms-server   # server + WS /ws
```

Cara uji dua akun, protokol, batas performa (20 pemain/ruang, 60
global), dan daftar fitur yang belum ada: **[docs/METAVERSE.md](docs/METAVERSE.md)**.
Uji otomatis: `cargo test -p lms-server --test beban_metaverse`
(21 klien WebSocket headless) + job CI `uji metaverse` (dua Chrome, dua
akun, screenshot di artefak `uji-metaverse`). Keduanya membuktikan server
dan website saja, **bukan APK Samsung/EXE atau FPS 20 avatar di perangkat**.
Metaverse hanya terbukti penuh ketika dua akun LMS asli pada perangkat
nyata saling melihat avatar bergerak dan bertukar chat dua arah; tanpa
bukti itu, klaim perangkat/FPS tetap belum terbukti.

## Avatar profil → game

Di **Profil → Avatar Praktik** pengguna memilih warna pakaian,
aksesori, dan topi dari daftar putih (tersimpan di DB, pratinjau CSS).
Halaman praktik meneruskannya ke iframe game sebagai parameter
tervalidasi `?avatar=<warna>-<aksesori>-<topi>`, mis.
`/game/index.html?misi=ide-usaha&avatar=biru-kacamata-topi-anyaman`
(iframe `loading="lazy"`). Nilai yang mungkin:

- warna: `hijau biru merah kuning ungu hitam`
- aksesori: `tidak-ada kacamata syal ransel`
- topi: `tidak-ada cap kupluk topi-anyaman`

## Asset Minecraft lokal (opsional, Milestone 9)

Entrepreneur World **tidak membundel asset Mojang** (tekstur/model/
suara/font/logo) di repo, server, EXE, APK, atau zip distribusi, dan
member tanpa Minecraft tetap bermain penuh dengan asset bawaan
orisinal. Pemain yang **memiliki Minecraft legal** boleh, atas
pilihannya sendiri, memakai tekstur blok dari instalasinya sendiri
yang dibaca **lokal di perangkatnya** saat runtime:

- Di game: **Esc/MENU → ASSET: BAWAAN / MINECRAFT LOKAL** dan
  **PILIH ASSET LOKAL...**. Pilihan tersimpan; tile yang tidak
  ditemukan/gagal dibaca otomatis memakai asset bawaan.
- **EXE/desktop**: game mendeteksi folder `.minecraft` standar
  (Windows `%APPDATA%\.minecraft`, macOS
  `~/Library/Application Support/minecraft`, Linux `~/.minecraft`)
  dan memakai jar versi terbaru di `versions/<versi>/<versi>.jar`.
  Tombol PILIH membuka dialog berkas (Windows) untuk memilih `.jar`
  versi Minecraft atau asset/resource pack `.zip` milik sendiri.
  Alternatif manual: tulis satu baris jalur jar/folder instalasi di
  `minecraft-lokal.txt` di samping game, atau set env
  `EW_MINECRAFT_JAR`/`EW_MINECRAFT_DIR`. Folder `assets`/
  `assets/minecraft/textures/block` juga diterima.
- **Web/APK**: browser tidak bisa membaca folder instalasi, jadi
  PILIH ASSET LOKAL membuka pemilih berkas untuk `.jar`/`.zip` milik
  pengguna (di APK lewat file chooser Android). Berkas hanya dibaca
  di perangkat itu dan di-cache di IndexedDB lokal browser agar tidak
  perlu memilih ulang; tidak diunggah ke server LMS.
- Yang dibaca hanya `assets/minecraft/textures/block/*.png` yang
  dipetakan ke blok Entrepreneur World (rumput, tanah, batu, pasir,
  kayu, daun, papan, kaca, bata, atap, jalan, air, cobble, dinding,
  emas, lampu, karpet, rak buku, tanaman/bunga, salju, kerikil;
  nama modern + lama, tekstur animasi diambil frame pertama, tekstur
  bertint biome diwarnai). Layar grafik usaha dan dekorasi orisinal
  tetap asset bawaan.
- Cache hasil ekstraksi di EXE (`entrepreneur-world-asset-cache.bin`
  di samping simpanan) dan IndexedDB di web/APK adalah milik
  pengguna di perangkatnya: **jangan dibagikan/diunggah** bersama
  paket game. Reset simpanan lokal menghapus cache ini dan kembali
  ke asset bawaan.

## Deploy

Paket deploy lokal (belum dijalankan ke server live): `Dockerfile`
multi-stage, contoh systemd/Nginx/Caddy khusus `lms.wangstore.my.id`,
script backup/restore, dan panduan lengkap deploy/rollback/checklist
di `deploy/DEPLOY.md`. Operasional: `/healthz`, `/readyz`, log
terstruktur `key=value`, graceful shutdown SIGTERM/Ctrl-C, header
keamanan + CSP (kompatibel WASM/YouTube), pembatas laju
masuk/daftar/asisten/unggah, batas sesi kedaluwarsa + jumlah.

## Roadmap paritas fitur zip

Selesai (Milestone 1): beranda, login/logout 3 role (seed), dashboard siswa,
daftar & detail kursus, materi + tandai selesai, kuis pilihan ganda dinilai
server, progres tersimpan, Praktik Simulasi terproteksi, game 3D WASM
(plaza, NPC, EW Coin, gerak WASD/sentuh, kamera Q/E).

Selesai (Milestone 2): registrasi siswa + enrollment, CRUD kursus/materi/
kuis/soal admin-instruktur + persetujuan admin, materi teks + embed video
YouTube aman, kuis essay + timer, sertifikat PDF + verifikasi publik,
pemetaan materi→misi + deep-link area game, tiga area misi di game,
sinkronisasi progres game→LMS idempoten + badge dashboard, forum per
kursus, notifikasi dasar. Detail: `RUST-REWRITE-MILESTONE-2.md`.

Selesai (Milestone 3): unggah PDF/video lokal + streaming Range, edit
soal, registrasi instruktur menunggu persetujuan admin, profil lengkap,
papan peringkat transparan, kalender jadwal belajar, chatbot Asisten Usaha
lokal tanpa API eksternal, interior 4 ruangan game, ekonomi game
(toko/produksi/bursa deterministik/misi harian/laporan usaha) + ringkasan
tersinkron idempoten, NPC mentor, musik/SFX prosedural dengan mute.
Detail: `RUST-REWRITE-MILESTONE-3.md`.

Selesai (Milestone 4, server+deploy): kustomisasi avatar profil
(daftar putih, pratinjau CSS, parameter iframe game), lokalisasi
tampilan (Dasbor/Lencana/Esai, tanggal WITA, angka/ukuran Indonesia),
mode produksi (cookie Secure, CSP/header keamanan, pembatas laju,
batas sesi, seed demo terkunci, admin awal dari env), /healthz +
/readyz, log terstruktur, graceful shutdown, cache statis + ETag,
Dockerfile multi-stage non-root, contoh systemd/Nginx/Caddy subdomain
LMS saja, backup/restore SQLite+berkas, DEPLOY.md. Server live tidak
disentuh.

Selesai (Milestone 5, engine voxel Horizon): dunia plaza 80x30x80
blok dalam 36 chunk (35.267 muka terlihat), terrain bertingkat
bernoise, sungai + jembatan + kolam, pohon/rumput/bunga, bangunan
usaha blok detail (dinding/jendela kaca/pintu/atap bertingkat/
cerobong/tanda/lampu), atlas 31 tekstur pixel 16x16 orisinal,
pencahayaan kardinal + ambient occlusion per vertex, kabut jarak,
awan/matahari voxel, interior 4 ruangan voxel, kamera drag/QE +
orang pertama/ketiga (C), lompat (Space/tombol LOMPAT) + collision
AABB + step-assist. Misi/ekonomi/avatar/kualitas/suara/deep-link/
sinkronisasi LMS tetap. Detail: `RUST-REWRITE-MILESTONE-5.md`.

Selesai (Milestone 8, app mandiri + fondasi fungsi): Horizon bukan
jalur utama (member tanpa akun Minecraft terkunci). Game mandiri
diperbaiki: jarak render Dekat/Sedang/Jauh, chunk tidak bolong, bug
mesh tanaman, menu jeda/pengaturan, joystick multi-touch, sprint/zoom,
kamera anti-tembus, 12 NPC bernama berdialog, misi wajib urut 1-2-3
(game+server), kompas/panah/jarak/minimap, simpan per pengguna,
antrean sinkron jujur, produksi persisten, loading/error/retry,
simpanan native. Paket di `dist-app/`: `EntrepreneurWorld.exe`
(Windows GUI, cross-build zigbuild), `EntrepreneurWorld.apk`
(Android debug-signed, shell LMS demo + game WASM, build
`app-android/build-apk.sh`), zip root flat + `BACA-DULU.txt`.
Belum teruji di PC/HP Fajar. Detail: `RUST-REWRITE-MILESTONE-8.md`.

Selesai (Milestone 13, v0.13.0): spawn/posisi aman, fisika pemain
dan air disamakan Minecraft Java (AABB 0,6x1,8, jalan 4,317, sprint
5,612, lompat 8,4, renang + naik tepi 1 blok), render air/daun/kaca
diperbaiki + frame animasi air lokal berputar (32 frame), UI override
lokal 11 slot (hotbar 9 slot + 5 ikon, panel/tombol) dari
`assets-lokal/ui/` atau `textures/gui` dengan reload tanpa restart,
importer cache Horizon kedalaman 8 + auto-pakai resource Minecraft
lokal saat pertama buka, NPC pejalan tidak masuk air, audit M13 dan
25 warning clippy/dead code bersih. Paket historis v0.13.0 pernah
memakai jalur asset terbundel Opsi B; jalur itu dicabut pada v0.13.1.
Detail historis: `RUST-REWRITE-MILESTONE-13.md`.

Patch v0.13.1: posisi rumput/bunga memakai geometri cross
0,05..0,95 dan offset deterministik Minecraft (Plant X/Z ±0,25,
Y turun 0..0,2; bunga X/Z saja). Build hanya membawa asset bawaan
orisinal; tekstur Minecraft dibaca runtime dari instalasi legal
pengguna/`assets-lokal/`, tidak dibundel ke WASM/EXE/APK/zip.
Belum teruji visual di PC/HP Fajar. Audit paralel lanjutan juga menambal NPC
melayang (separasi/unstuck snap, batas naik pagar), skin NPC
hanya peran 0-15, minimap kompak, panah kata, teks ellipsis,
alpha cutout biner, kamera far 160, dan UI override dari
jar/zip importer.

Patch v0.13.2: base model dilanjutkan — pagar menyambung ke muka
pendukung Minecraft (kubus penuh termasuk kaca),
pintu tekstur atas/bawah terpisah (tile 64 `oak_door_top`, atlas
72 tile, status tile x/64 + pintu bawah/atas eksplisit), UV kotak
model proporsional (tidak squeeze di muka tipis), path 15/16 dan
karpet 1/16 di atas lantai (collision/permukaan/step-assist
height-aware), tepi atap jadi stairs Minecraft (slab bawah + anak
tangga sisi dalam, sudut kuadran), panel HUD misi dipertinggi agar
baris sampingan tidak bertumpuk, hotbar selection override tampil
juga di atas hotbar bawaan, ikon avatar/usaha bawaan, contoh UI
lengkap 11 slot di template `assets-lokal/`. Pintu tetap bukaan
custom 2x3 (segmen tengah mengulang tile bawah). Belum teruji
visual di PC/HP Fajar.

Patch v0.13.3: tiga bug uji nyata Fajar — (1) blok di jalan:
arteri berhenti di tepi plaza pejalan kaki, petak distrik tepi
digeser menjauhi jalan cincin, lapak tidak menimpa jalan/
bangunan, koridor jalan dibersihkan dan permukaan Path
dipulihkan (2.307 blok penghalang y0..2 jadi hanya dek/rel
jembatan + tangga akses + karpet tipis); (2) blok tangga papan
stairs Minecraft 4 arah di kedua ujung jembatan, masuk
dermaga/pier, dan panggung studio; (3) lompat 1 blok: integrasi
Verlet (apex 1,10 blok di semua FPS, sebelumnya 0,90 pada
dt 0,05), jump-cut dihapus, step-assist dari path 15/16 bekerja.
Rumput/bunga/daun: daun diam seperti vanilla, daun jauh opak
fast-graphics, UV mediump, tint oak #59AE30, semak=fern.
Kotak kuning kecil (beacon/pintu/partikel/koin) dihapus total
dari visual dunia tanpa marker pengganti. Test game 71/71 + server
21/21. Belum teruji di PC/HP Fajar.

Patch v0.13.4: HUD mobile ringkas dari screenshot Samsung Fajar
(APK v0.13.3 berhasil masuk game tetapi HUD menutupi layar):
skala HUD dari ukuran logis layar, panel misi 300x82 (bisa
dilipat), minimap 84, hanya joystick/LOMPAT/INTERAKSI/MENU
permanen, RENDER/KUALITAS/SUARA/AVATAR/USAHA/PETA di MENU,
knob joystick mengikuti jari + asal mengikuti tarikan, dialog
NPC tidak mengunci gerak, banner/dialog/status ringkas, label
keyboard disembunyikan di sentuh. APK versionCode 18. Bukti
headless 800x360 + 2048x945 di uji-visual-hud-mobile/; belum
teruji ulang di Samsung Fajar.

Milestone 14 (lanjutan v0.13.4, 20 Des 2026): base model +
audit kota. Pintu bukaan 1×2 standar Minecraft (facing + hinge
per sel, slab 3/16, split tile atas/bawah, engsel deterministik,
jalur pintu tak memakan daun); teks papan tanda dari font piksel
orisinal 5×7 (50 glif) di region atlas yang sama (10.5 = 336/32,
2 muka, word-wrap); alpha rumput/bunga & daun belang diperbaiki
lewat pooling sadar-alfa di `tiles_pack()` + box-average importer
HD; audit kota `jalan_bebas_dari_bangunan_terpotong` — material
bangunan yang menabrak koridor jalan direkam + didiagnosis lewat
anotasi CI, dari56 offender (gazebo, layar kampus, bangku, peti,
palem, rumah perkebunan, perahu pelabuhan) turun ke0. Pipeline CI
GitHub Actions (verify → WASM → EXE+installer NSIS → APK → e2e
LMS) hijau penuh di run 50600028568; anotasi `::notice` membawa
SHA-256 artefak. Test game 79/79 + server 21/21. Installer NSIS
per-user kini ada di repo (`app-windows/entrepreneur-world.nsi`).
Belum teruji di PC/HP Fajar.

Milestone 15 / v0.14.0 (20 Des 2026): UNIFIKASI LMS + Entrepreneur
World — satu repo, satu server, satu akun lintas website/APK/EXE.
Server: endpoint `/api/masuk` + `/api/dasbor` + `/api/avatar` (Bearer
`pengguna_dari_auth`), tabel `inventaris`, CORS preflight, test
`unifikasi_api_bearer_dan_dasbor`. EXE: layar MASUK LMS native
(`lms_native.rs` — HTTP polos, sesi `entrepreneur-world-sesi.txt`,
antrean offline `entrepreneur-world-antrean.txt`) menggantikan mode
demo terpisah; seed status server sebelum dunia/ekonomi dibaca; gate
login di loop utama. Shell APK: login dasbor + proxy `/api` di
MainActivity (`X-EW-Body` base64). Glue game: `ewApiFetch` + antrean
`ew-antre-induk-v1`. Uji: `tools/ew-unifikasi-e2e.mjs` (gerbang
`UNIFIKASI_LULUS`) + `tools/capture-exe-uji.ps1` (gerbang
`EXE_UJI_LULUS`) di CI; BACA-DULU ditulis ulang. Tanpa deploy.

Belum: uji EXE/APK di perangkat Fajar, performa HP nyata terukur,
tint oak + regenerasi atlas (butuh numpy), prioritas sisa
(blok custom, kota lanjutan, fisika/kamera, HUD, online
multiplayer), deploy sungguhan ke server (manual mengikuti
`deploy/DEPLOY.md`), audit dependensi dengan `cargo audit`
(belum terpasang di mesin dev).
