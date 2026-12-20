# Rust Milestone 4 — Siap Rilis Offline

Selesai dan teruji lokal di `rust-rewrite/`. **Server live/domain tidak
disentuh, tidak ada deploy.** Semua logika Rust (Axum + SQLite + Maud;
game macroquad → WASM), design Blocky Voxel, kontras mode gelap/terang
WCAG AA dipertahankan.

## Yang selesai

### 1. Kustomisasi avatar
- Profil LMS (`/profil#avatar`): warna pakaian, aksesori, topi dengan
  pratinjau CSS blok kotak; tersimpan per pengguna di DB (migrasi
  idempoten, pengguna lama dapat bawaan).
- Kontrak tunggal LMS ↔ game:
  `?avatar=<warna>-<aksesori>-<topi>` dengan warna
  `hijau|biru|merah|kuning|ungu|hitam`, aksesori
  `tidak-ada|kacamata|syal|ransel`, topi
  `tidak-ada|cap|kupluk|topi-anyaman`. Validasi daftar putih di kedua sisi;
  nilai asing jatuh ke bawaan per komponen.
- Panel game **AVATAR (V)**: pratinjau, swatch warna, tombol aksesori/topi;
  perubahan langsung terlihat di avatar 3D (badan/lengan, kacamata, syal,
  ransel, topi pet, kupluk, topi anyaman), tersimpan di `localStorage`,
  dan disinkronkan ke profil LMS via `POST /api/avatar` (login + Origin +
  header event + daftar putih).

### 2. Lokalisasi Bahasa Indonesia
- UI LMS dan game Bahasa Indonesia (nama ruangan dwibahasa: Galeri Usaha
  (Business Gallery), Arena Tantangan (Challenge Arena), dll).
- Format tanggal `18 Desember 2026`, jam WITA, angka ribuan titik dan
  desimal koma di LMS maupun HUD/laporan game.

### 3. Performa
- `game.wasm` **693.978 → 461.525 byte (−33,5%)** lewat profil release
  (opt-level s, LTO, strip, panic abort); gzip ±172 KB.
- Mode kualitas **RENDAH/TINGGI** otomatis dari FPS awal (<45 → rendah)
  dan manual tombol KUALITAS / tombol K; rendah mengurangi dekorasi,
  partikel, garis kawat, dan jarak pandang.
- Iframe game `loading="lazy"`; cache statis aman (CSS/aset game 1 jam +
  ETag/304, halaman/API `no-store`).
- FPS headless SwiftShader belasan–30-an (perangkat lunak) sehingga
  otomatis memilih RENDAH; **performa HP nyata belum terukur**.

### 4. Keamanan produksi
- `LMS_ENV=production`: cookie `Secure; HttpOnly; SameSite=Lax`, HSTS.
- Header keamanan + CSP kompatibel WASM/YouTube (`wasm-unsafe-eval`,
  frame youtube-nocookie, `object-src 'none'`, nosniff, SAMEORIGIN,
  Referrer/Permissions/COOP/CORP). CSP masih memakai `'unsafe-inline'`
  untuk skrip/gaya inline yang ada.
- Pembatas laju: masuk, daftar, Asisten, unggah (429 + `Retry-After`).
  `LMS_TRUST_PROXY=1` hanya di belakang proxy lokal tepercaya.
- Sesi kedaluwarsa (bawaan 7 hari) dan maks 5 aktif per pengguna.
- Akun demo hanya non-produksi atau `LMS_SEED_DEMO=1` eksplisit.
- Admin awal dari `LMS_ADMIN_EMAIL/PASSWORD/NAME` (produksi min. 12
  karakter, dibuat sekali, tidak menimpa, tidak dicatat ke log).
- Dependensi tak terpakai dibuang. `cargo audit` tidak terpasang di mesin
  ini; jalankan sebelum go-live (dicatat di DEPLOY.md).

### 5. Operasional
- `/healthz` dan `/readyz` (DB + berkas game), log `key=value` tanpa
  rahasia/query/cookie, graceful shutdown SIGTERM/Ctrl-C.
- `scripts/backup.sh` (snapshot SQLite online + berkas + SHA-256 +
  retensi) dan `scripts/restore.sh` (verifikasi checksum/integritas,
  konfirmasi ketik `RESTORE`, salinan keselamatan `pre-restore-*`).
- Migrasi DB idempoten dari skema lama.

### 6. Paket deploy offline
- `Dockerfile` multi-stage (build WASM + server, runtime Debian slim
  non-root, healthcheck, volume `/data`), `.dockerignore`,
  `.env.example` tanpa rahasia.
- `deploy/lms.service` (systemd), `deploy/nginx-lms.conf`,
  `deploy/Caddyfile` — hanya `lms.wangstore.my.id`; root/www toko tidak
  diatur.
- `deploy/DEPLOY.md`: panduan Docker/systemd, proxy, masuk pertama,
  backup/restore, rollback, checklist keamanan go-live.
- Docker tidak tersedia di mesin ini, jadi paket diuji dari direktori
  bersih: binary release + artefak disalin, mode produksi `/healthz` dan
  `/readyz` siap, login admin env + cookie Secure, login demo ditolak,
  SIGTERM bersih, backup → rusak → restore terverifikasi. Dockerfile
  perlu `docker build` pertama di mesin ber-Docker.

## Bukti uji
- `cargo fmt --all --check` bersih; clippy server dan game (wasm32)
  `-D warnings` bersih.
- `cargo test` server **21/21** + game **3/3**; release build lulus
  (binary ±5,9 MB, `game.wasm` 461.525 byte).
- Uji HTTP produksi: header/HSTS/CSP, tanpa petunjuk demo, cookie Secure,
  avatar invalid 400/valid 303, parameter avatar + lazy di praktik,
  ETag, 429 pembatas laju, migrasi skema lama idempoten.
- Browser nyata (Chromium headless): **8/8 lulus** — login siswa, ubah
  avatar profil merah/kacamata/topi pet, iframe menerima
  `avatar=merah-kacamata-cap`, game memuat avatar yang sama, panel
  kustomisasi terbuka, desktop terang dan HP gelap tanpa overflow.
  Satu galat konsol `glBindTexture` dari glue macroquad di WebGL
  perangkat lunak; game tetap render dan bermain.
- Screenshot `uji-visual-milestone4/`: desktop profil avatar, desktop
  praktik + panel avatar, HP beranda gelap, HP praktik gelap.

## Checklist sebelum go-live (manual, butuh persetujuan)
1. `docker build` pertama / build release di server tujuan.
2. `cargo audit` dan pin image dasar ke digest.
3. Isi `.env` produksi (admin awal kuat, `LMS_TRUST_PROXY` sesuai proxy).
4. Arahkan hanya subdomain `lms.wangstore.my.id`; jangan sentuh root/www.
5. Uji HP nyata (FPS, sentuh, audio) dan backup pertama + uji restore.
6. Verifikasi sertifikat HTTPS, cookie Secure, dan `/readyz` dari luar.

## Risiko tersisa
- Performa dan rasa main di HP nyata belum terukur.
- Dockerfile belum teruji build sungguhan; CSP masih `'unsafe-inline'`.
- Pembatas laju in-memory satu instance.
- Teks seed lama di DB yang sudah ada tidak diperbarui otomatis.
- Deploy sungguhan tetap menunggu persetujuan dan akses server dari Fajar.
