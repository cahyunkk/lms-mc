# Laporan Rombak Rust — Milestone 2

Tanggal: 18 Desember 2026. Deadline proyek: 11 Januari 2027.
Basis: `rust-rewrite/` dari nol; zip handover hanya referensi fitur/konten.
Tidak deploy, server live tidak disentuh. Semua logika dalam Rust
(Axum + SQLite + Maud; game macroquad → WebAssembly), JavaScript hanya
glue WASM, countdown kuis, dan jembatan event misi. Design Blocky Voxel.

## Selesai di Milestone 2

### Akun, enrollment, otorisasi
- Registrasi siswa `/daftar` (validasi nama/email/kata sandi ≥8, email unik,
  langsung login) dan enrollment kursus.
- Publik hanya melihat kursus terbit + ringkasan; isi materi/video/kuis/forum
  hanya untuk siswa terdaftar pada kursus+materi terbit, instruktur pemilik,
  atau admin.
- CSRF token per sesi pada semua form POST terautentikasi (termasuk keluar);
  POST publik dan API memeriksa Origin/Referer terhadap Host bila ada.
- Migrasi database Milestone 1 aman: kolom/tabel baru ditambah via
  `PRAGMA table_info` + `ALTER TABLE`, sesi lama dibuatkan token CSRF,
  seed Milestone 2 idempoten (essay, 3 misi, notifikasi sambutan).

### Dashboard admin & instruktur (CRUD + persetujuan)
- `/kelola`: instruktur mengelola kursus miliknya; admin semua kursus +
  antrean persetujuan kursus/materi + essay menunggu.
- CRUD kursus (slug otomatis unik; buatan instruktur berstatus menunggu,
  admin langsung terbit; hapus wajib konfirmasi), materi, kuis, serta
  tambah/hapus soal pilihan ganda dan essay berpoin.
- Admin menyetujui/menolak kursus dan materi; instruktur menerima notifikasi.
- Otorisasi pemilik/admin diperiksa di setiap handler kelola.

### Materi, video, kuis, essay, sertifikat
- Materi teks + video: hanya URL YouTube watch/youtu.be/embed yang diterima,
  disimpan sebagai embed `youtube-nocookie`, iframe lazy ber-`title`.
- Kuis pilihan ganda + essay satu form, timer `durasi_menit` dicatat di
  database saat halaman dibuka (refresh tidak mereset), countdown kecil
  auto-submit, submit lewat durasi + 60 detik bernilai 0. Nilai =
  poin diperoleh / total poin × 100; kunci PG tidak dikirim ke browser.
- Essay: siswa submit, status menunggu; instruktur/admin menilai 0–100 +
  umpan balik, percobaan dihitung ulang, siswa melihat hasil + umpan balik
  dan menerima notifikasi.
- Sertifikat terbit bila terdaftar + semua materi terbit selesai + semua
  kuis kursus lulus. Kode unik `EW-XXXXXXXX`, PDF A4 landscape digenerate
  manual oleh Rust, unduh untuk pemilik/admin, verifikasi publik
  `/verifikasi/{kode}`.

### Pemetaan materi → misi dan sinkronisasi progres game
- Konfigurasi misi di tabel `misi`: `ide-usaha` (materi 1 → Business
  Gallery, +25), `modal-awal` (materi 2 → Kios Modal/Bursa, +30),
  `tantangan-usaha` (Challenge Arena, +40), instruksi Bahasa Indonesia
  konteks Samarinda. Tombol praktik di materi menuju
  `/praktik?misi=<slug>` (slug divalidasi dari DB) lalu iframe
  `/game/index.html?misi=<slug>`.
- Game Rust WASM: tiga area misi dengan target visual berbeda dan beacon
  bercahaya; deep-link membuat pemain mulai dekat area terkait; interaksi
  F/tombol INTERAKSI menyelesaikan misi sekali, EW Coin bertambah, HUD
  menampilkan status misi.
- `POST /api/progres-game` JSON `{misi, event_id}`: wajib login, header
  `X-EW-Event: 1`, cek Origin, validasi pola slug/event, idempoten dua
  lapis (UNIQUE pengguna+event dan pengguna+misi) sehingga hadiah tidak
  dobel. Badge misi + total hadiah tampil di dashboard siswa dan tidak
  memengaruhi nilai resmi/sertifikat.

### Forum & notifikasi
- Forum per kursus untuk siswa terdaftar/pemilik/admin (baca + tulis,
  validasi 2–2000 karakter).
- Notifikasi in-app di dashboard + tandai dibaca: sambutan, enrollment,
  persetujuan, essay dinilai, badge misi, sertifikat.

## Bukti uji

- `cargo fmt --check` bersih; clippy server (`--all-targets`) dan game
  (target wasm32) bersih tanpa warning; `cargo test` 6/6 lulus
  (hash, seed Milestone 2 idempoten, slugify/pola, validasi video,
  PDF sertifikat, hitung nilai essay).
- `./build-game.sh` dan `cargo build --release` lulus
  (binary ±5,9 MB, `game.wasm` ±614 KB).
- Uji HTTP server: 49/49 cek lulus, termasuk migrasi skema Milestone 1,
  CSRF/Origin ditolak, otorisasi antar-instruktur, timer kedaluwarsa,
  idempotensi API misi 4 skenario duplikat, hapus tanpa konfirmasi ditolak.
- Uji browser end-to-end nyata (Chromium headless, DB sementara):
  **20/20 lulus** — registrasi siswa baru → enroll → materi selesai →
  kuis PG+essay menunggu → instruktur menilai essay 100 → lulus →
  sertifikat berkode terbit → PDF valid (`%PDF-1.4`, 1310 byte) →
  verifikasi publik → instruktur membuat kursus (menunggu) → admin
  menyetujui → kursus terbit → deep-link misi `ide-usaha` di game,
  jalan + F menyelesaikan misi, event terkirim
  (`{ok:true, duplikat:false, hadiah:25}`), badge tampil di dashboard.
  HP 390×844: dashboard/praktik/kursus tanpa overflow horizontal.
- Screenshot di `uji-visual-milestone2/`: kursus+materi, kuis essay,
  kelola instruktur, sertifikat, praktik misi, game misi selesai
  (HUD "MISI SELESAI", EW Coin 145), dashboard badge, dan versi HP.

## Cara menjalankan / demo

```bash
./build-game.sh
cargo run --release   # http://127.0.0.1:3100
```

Demo lokal: `siswa@mulaiusaha.id / siswa123`,
`instruktur@mulaiusaha.id / instruktur123`, `admin@mulaiusaha.id / admin123`.
Alur demo: masuk siswa → kursus → materi → tombol praktik misi →
selesaikan di game → dashboard (badge) → kuis → instruktur menilai essay →
sertifikat + verifikasi. **Ganti/hapus akun demo sebelum production.**

## Belum selesai / risiko deadline

- Paritas zip yang ditunda: unggah PDF/video + streaming Range (baru embed
  YouTube), chatbot Asisten Usaha, papan peringkat, kalender jadwal,
  profil lengkap, edit soal (baru tambah/hapus), registrasi instruktur.
- Game: ekonomi penuh (bursa, toko, produksi, misi harian), ruangan
  interior, AI Mentor, musik/SFX, kustomisasi avatar belum; baru tiga
  area misi di plaza. Performa HP nyata belum terukur (WebGL perangkat
  lunak pada uji).
- PDF sertifikat memakai Helvetica bawaan; karakter non-ASCII diganti `?`.
- Edit kursus/materi oleh instruktur tidak mengembalikan status menunggu.
- Submit kuis tanpa membuka halaman kuis dulu tidak dianggap terlambat.
- Deploy/merge ke server live belum dilakukan dan butuh verifikasi source
  live terpisah. Risiko terbesar tetap scope menuju 11 Januari 2027:
  prioritaskan alur demo materi→praktik→kuis→sertifikat dan poles,
  fitur paritas sisanya menyusul sesuai sisa waktu.
