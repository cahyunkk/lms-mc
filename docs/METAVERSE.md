# Dunia Bersama Multiplayer (Metaverse) — cara uji & batas

Entrepreneur World v0.14.0+ memakai **satu server LMS** untuk website,
APK, dan EXE. Mode multiplayer "dunia bersama" memakai WebSocket di
jalur yang sama: `ws://<server>:3100/ws?tiket=…` dengan **tiket WS
sekali pakai berumur pendek** yang ditukar dari sesi login LMS
(`POST /api/ws-tiket`, header `Authorization: Bearer`) — **token LMS
tidak pernah masuk URL** (bisa tersimpan di log/proxy). Tidak ada
akun/DB terpisah.

- Kode server: `crates/lms-server/src/metaverse.rs` (hub, validasi
  gerak, chat, misi kelompok, posisi persisten `dunia_posisi`).
- Kode klien: `crates/game/src/metaverse.rs` (transport EXE RFC6455
  hand-rolled; web/APK lewat glue `io.env.ew_ws_*` di
  `crates/game/index.html`).
- Protokol teks dipisah `|` (escape `\`→`\\`, `|`→`\p`, newline→`\n`).
  Ringkasan pesan ada di komentar kedua file tersebut.

## Menjalankan server multiplayer lokal

```bash
# 1. Build server + WASM (atau ambil dari rilis paket-uji)
cargo build -p lms-server
# WASM: lihat build-game.sh / job wasm CI (hasil di static/game)

# 2. Jalankan server (default http://127.0.0.1:3100)
LMS_SEED_DEMO=1 ./target/debug/lms-server
#   PORT=3100            port HTTP + WS
#   LMS_BIND=127.0.0.1   ganti 0.0.0.0 bila diuji dari HP (LAN)
#   LMS_DB=lms.db        file database (SQLite)
#   EW_KAPASITAS_DUNIA=60  kapasitas global pemain (default 60)
```

Klien:

- **EXE/Windows**: buka `EntrepreneurWorld.exe`, login LMS (server
  default `http://127.0.0.1:3100`), MASUK DUNIA — koneksi dunia
  bersama otomatis (indikator hijau ● di tombol CHAT).
- **Website (dev)**: sajikan halaman LMS + `/game/` dari server yang
  sama (`build-game.sh` menaruh WASM di `static/game`), buka
  `http://127.0.0.1:3100/`, login, MASUK DUNIA.
- **APK**: set alamat server dulu (layar shell: `http://<IP-PC>:3100`,
  PC dan HP harus satu Wi-Fi; untuk pengembangan emulator pakai
  `http://10.0.2.2:3100`), login akun yang sama, MASUK DUNIA.

## Checklist uji DUA AKUN (manual, bukti nyata)

Siapkan dua akun berbeda (mis. `siswa@mulaiusaha.id/siswa123` dan
`instruktur@mulaiusaha.id/instruktur123` — akun demo lokal).

1. [ ] Klien 1 (website/EXE) dan klien 2 (APK atau browser kedua)
       login **bersamaan** ke server yang sama.
2. [ ] Keduanya masuk kota (Plaza Pusat) dan **terlihat sebagai avatar
       bergerak** — nama di atas avatar, gerak tersinkron ±15 Hz
       (interpolasi 150 ms), indikator "N online" bertambah.
3. [ ] Chat: buka CHAT (Enter desktop / tombol CHAT mobile), ganti
       saluran dengan Tab (global/distrik/bisik), kirim — pesan sampai
       ke klien lain; bisik: klik nama di daftar ONLINE dulu.
4. [ ] Misi kelompok: dua pemain di Plaza Pusat menekan **GABUNG**
       (atau ketik `/gabung`) → dua-duanya menerima notifikasi sukses
       dan **+25 EW Coin tercatat di akun masing-masing** (cek
       `https://<server>/` dasbor → bagian Dunia Bersama/Koin).
       Hadiah **maksimal 1× per hari per akun** (cap anti-farming):
       menekan GABUNG lagi di hari yang sama hanya memberi pesan
       cooldown yang jelas, koin tidak bertambah.
5. [ ] Logout/login ulang: posisi terakhir dipulih dari server
       (indikator sapaan `ada posisi`), koin/inventaris/progres/badge
       tetap (satu DB).
6. [ ] Uji reconnect: matikan server beberapa detik → indikator chat
       jadi ○ putus → nyalakan lagi → otomatis tersambung ulang (±5 dtk)
       dan posisi terakhir tetap.
7. [ ] Moderasi (akun admin): `/kick NAMA`, `/mute NAMA 5`, laporan
       `/lapor NAMA alasan` → notifikasi masuk dasbor admin.

Opsi tampilan: tombol/chat panel tersedia; nama pemain bisa
disembunyikan dan jarak render pemain diatur lewat state
`mv0/mv1/mv2` di simpanan (glue `ew_muat_mv`/`ew_simpan_mv`).

## Batas & performa (jujur)

- **20 pemain per ruang/instance** distrik (target tanpa lag berat);
  pemain ke-21 masuk ruang/instance berikutnya secara otomatis.
- **60 pemain global per server** (env `EW_KAPASITAS_DUNIA`); di atas
  itu server menolak dengan "dunia penuh".
- Rate limit chat 6 pesan/10 detik, filter kasar, mute/kick admin.
- Validasi gerak: kecepatan ≤16 sat/dtk, lompatan ≤2 per pesan, batas
  dunia ±256 — pelanggaran dikoreksi `W|` (anti teleport/speed hack).
- Angka latensi/bandwidth aktual tercatat di log uji beban
  (`cargo test -p lms-server --test beban_metaverse` →21 klien nyata)
  dan e2e CI job `uji metaverse` (dua Chrome, screenshot bukti).

## Batas bukti (jujur) — apa yang TIDAK dibuktikan CI

- **e2e dua Chrome (job `uji metaverse`) dan uji beban 21 klien WS
  (`beban_metaverse`) = bukti server/website.** Keduanya membuktikan
  protokol, hub, chat, gerak tersinkron, reconnect, dan cap koin
  berjalan benar di lingkungan server — **bukan** bukti APK Samsung
  asli, EXE di Windows, maupun FPS/kinerja 20 avatar di perangkat
  nyata. Log `t_ms`/latensi = catatan server, bukan angka perangkat.
- **Metaverse "terbukti" penuh HANYA dari bukti perangkat nyata**:
  **dua akun LMS asli saling melihat avatar bergerak dan chat dua arah
  di dua perangkat nyata** (checklist manual di atas). Sisanya
  (uji otomatis CI) hanya prasyarat teknis agar bukti itu mungkin.
- **Satu sistem**: satu repo, satu akun LMS, satu database, progres
  per akun tidak tercampur, dan offline hanya cache sementara.
  **Gamifikasi ≠ metaverse** — bukti koin/misi/badge tidak otomatis
  membuktikan dunia 3D, dan sebaliknya.

## Yang belum ada (batas jujur v1)

- Indoor (LearningRoom/Gallery/AI Mentor) belum menampilkan avatar
  pemain lain (chat tetap jalan); fokus v1 = kota terbuka (Plaza).
- Toko/lapak pemain, papan pengumuman/event, dan kuis+sertifikat
  tetap sepenuhnya di LMS (bukan di dunia 3D).
- Emote: keyboard `G` (desktop) — tombol emote mobile menyusul.
- Tanpa voice chat; tanpa asset Minecraft bundelan (tetap lokal).
