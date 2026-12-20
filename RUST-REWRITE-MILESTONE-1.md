# Laporan Rombak Rust — Milestone 1

Tanggal: 18 Desember 2026. Deadline proyek: 11 Januari 2027.
Basis: mulai dari nol di `rust-rewrite/`; zip handover hanya referensi
fitur/konten. Tidak deploy, server live tidak disentuh.

## Arsitektur dan alasan

- **Axum + rusqlite (SQLite bundled) + Maud**: satu binary Rust, template
  server-rendered, JavaScript nyaris nol. Paling realistis mengejar paritas
  fitur LMS sebelum deadline dibanding full-stack WASM (Leptos/Yew).
- **Argon2 + sesi cookie HttpOnly** tersimpan di tabel `sesi` (bisa dicabut).
- **macroquad → WASM** untuk game: engine Rust ringan, build release WASM
  ±596 KB dan terbukti render. Bevy dipertimbangkan tapi jauh lebih berat
  (compile time, ukuran, kurva ECS) untuk sisa waktu.
- **Blocky Voxel** diterapkan lewat `static/app.css`: obsidian `#0f0a1a`,
  pasir `#f5f0e1`, hijau rumput `#5d9b2f`, bevel inset, sudut siku, badge
  emas. Font pixel disebut di CSS dengan fallback sistem (font belum
  di-self-host di milestone ini). Prinsip baseline-ui/improve-ui/
  fixing-accessibility: satu aksen, tanpa gradien, target ≥48px, label form,
  fokus terlihat, `prefers-reduced-motion`, progresbar ber-ARIA.

## Selesai dan teruji

- Workspace Cargo rapi: `crates/lms-server`, `crates/game`, README arsitektur
  + roadmap paritas.
- Migrasi SQLite otomatis + seed demo meniru zip: 3 akun role, 1 kursus,
  2 materi, 1 kuis 3 soal pilihan ganda.
- Beranda, daftar kursus, detail kursus/materi, tandai materi selesai,
  dashboard siswa dengan progres %, kuis dinilai server (jawaban benar
  tidak dikirim ke browser), hasil + nilai terbaik tersimpan.
- Login/logout demo; `/dashboard`, `/praktik`, `/kuis/*`, dan berkas
  `/game/*` terproteksi sesi; traversal path ditolak 404.
- Halaman Praktik Simulasi Blocky Voxel + iframe game Rust WASM.
- Game Entrepreneur World: plaza voxel, air mancur, 5 bangunan, 4 NPC,
  avatar, koin EW yang bisa diambil, gerak WASD/panah + tombol sentuh,
  kamera Q/E, HUD EW Coin.

## Bukti uji

- Toolchain dipasang user-local: rustc/cargo 1.100.1, target
  `wasm32-unknown-unknown`, rustfmt, clippy.
- `cargo fmt` bersih; `cargo clippy` server dan game (wasm) lulus;
  `cargo test` 2/2 lulus (hash Argon2, seed).
- Uji HTTP nyata: beranda 200; dashboard/praktik/game tanpa login 303 ke
  `/masuk`; login siswa 303 ke dashboard; materi selesai tersimpan
  (progres 1/2 = 50%); kuis jawaban benar nilai 100 lulus; praktik 200;
  `game.wasm` 200 `application/wasm`; traversal 404.
- Screenshot desktop 1440×900 dan HP 390×844 (beranda, dashboard,
  praktik+game) di `uji-visual/`. Canvas game 1072×648 / 342×523,
  dunia 3D terlihat, nol console error, tidak ada overflow horizontal.
  Dua bug visual HP ditemukan dan diperbaiki (HUD dan tombol sentuh).

## Cara menjalankan

```bash
./build-game.sh
cargo run --release   # http://127.0.0.1:3100
```

Demo lokal: `siswa@mulaiusaha.id / siswa123`.

## Belum selesai / risiko deadline

Paritas penuh zip masih jauh: registrasi, CRUD admin/instruktur, video,
essay+timer, sertifikat PDF, chatbot, forum, notifikasi, jadwal,
leaderboard, ruangan & ekonomi game, sinkronisasi progres game, font
self-host, performa HP nyata (uji WebGL perangkat lunak), dan deploy.
Risiko terbesar adalah scope: 24 hari menuju deadline, fitur harus
diprioritaskan untuk demo (alur materi→praktik→kuis→sertifikat) dan
sisanya menyusul. Akun demo wajib diganti sebelum production; cookie sesi
belum `Secure` karena lokal HTTP (aktifkan di belakang HTTPS).

## Langkah berikutnya yang disarankan

1. Pemetaan materi→misi + deep-link ruangan game (Tahap 2 versi Rust).
2. Registrasi + CRUD kursus/materi minimal untuk instruktur/admin.
3. Ruangan game pertama (Business Gallery) + misi terstruktur.
4. Sertifikat PDF dan leaderboard sederhana untuk kelengkapan demo.
