# Panduan Uji HP & PC — Header, Praktik Fullscreen, Menu Game, Chat, Bizzy

Dokumen ini menjelaskan cara membangun dan memverifikasi perubahan UI/UX
(header, halaman praktik layar penuh, menu game layar penuh, tombol chat,
suara klik, teks rapi) di **PC dan HP Samsung SM-A155F (landscape/portrait)**.

Status jujur per 24 Desember 2026: perubahan sudah ditulis ke kode dan
lolos pemeriksaan manual terbatas (tidak ada toolchain Rust/browser/perangkat
fisik di mesin penulisan). Semua langkah verifikasi di bawah **harus diulang
di mesin build + HP/PC pengguna** sebelum diklaim lulus. Jangan deploy ke live.

## 1. Prasyarat

- Rust toolchain (`cargo`) + target `wasm32-unknown-unknown`.
- Node.js (hanya untuk harness uji bila dipakai).
- Server uji lokal: `LMS_SEED_DEMO=1 ./target/debug/lms-server` pada `PORT=3100`.
- Dua akun demo lokal (mis. `siswa@mulaiusaha.id/siswa123` dan
  `instruktur@mulaiusaha.id/instruktur123`) untuk multiplayer.
- Samsung SM-A155F fisik bila tersedia (atau Chrome DevTools device mode +
  remote debugging APK untuk uji nyata).

## 2. Build & jalankan

```bash
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets
./build-game.sh                       # WASM; menyalin index.html ke static/game/
cargo build -p lms-server             # server LMS
LMS_SEED_DEMO=1 ./target/debug/lms-server
# APK:  app-android/build-apk.sh
# EXE:  app-windows/ (ikuti README di folder)
```

Buka `http://127.0.0.1:3100/` → login → **Praktik Simulasi**.

## 3. Daftar uji manual (PC)

1. **Header PC**: logo + nav (Beranda … Profil/Kelola/Keluar), tanda aktif
   (warna + garis bawah emas) berpindah sesuai halaman; tidak terlalu tinggi.
2. **Halaman praktik**: hanya bilah game (DASBOR / judul / LAYAR PENUH /
   PANDUAN) + iframe game; tidak ada teks penjelasan menutupi game.
3. **LAYAR PENUH**: iframe menjadi fullscreen; tombol berubah
   "KELUAR PENUH".
4. **PANDUAN**: membuka `/praktik/panduan` — penjelasan misi, kontrol,
   ringkasan ekonomi, tombol MULAI MISI, KEMBALI KE GAME.
5. **Menu game**: tombol MENU/Esc membuka layar penuh (Lanjut Main, Jarak
   Render, Kualitas Rendah/Sedang/Tinggi, Suara, Kamera, Asset, Kontrol &
   Sensitivitas, Layar Penuh, Kembali ke Plaza, Peta, Bantuan, Usaha,
   Avatar/Skin, Chat, Kembali ke Dashboard LMS, Reset Simpanan). Semua
   tombol ≥ 44 px, tidak bertumpuk, ditekan = gelap + geser.
6. **Pengaturan (submenu KONTROL & SENSITIVITAS)**: sensitivitas mouse/sentuh,
   Invert Y, ukuran/opacity tombol sentuh, sisi joystick, mode mouse,
   **Kualitas Otomatis/Manual**, **Volume 0-100**, **FPS tampil/sembunyi**.
7. **Debug FPS**: aktifkan "FPS: TAMPIL" → pojok kanan atas menampilkan
   `FPS xx • RENDAH/SEDANG/TINGGI`.
8. **Chat desktop**: Enter membuka, ketik, Enter kirim, Tab ganti
   global/distrik/bisik, Esc tutup; klik tombol CHAT/kirim/frasa memutar
   klik pendek 660 Hz; titik hijau = terhubung; OFFLINE/MENYAMBUNG…
   tergantung status.

## 4. Daftar uji manual (HP Samsung SM-A155F, landscape)

Ukuran uji: 800×360 (CSS px) dan 2048×945 (dpr 2.56) serta 1366×768.

1. **HUD**: kartu misi ringkas, minimap, LOMPAT/INTERAKSI/MENU ≥ 44 px,
   tidak menutupi joystick.
2. **CHAT**: tombol CHAT (kiri bawah) → bilah chat HTML muncul
   **menggantikan** kotak canvas; keyboard virtual HP muncul; kolom pesan &
   tombol KIRIM/SALURAN/TUTUP tidak tertutup keyboard (bilah ikut naik via
   `visualViewport`). Frasa cepat ("Halo!" dll) 44 px. Daftar ONLINE hanya
   tampil bila muat (tinggi ≥ 480, panel ≥ 470 px); landscape pendek
   disembunyikan, jumlah online tetap di baris status.
3. **Chat tidak mengunci joystick/kamera**: dengan chat terbuka, joystick
   dan kamera drag sisi lawan masih bekerja; tap di dalam panel/tombol chat
   tidak ikut menggerakkan joystick/kamera.
4. **Menu game layar penuh**: 4 kolom pada lanskap pendek (17 tombol
   terpotong dengan benar, semua ≥ 44 px, tidak meluber), 2 kolom portrait.
5. **Kualitas grafik**: Rendah/Sedang/Tinggi — render distance, batas NPC
   (10/20/64 terdekat), bayangan 1/2/3 lapis, awan 4/9/13, burung 0/3/5,
   segmen langit 12/18/22. Mode OTOMATIS memilih dari FPS awal terukur
   setelah pemanasan 1,25 s dan sampel 2 s (buang hitch > 0,25 s).
6. **FPS di pengaturan**: Pengaturan → FPS: TAMPIL → baca
   `FPS xx • kualitas` di HUD. **Catat FPS untuk Rendah/Sedang/Tinggi di
   SM-A155F** — belum diukur (mesin penulisan tidak punya perangkat).
7. **Suara klik**: ketuk MENU/CHAT/kirim — klik pendek 660 Hz; suara bisa
   dimatikan (SUARA: MATI) dan volume diatur 0-100.
8. **Portrait**: header lebih pendek, petunjuk putar tampil, game tetap
   bisa dimainkan (mode sentuh otomatis).

## 5. Daftar uji Bizzy (panel bayangan besar)

Buka semua halaman yang memakai panel (kursus, dasbor, asisten, profil,
kelola) pada lebar HP kecil (320/360/480 px) sampai PC:

1. "Contoh Topik" (atau judul serupa) **tidak tertutup** panel
   "Tanyakan ke Bizzy" dan tidak terpotong.
2. Panel bayangan besar punya jarak aman dari judul/teks (kelas
   `.panel-aman` + `.jarak-atas` + `.teks-penjelasan`).
3. Tidak ada teks keluar dari panel/bertumpuk/terpotong di HP maupun PC.
4. Ambil screenshot **sebelum/sesudah** untuk bukti (tidak tersedia di
   mesin penulisan).

## 6. Checklist kualitas (mesin build)

- [ ] `cargo fmt --check`
- [ ] `cargo test --workspace` (termasuk uji chat `chat_tombol_sentuh_min_44px_dan_tidak_tumpang_tindih`, `chat_salu_global_distrik_bisik_berurutan`)
- [ ] `cargo clippy --workspace --all-targets`
- [ ] `./build-game.sh` sukses → `static/game/game.wasm` + `index.html` tersalin
- [ ] `app-android/build-apk.sh` → `dist-app/EntrepreneurWorld.apk`
- [ ] Setup Windows diunduh/di-ZIP; `checksum SHA-256` dicek
- [ ] Paket uji server lokal dibuat (backup `lms.db` + biner + static/)

## 7. Yang BELUM terbukti (jujur)

- Kompilasi & semua uji di atas belum dijalani di mesin penulisan
  (toolchain Rust tidak tersedia, SSL unduhan rustup gagal).
- FPS Rendah/Sedang/Tinggi di SM-A155F belum diukur.
- Chat multiplayer dua arah antar perangkat nyata belum diuji.
- Screenshot PC/HP (semua checklist visual) belum diambil.
- APK/EXE terbaru belum dibuat ulang; `static/game/index.html` sudah
  disinkron manual dari sumber, tetapi `game.wasm` belum dibangun ulang
  di mesin ini.
- Tidak ada deploy ke live (sesuai aturan).
