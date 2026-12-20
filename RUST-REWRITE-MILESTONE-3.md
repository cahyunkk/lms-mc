# Laporan Rombak Rust — Milestone 3

Tanggal: 18 Desember 2026. Deadline proyek: 11 Januari 2027.
Basis: `rust-rewrite/` dari nol; zip handover hanya referensi fitur/konten.
Tidak deploy, server live tidak disentuh. Semua logika dalam Rust
(Axum + SQLite + Maud; game macroquad → WebAssembly), JavaScript hanya
glue WASM, countdown kuis, jembatan event misi/ekonomi, dan audio
prosedural. Design Blocky Voxel; kontras mode gelap/terang WCAG AA
dipertahankan (bug kontras sebelumnya tidak regresi).

## Selesai di Milestone 3

### Unggah materi PDF & video lokal
- Form materi (baru + edit) menerima unggahan PDF dan video lokal
  (MP4/WebM) via multipart; validasi ekstensi + MIME + magic bytes
  (`%PDF`, `ftyp`, EBML), batas ukuran, nama simpan acak UUID.
- File disimpan di direktori data terkonfigurasi `LMS_DATA_DIR`
  (default `data/berkas/`), metadata di DB via migrasi aman.
- Akses hanya pengguna berhak isi kursus (siswa terdaftar + materi
  terbit, instruktur pemilik, admin) lewat `/materi/{id}/berkas/{slot}`;
  tanpa login diarahkan ke `/masuk`.
- Streaming video HTTP Range: 206 + `Content-Range` + `Accept-Ranges`
  (termasuk suffix range; range invalid 416). PDF inline, `?unduh=1`
  untuk unduh. File fisik terhapus saat materi/kursus dihapus atau
  berkas diganti. CSRF + otorisasi pemilik/admin di semua POST.

### Soal, registrasi instruktur, profil
- Edit soal pilihan ganda dan essay dari halaman edit kuis (validasi
  sama seperti tambah soal); hapus soal wajib konfirmasi.
- Registrasi memilih peran siswa/instruktur; instruktur baru berstatus
  menunggu persetujuan admin di `/kelola` (setujui/tolak + notifikasi),
  belum dapat mengelola kursus sebelum disetujui. Pengguna lama tetap
  aktif (migrasi kolom status aman).
- Profil `/profil`: nama, bio, kota, dan ganti kata sandi (verifikasi
  kata sandi lama, minimum 8 karakter, sesi lain dicabut).

### Papan peringkat, jadwal, chatbot lokal
- `/peringkat`: siswa diurutkan skor transparan dari materi selesai,
  kuis lulus/nilai, dan badge misi; rumus ditampilkan di halaman.
  Hanya nama dan kota yang tampil, bukan email. Ringkasan ekonomi
  praktik tampil terpisah, bukan nilai resmi.
- `/jadwal`: CRUD jadwal belajar per siswa (judul, tanggal, jam
  mulai–selesai, catatan), tampilan minggu ini + grid bulan
  (`?bulan=YYYY-MM`), validasi tanggal/jam, hanya milik sendiri, CSRF.
- `/asisten` Asisten Usaha: chatbot Rust tanpa API eksternal. Basis
  pengetahuan lokal FAQ kewirausahaan Samarinda (seed idempoten) +
  pencarian kata kunci pada materi terbit yang boleh diakses pengguna;
  jawaban menyertakan tautan sumber materi terkait; riwayat chat per
  pengguna tersimpan; jujur bila tidak tahu dan menyarankan topik.
  Tidak mengklaim AI eksternal.

### Game: ruangan, ekonomi, mentor, audio
- Interior yang bisa dimasuki/ditinggalkan dengan F/INTERAKSI di pintu
  berpenanda: Learning Room, Business Gallery, AI Mentor Room,
  Challenge Arena — lantai/dinding/isi berbeda per ruangan, pintu
  keluar kembali ke plaza, HUD menampilkan nama lokasi. Tiga misi
  plaza (ide-usaha/modal-awal/tantangan-usaha) dan deep-link tetap
  bekerja seperti Milestone 2.
- Ekonomi nyata: EW Coin, inventaris 5 barang khas Samarinda
  (Biji Kopi, Kopi Sangrai, Kain Tenun, Kerajinan Samarinda, Amplang
  Samarinda), beli/jual di Kios Modal/Business Gallery, produksi
  berbahan berdurasi (2 biji → Kopi Sangrai; 2 kain → Kerajinan),
  bursa komoditas harga deterministik (fungsi bucket menit epoch +
  indeks barang, ±40%, sama untuk semua pemain; harga jual 85%),
  misi harian deterministik per hari berhadiah, panel laporan usaha
  (koin, nilai inventaris, nilai usaha, total beli/jual, laba).
  Panel USAHA dibuka B/Tab/tombol sentuh, responsif di HP.
- Status ekonomi tersimpan lokal (`localStorage ew-ekonomi-v1`).
  Setiap perubahan bermakna mengirim `postMessage`
  `{tipe:'ringkasan-ekonomi', event_id, koin, nilai_usaha,
  misi_harian_selesai}`; halaman praktik meneruskannya ke
  `POST /api/ringkasan-ekonomi` (login + header `X-EW-Event` + cek
  Origin, idempoten per event). Ringkasan tampil di dashboard,
  praktik, dan peringkat praktik — bukan nilai resmi/sertifikat.
- NPC mentor di AI Mentor Room memberi tips Bahasa Indonesia
  kontekstual (koin menipis, produk siap jual + harga terbaik, bahan
  cukup produksi, progres misi harian, tips umum bergilir).
- Musik/SFX prosedural WebAudio (klik/sukses/koin/gagal/pintu + musik
  latar pentatonik pelan), hanya mulai setelah interaksi pengguna,
  mute via M/tombol SUARA. Tidak ada file audio berlisensi.

### Migrasi & seed
- Migrasi DB Milestone 2 aman (kolom/tabel baru via `PRAGMA
  table_info` + `ALTER TABLE`/`CREATE TABLE IF NOT EXISTS`), seed FAQ
  chatbot idempoten.

## Bukti uji

- `cargo fmt --check` bersih; clippy server (`--all-targets`) dan game
  (target wasm32) bersih `-D warnings`; `cargo test` **11/11 lulus**
  (termasuk range parser, validasi berkas unggahan, skor peringkat,
  pencarian chatbot, validasi jadwal).
- `./build-game.sh` + `cargo build --release` lulus (binary ±6,7 MB,
  `game.wasm` ±678 KB).
- Uji browser end-to-end nyata (Chromium headless, DB sementara):
  **15/15 lulus** — instruktur unggah materi PDF + video lokal, admin
  menyetujui, halaman edit soal tampil, siswa mengubah profil, membuat
  jadwal, bertanya ke Asisten Usaha dan mendapat jawaban, papan
  peringkat tampil, materi berkas tampil ke siswa, iframe game termuat,
  HP 390×844 mode gelap tanpa overflow horizontal.
- Uji HTTP: Range video `206 Partial Content` dengan
  `Content-Range: bytes 0-99/212`; berkas tanpa login ditolak (303 ke
  `/masuk`); PDF inline `application/pdf`; API ringkasan ekonomi
  idempoten (event sama → `duplikat:true`, nilai tidak dobel).
- Screenshot di `uji-visual-milestone3/`: edit soal, profil, jadwal,
  asisten, peringkat, kursus berkas, praktik game (HUD lokasi + tombol
  USAHA/SUARA), serta HP beranda mode gelap (teks terang terbaca),
  peringkat gelap, dan praktik.

## Cara menjalankan / demo

```bash
./build-game.sh
cargo run --release   # http://127.0.0.1:3100
```

Variabel lingkungan: `PORT`, `LMS_DB`, `LMS_ROOT`, `LMS_DATA_DIR`
(default `data/` untuk unggahan). Demo lokal:
`siswa@mulaiusaha.id / siswa123`, `instruktur@mulaiusaha.id /
instruktur123`, `admin@mulaiusaha.id / admin123`.
**Ganti/hapus akun demo sebelum production.**

Kontrol game: WASD/panah/sentuh jalan · Q/E kamera · F/INTERAKSI
konteks (misi/pintu/mentor/keluar) · B panel usaha · M suara · Esc
tutup panel.

## Belum selesai / risiko deadline

- Kustomisasi avatar, lokalisasi penuh, variasi musik per ruangan.
- Transaksi/produksi game sengaja dibatasi lokasi (kios/Gallery/
  Learning Room) dengan petunjuk di panel; Tab di browser dapat
  memindah fokus canvas sehingga B adalah tombol utama panel usaha.
- Performa HP nyata belum terukur (WebGL perangkat lunak pada uji).
- Chatbot berbasis kata kunci lokal, bukan model bahasa; jawaban
  terbatas pada FAQ + materi yang ada.
- Deploy/merge ke server live belum dilakukan dan butuh verifikasi
  source live terpisah. Paritas fitur zip kini pada dasarnya lengkap;
  risiko tersisa adalah pengujian perangkat nyata dan deploy menuju
  11 Januari 2027.
