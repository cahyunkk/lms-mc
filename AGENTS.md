# AGENTS.md — LMS Mulai Usaha Samarinda × Entrepreneur World (Rust)

Workspace Rust, 2 crate. Game macroquad (voxel engine) → WASM untuk web/APK dan native untuk EXE; server LMS Axum + SQLite + Maud. Semua logika di Rust; JS hanya glue macroquad.

## Perintah (dari root workspace)

```bash
cargo test --workspace            # semua test (game + lms-server)
cargo test -p entrepreneur-world <nama>   # satu test
cargo test -p lms-server <nama>
cargo fmt          # format (dipakai di bukti test milestone)
cargo clippy --workspace --all-targets
cargo run --release               # = lms-server, http://127.0.0.1:3100
./build-game.sh                   # game WASM -> static/game/
```

- Tidak ada Node/npm di toolchain proyek. Satu-satunya perkakas non-Rust adalah Python (`tools/generate_assets.py`, `generate_skins.py`, menghasilkan `assets-original/`) dan Node hanya untuk harness `tools/*.mjs`. Jangan menambahkan package manager baru.
- `default-members = ["crates/lms-server"]`, jadi `cargo run` tanpa `-p` selalu server.
- Mesin Windows ini **tidak** punya `cargo`/`rustup` di PATH; build/test harus dijalankan di lingkungan yang punya toolchain (README pakai shell POSIX).

## Build artefak game

- **WASM**: `./build-game.sh` butuh `rustup target add wasm32-unknown-unknown`, `bash`, dan **GNU `sed -i`** (jalan di Git Bash/WSL, bukan PowerShell).
- `crates/game/Cargo.toml` `[profile.release]` **diabaikan** Cargo karena crate ini member workspace; optimasi ukuran diberikan lewat `--config` di `build-game.sh`. Jangan "memperbaiki" profil di crate.
- **EXE Windows** (dicatat di `RUST-REWRITE-MILESTONE-8.md`): `cargo zigbuild --release -p entrepreneur-world --target x86_64-pc-windows-gnu`. Tidak ada script di repo; `cargo-zigbuild` harus terpasang.
- **APK**: `bash app-android/build-apk.sh` — aapt2 → javac → d8 → zipalign → apksigner, tanpa Gradle. Butuh `JAVA_HOME` (JDK 17+) dan `ANDROID_SDK` (default `~/.local/android-sdk`) dengan build-tools + `platforms/android-35`. Script menyalin **dulu** dari `static/game/`, jadi jalankan `build-game.sh` sebelum build APK.
- Versi APK/versionCode ada di `build-apk.sh` (`--version-code`, `--version-name`) — ubah di sana, bukan di manifest.
- Paket rilis: `dist-app/` (zip root flat: `BACA-DULU.txt`, EXE, APK, `assets-lokal/`). SHA-256 tiap rilis dicatat di `RUST-REWRITE-MILESTONE-*.md`.

## File yang dihasilkan — jangan diedit manual

- `static/game/{game.wasm,index.html,mq_js_bundle.js}`, `app-android/www/game/*`. Sumber game UI adalah `crates/game/index.html`; `static/game/index.html` hanya salinan build.
- `static/app.css` dibaca server lewat `include_str!` saat **kompilasi**: perubahan CSS butuh rebuild server, bukan reload.
- `crates/game/assets-original/**` di-embed dengan `include_bytes!` (atlas + 26 skin). Menghapus/merename berkas = build gagal. Atlas pack: `crates/game/ASSET-PACK.md` (grid 8×8, urutan indeks tetap, downscale 64→32 px).

## Struktur = kepemilikan logika

- `crates/game/src/main.rs` (~320 KB): loop game, input, HUD, menu, misi, ekonomi, NPC. `voxel.rs`: chunk meshing/AO/terrain/collision, collision pemain = `gerak_dengan_collision` + `posisi_bebas_terdekat` (dipakai juga NPC & test).
- `crates/game/src/asset_lokal.rs`: importer + folder `assets-lokal/`; `skin_lokal.rs`: skin, `karakter.rs`: renderer skin.
- `crates/lms-server/src/main.rs` (~330 KB): router, handler, template Maud, migrasi SQLite, dan test HTTP-nya. Kedua file raksasa ini adalah pola repo — cari dengan grep sebelum menambah modul baru.
- Test ada di blok `#[cfg(test)] mod tests` **di akhir file yang sama**, nama fungsi berbahasa Indonesia. Ikuti pola itu.
- Harness browser `tools/ew-m1*.mjs` (CDP, tanpa dependensi) memakai path Chromium Linux hardcoded (`~/.cache/ms-playwright/...`) — tidak jalan apa adanya di Windows; argumennya `<dir-static-game> <dir-output>` (komentar di `ew-m13.mjs` masih menyebut `ew-m12.mjs`).

## Lingkungan server

Variabel: `PORT` (3100), `LMS_BIND` (127.0.0.1), `LMS_DB` (lms.db), `LMS_ROOT` (.), `LMS_DATA_DIR` (data/), `LMS_ENV=production`, `LMS_ADMIN_EMAIL/PASSWORD`, `LMS_TRUST_PROXY`. Daftar lengkap `.env.example` + `deploy/DEPLOY.md`. Seed demo hanya non-produksi atau `LMS_SEED_DEMO=1`. Kesehatan: `/healthz`, `/readyz`. Jangan pernah commit `.env` atau membakar rahasia ke Dockerfile.

## Status unifikasi v0.14.0 (20 Des 2026)

- Satu sistem: LMS + Entrepreneur World — satu server (`/api/masuk`,
  `/api/dasbor`, `/api/avatar`, `/api/progres-game`, `/api/ringkasan-ekonomi`,
  Bearer + cookie, tabel `inventaris`), satu akun website/APK/EXE.
- EXE wajib login LMS: layar native di `crates/game/src/lms_native.rs`
  (HTTP polos tanpa crate baru), gate `FaseLms` di loop utama, seed
  server sebelum ekonomi dibaca; offline = antrean file sementara.
- Shell APK (`app-android/www/index.html` + MainActivity proxy `/api`).
- Uji CI: `tools/ew-unifikasi-e2e.mjs` (`UNIFIKASI_LULUS`),
  `tools/capture-exe-uji.ps1` (`EXE_UJI_LULUS`). Jangan kembalikan
  "mode demo lokal" di APK/EXE.

## Status Milestone 13 + patch lanjutan (v0.13.3)

- `RUST-REWRITE-MILESTONE-13.md` ada dan `README.md` memuat entri M13.
- Kode di **v0.13.1** (`crates/game/Cargo.toml`): spawn aman, fisika air
  Minecraft, animasi air 32 frame diputar, UI override 11 slot (semua
  slot terpakai), auto-pakai resource Minecraft/Horizon lokal, perbaikan
  audit M13 (cache Horizon kedalaman 8, NPC tidak masuk air, Bug A/B/C),
  dan 25 warning clippy/dead code host bersih.
- Patch v0.13.1: posisi rumput/bunga disamakan dengan model cross dan
  offset deterministik Minecraft; jalur asset terbundel Opsi B dicabut.
  WASM/EXE/APK hanya membawa asset bawaan orisinal. Tekstur Minecraft
  hanya dibaca runtime dari instalasi legal pengguna/`assets-lokal/`.
  Batas importer 1 GB.
- Audit base model v0.13.1 (bentuk boleh beda, base sama Minecraft):
  pagar tiang 6/16 + rel 2/16 berkoneksi tetangga, collision 1,5 blok;
  daun fancy (muka internal digambar, AO tetap); indeks mesh chunk u32
  sebelum `pecah_mesh`; pintu panel 3/16 cutout; papan tanda tipis
  tanpa collision; awning slab atas; bush offset XZ cross plant;
  langit digambar di antara bucket opak dan translusen; chunk
  disiapkan sampai radius render aktual saat spawn/fast travel/ganti
  jarak render; kamera near/far 0,1/320. Selisih yang masih ada
  (pintu 2x3 custom, path/carpet blok lantai penuh, atap kubus
  bertingkat bukan stairs, papan tanda satu arah, kaca kubus bukan
  pane) dicatat di BACA-DULU paket v0.13.1, bukan diklaim 100% sama.
- Paket uji v0.13.1 dibangun terpisah dari artefak historis v0.13.0;
  hash dan batas uji dicatat di `BACA-DULU.txt` paket yang dikirim.
- Belum: uji di perangkat Fajar. Target wasm masih punya 17 warning
  dead-code khusus API UI lokal desktop (tidak mengganggu build).

## Kontrak `assets-lokal/` (runtime, bukan build)

- Prioritas: **1) `assets-lokal/` pengguna > 2) importer Minecraft/Horizon lokal > 3) asset bawaan orisinal**; digabung per tile.
- Teksur: `block/` > `textures/block/` (juga `textures/blocks/`) > `assets/minecraft/textures/block/` > PNG di akar. UI: `ui/` > `textures/gui` > `assets/minecraft/textures/gui` (11 slot: panel, button, button_hover/`button_highlighted`, button_disabled, hotbar, hotbar_selection, icon_coin/map/mission/avatar/business).
- `manifest.txt` opsional (`nama_tile = berkas.png`); jalur `..` dan absolut **ditolak**.
- PNG 16/32/64/HD diskalakan ke tile 32×32; animasi air diputar (maks 32 frame); berkas rusak → fallback per tile + pesan status, bukan crash. Reload tanpa restart: MENU > MUAT ULANG ASSET LOKAL. Skin folder maks 64 berkas.
- EXE juga mendeteksi `.minecraft`/Horizon; override env: `EW_MINECRAFT_JAR`, `EW_MINECRAFT_DIR`; simpanan di samping EXE (`EW_SAVE_PATH`).
- Tes kontrak ada di `asset_lokal.rs` (mis. `folder_assets_lokal_override_rusak_skin_dan_reload`, `ui_prioritas_sprite_legacy_dan_rusak_fallback`) — jalankan bila menyentuh importer.

## Batasan aset Mojang

- **Jangan** membundel tekstur/model/suara/font/logo Mojang ke repo, `static/`, EXE, APK, atau zip. Jalur sah hanya impor lokal milik pengguna saat runtime (tidak diunggah; cache `entrepreneur-world-asset-cache.bin` / IndexedDB lokal).
- Repo aset ekstrak jar tanpa lisensi (mis. `InventivetalentDev/minecraft-assets`) sudah diputuskan **tidak dipakai** — jangan menambahkannya.
- Skin `assets-original/skins-fajar/` dibundel atas izin Fajar (atribusi pembuat belum ada). Jangan menambah skin pihak ketiga lain.
- Engine voxel diadaptasi dari Horizon (MIT) — `THIRD_PARTY_NOTICES.md` wajib diperbarui bila menambah turunan kode eksternal.

## Konvensi

- Komentar, nama fungsi, pesan UI, dan dokumen memakai Bahasa Indonesia. Pertahankan.
- Setiap milestone punya `RUST-REWRITE-MILESTONE-N.md` + entri di `README.md`; sebutkan bukti test nyata dan "batas jujur", jangan mengeklaim FPS/perangkat yang belum diukur.
- Deploy sungguhan belum pernah dilakukan; `deploy/` + `Dockerfile` hanya paket siap. Jangan deploy atas inisiatif sendiri.

- v0.13.3: koridor jalan bersih (arteri berhenti di tepi plaza,
  petak distrik tepi digeser, `bersihkan_koridor_jalan`), blok
  tangga papan stairs 4 arah di jembatan/dermaga/panggung, lompat
  integrasi Verlet tanpa jump-cut. Test game 71/71 + server 21/21.

- v0.13.4: HUD mobile ringkas (skala logis layar, tombol permanen
  hanya joystick/LOMPAT/INTERAKSI/MENU, sisanya di MENU), knob
  joystick mengikuti jari, dialog NPC tidak mengunci gerak.
  APK versionCode 18. Bukti headless `uji-visual-hud-mobile/`,
  belum teruji ulang di Samsung Fajar.
