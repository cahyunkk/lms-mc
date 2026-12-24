# HANDOVER-AI — LMS Mulai Usaha Samarinda × Entrepreneur World

Repo ini adalah snapshot source lengkap **v0.13.4** (20 Desember 2026)
untuk dikerjakan AI/developer lain. Baca `AGENTS.md` dulu — itu aturan
kerja proyek dan tetap berlaku. Dokumen ini ringkasan status + cara
mulai; detail per milestone ada di `RUST-REWRITE-MILESTONE-*.md` dan
`README.md`.

## Langkah pertama setelah clone (wajib)

Aset PNG esensial disimpan sebagai base64 karena upload awal repo ini
hanya menerima teks. Pulihkan dulu, kalau tidak build game gagal
(`include_bytes!` atlas/skin):

```bash
bash binary-pack/restore-binary.sh        # Linux/macOS/Git Bash
# Windows: powershell -ExecutionPolicy Bypass -File binary-pack\restore-binary.ps1
```

Checksum arsip ada di `binary-pack/SHA256SUMS.txt`, daftar 145 PNG di
`binary-pack/FILES.txt`. Setelah terpulihkan, `binary-pack/` boleh
dihapus di commit berikutnya bila repo dikelola git biasa.

## Status v0.13.4

- **LMS website (Rust)**: Axum + SQLite (rusqlite) + Maud, auth Argon2,
  sesi cookie HttpOnly, 3 role, kursus/materi teks+PDF+video, kuis
  PG+esai bertimer, sertifikat PDF + verifikasi publik, forum,
  notifikasi, papan peringkat, jadwal, chatbot FAQ lokal, avatar profil.
- **Entrepreneur World (Rust/macroquad)**: engine voxel (chunk meshing,
  face culling, AO, atlas), kota 512×512, 28 distrik, NPC bernama +
  pejalan, pintu/interior, misi berurutan + sampingan, ekonomi
  (koin/inventaris/produksi/bursa), skin 64×64 (26 bawaan), peta besar
  + minimap + fast travel, renang/fisika air, base model blok disamakan
  parameter Minecraft (pagar rel 2/16 collision 1,5, cross plant
  offset deterministik, path 15/16, karpet 1/16, stairs atap, daun
  fancy, kaca cutout, air 0,875).
- **Integrasi LMS × game**: `/praktik` (login) menyematkan game WASM
  dengan deep-link misi + avatar; progres misi dikirim ke
  `POST /api/progres-game` (idempoten, urutan ditegakkan server),
  dashboard menampilkan koin/lencana; avatar sinkron dua arah.
  `/game/*` daftar putih ketat (index.html/game.wasm/mq_js_bundle.js).
- **App mandiri**: EXE Windows (native) + APK Android (WebView +
  WASM) berisi demo lokal + progres lokal, **bukan** LMS server penuh.
  LMS penuh ada di website. APK v0.13.4 versionCode 18; asset disajikan
  dari origin https virtual `appassets.androidplatform.net` (fetch
  `file://` ditolak WebView — itu akar bug "game gagal dimuat" lama).
  Installer Windows per-user (shortcut/uninstaller, assets-lokal/save
  tidak tertimpa) **ada di repo**: `app-windows/entrepreneur-world.nsi`
  (NSIS per-user ke `$LOCALAPPDATA\Programs\EntrepreneurWorld`),
  dibangun di CI job EXE dari `binary-pack/` yang di-restore.
- **Test terakhir**: `cargo test --workspace` game 79/79 + server
  21/21, clippy bersih, e2e lokal login→praktik→game→progres lulus.
  Pipeline CI GitHub Actions (`.github/workflows/build.yml`, 5 job:
  verify fmt+test+clippy → WASM → EXE+installer → APK → e2e LMS)
  terbukti hijau penuh di run `50600028568` (commit `2fa6e5e`);
  anotasi `::notice` membawa SHA-256 tiap artefak.

## Catatan UI/UX 24 Des 2026 (di atas v0.14.0, branch arena/dd38db84-lms-mc)

Perubahan tertulis (belum diverifikasi di perangkat nyata, lihat
`docs/PANDUAN-UJI-HP-PC-2026-12.md` untuk checklist uji penuh):

- Header LMS: sticky, lebih rendah di HP (48px), nav overflow-x
  geser + tanda aktif (warna + garis bawah emas + `aria-current`).
- `/praktik` sekarang hanya bilah game (DASBOR / LAYAR PENUH / PANDUAN)
  + game fullscreen (iframe 100dvh, `:fullscreen` didukung). Penjelasan
  misi & panduan pindah ke route terpisah **`/praktik/panduan`** (masih
  dengan header & nav aktif "Praktik Simulasi").
- Menu game kini layar penuh (17 tombol, ≥44 px, 2/3/4 kolom sesuai
  layar, PC grid di-center vertikal): LANJUT MAIN … Chat, Kembali ke
  Dashboard LMS (EXE native: KELUAR GAME), Reset Simpanan.
  Submenu KONTROL & SENSITIVITAS berisi Kualitas Otomatis/Manual,
  Volume 0-100, FPS tampil/sembunyi (debug HUD di pojok kanan atas).
- Mode kualitas 3 tingkat (Rendah/Sedang/Tinggi) + OTOMATIS dari FPS
  awal (sampel setelah pemanasan 1,25 s; <30 Rendah, <50 Sedang);
  simpanan baru default OTOMATIS. Batas NPC/avatar dirender 10/20/64
  terdekat; bayangan/langit/awan/burung berskala per level.
- Chat HP memakai bilah HTML (`#ew-chat` di `crates/game/index.html`,
  disalin ke `static/game/`) — keyboard virtual tidak menutupi kolom
  pesan/tombol KIRIM/SALURAN/TUTUP (bilah ikut naik via visualViewport);
  di desktop tetap kanvas. Chat tidak mengunci joystick/kamera (sentuh
  memakai flag tanpa chat). KIRIM nonaktif (abu) saat dunia bersama
  terputus. Semua tombol sentuh ≥ 44 px dan tidak tumpang tindih.
- Suara klik 660 Hz prosedural di website (semua a/button) dan di
  game (menu/chat/frasa/gabah), menghormati mute + volume; volume
  native dipakai juga di EXE.
- Bizzy: panel bayangan besar diberi jarak aman (`.panel-aman`,
  `h2.jarak-atas`, `p.teks-penjelasan` justify) — audit semua halaman
  HP/PC masih perlu screenshot sebagai bukti.

## Bug/uji terakhir (penting, jangan diklaim beres)

- HUD mobile v0.13.4 (panel misi ringkas bisa dilipat, minimap 84px,
  tombol permanen hanya joystick/LOMPAT/INTERAKSI/MENU, knob joystick
  mengikuti jari, dialog NPC tidak mengunci gerak) **baru terbukti
  headless, belum teruji ulang di Samsung SM-A155F Fajar**. Screenshot
  uji Fajar berikutnya adalah penentu.
- APK v0.13.3 terbukti masuk game di Samsung Fajar (HUD-nya yang
  menutupi layar, diperbaiki di v0.13.4). Installer/EXE v0.13.4 belum
  teruji di PC Fajar. FPS perangkat nyata belum terukur.
- Gap audit yang diketahui (tidak memblokir uji, catat sebelum
  deploy): lencana/peringkat praktik bisa dipalsukan via API tanpa
  main (kuis/sertifikat tidak terpengaruh), event_id lintas misi
  hilang diam-diam, timer kuis bisa dilewati POST langsung, kode
  sertifikat 32-bit tanpa rate-limit verifikasi, `LMS_ENV` salah ketik
  jatuh ke mode demo, `/game` tanpa `index.html` 404.
- Sudah dikerjakan di Milestone 14 (jangan daftar ulang sebagai
  sisa): alpha rumput/bunga + daun belang (pooling sadar-alfa
  `tiles_pack`), importer HD tangkai 1px (`region_ke_tile`
  box-average), pintu bukaan 1×2 facing/hinge/UV/collision, teks
  papan tanda (font5×7 asli), bangunan tepi jalan terpotong —
  audit koridor kini0 offender (test `jalan_bebas_dari_bangunan_terpotong`).
  Sisa prioritas3 yang belum: **tint oak** + regenerasi atlas
  (butuh `numpy`, pypi bisa tapi belum terpasang).

## Cara build/test/run

```bash
bash binary-pack/restore-binary.sh   # sekali setelah clone
cargo test --workspace               # game + lms-server
cargo fmt --check
cargo clippy --workspace --all-targets
./build-game.sh                      # WASM -> static/game/ (butuh target wasm32 + GNU sed)
cargo run --release                  # LMS http://127.0.0.1:3100
```

Akun demo lokal (seed hanya non-produksi): `siswa@mulaiusaha.id /
siswa123`, `instruktur@mulaiusaha.id / instruktur123`,
`admin@mulaiusaha.id / admin123`. Produksi: `LMS_ENV=production`
mematikan seed demo; admin dari `LMS_ADMIN_EMAIL/PASSWORD`. Lihat
`.env.example` + `deploy/DEPLOY.md`.

- **EXE Windows**: `cargo zigbuild --release -p entrepreneur-world
  --target x86_64-pc-windows-gnu` (butuh cargo-zigbuild + zig).
- **APK**: `./build-game.sh` lalu `bash app-android/build-apk.sh`
  (JDK 17+, Android SDK build-tools + platforms/android-35; tanpa
  Gradle). Naikkan versionCode di `build-apk.sh` tiap rilis.
- File hasil build jangan diedit manual: `static/game/*`,
  `app-android/www/game/*` (sumber UI game: `crates/game/index.html`).

## Arsitektur singkat

- `crates/lms-server/src/main.rs` — router, handler, template Maud,
  migrasi SQLite, test HTTP (file raksasa, pola repo; grep dulu).
- `crates/game/src/main.rs` — loop game, input, HUD, menu, misi,
  ekonomi, NPC. `voxel.rs` — meshing/AO/terrain/collision.
  `asset_lokal.rs` — importer + `assets-lokal/`. `skin_lokal.rs`,
  `karakter.rs` — skin.
- `static/app.css` — design Blocky Voxel (dibaca `include_str!` saat
  kompilasi; ubah CSS = rebuild server).
- Test di blok `#[cfg(test)]` akhir file yang sama, nama Bahasa
  Indonesia. Komentar/UI/dokumen Bahasa Indonesia. Jangan tambah
  package manager baru; Node hanya harness `tools/*.mjs`, Python hanya
  generator asset/skin.

## Roadmap berikutnya

1. Uji v0.13.4 di Samsung + PC Fajar (HUD, joystick, FPS, installer).
2. **Online multiplayer**: pemain ketemu di kota yang sama, progres
   tiap akun terpisah (misi/koin/inventaris/avatar/posisi per
   pengguna di server; state kota bersama). Fajar akan memberi update
   kota/konten lebih lanjut. Desain server-authoritative disarankan;
   progres praktik saat ini masih client-authoritative dan bukan nilai
   resmi.
3. Deploy hanya setelah Fajar menyetujui: verifikasi source live
   dulu, hanya subdomain `lms.wangstore.my.id`, root/`www` toko
   jangan disentuh, backup + rollback (`deploy/DEPLOY.md`).

## Batasan keras

- **Jangan deploy** ke server live atas inisiatif sendiri.
- **Jangan bundel asset Mojang** (tekstur/model/suara/font/logo) ke
  repo/EXE/APK/zip. Jalur sah: importer runtime dari instalasi
  Minecraft legal milik pengguna sendiri / folder `assets-lokal/`
  pengguna, tidak diunggah. Member tanpa Minecraft harus tetap bisa
  main penuh dengan asset orisinal bawaan. Repo ekstrak jar tanpa
  lisensi (PrismarineJS/InventivetalentDev minecraft-assets) tidak
  dipakai. Skin `assets-original/skins-fajar/` dibundel atas izin
  Fajar (atribusi pembuat belum ada); jangan tambah skin pihak ketiga.
- Jangan pakai auth bypass/cracked launcher/akun bersama.
- Jangan commit `.env`, database, kredensial, `target/`, hasil build
  (WASM/EXE/APK), folder `uji-*/`, `dist-app/`, cache asset pengguna.
- Hasil uji perangkat Fajar mengalahkan test offline; jangan klaim
  "selesai/teruji" untuk yang belum dia coba.
