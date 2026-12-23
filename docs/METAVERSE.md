# Dunia Bersama Multiplayer (Metaverse) — cara uji & batas

Entrepreneur World v0.14.0+ memakai **satu repo, satu server LMS, satu
akun LMS, dan satu database SQLite** untuk website, APK, dan EXE. Mode
multiplayer “dunia bersama” memakai WebSocket di jalur yang sama:
`ws://<server>:3100/ws` (lokal) atau `wss://<server>/ws` (HTTPS).
Klien tidak boleh menaruh token sesi LMS di URL WebSocket. Gunakan tiket
sekali pakai berumur 60 detik yang ditukar dari sesi LMS yang sudah login.
Tidak ada akun/DB terpisah; progres dan hadiah terikat ke akun masing-masing.
Offline hanya cache sementara di perangkat (bukan server atau akun baru).

- Kode server: `crates/lms-server/src/metaverse.rs` (hub, validasi
  gerak, chat, misi kelompok, posisi persisten `dunia_posisi`).
- Kode klien: `crates/game/src/metaverse.rs` (transport EXE RFC6455
  hand-rolled; web/APK lewat glue `io.env.ew_ws_*` di
  `crates/game/index.html`).
- Protokol teks dipisah `|` (escape `\`→`\\`, `|`→`\p`, newline→`\n`).
  Ringkasan pesan ada di komentar kedua file tersebut.

## Tiket WebSocket

1. `POST /api/ws-tiket` dari sesi LMS: cookie HttpOnly (website) atau
   `Authorization: Bearer <token LMS>` (shell/APK/EXE). Body `{}`;
   cookie wajib berasal dari Origin yang sama. Token utama hanya di
   header/cookie, bukan di URL/log WebSocket.
2. Respons `200`: `{"ok":true,"tiket":"<UUID v4>","kedaluwarsa_dalam":60}`,
   `Cache-Control: no-store`. Tiket acak terikat pada akun dan sesi LMS;
   bila sesi dicabut, tiket tidak lagi dapat dipakai. Jangan menyimpan tiket
   di cache/progres/URL permanen.
3. `GET /ws?tiket=<tiket>` dengan header upgrade WebSocket. Tiket bekas,
   kedaluwarsa (termasuk tepat 60 detik), tidak valid, atau sesi yang
   berakhir ditolak `401`. `GET /ws?token=...` juga ditolak `401`.
4. Tiket dikonsumsi atomik pada handshake yang valid; dua pemakaian
   bersamaan hanya boleh berhasil satu. Setiap koneksi/reconnect minta
   tiket baru; `429` bila batas penerbitan tercapai (120/IP/menit,
   20/akun/menit). Hanya server yang memberi identitas/kredit.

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
  `http://10.0.2.2:3100`), login akun yang sama, MASUK DUNIA. Ini petunjuk
  konfigurasi, bukan bukti APK/perangkat. WebView HTTPS virtual saat ini
  memblokir konten campuran `ws://`; koneksi perangkat perlu endpoint
  `wss://` (atau perubahan proxy transport yang diuji terpisah).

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
4. [ ] Misi kelompok: dua akun berbeda di Plaza Pusat menekan **GABUNG**
       (atau ketik `/gabung`) dalam 20 detik → hanya akun yang benar-benar
       dikredit mendapat sukses dan **+25 EW Coin di akun masing-masing**.
       Hadiah maksimal sekali per akun per hari WITA (reset 00:00 Samarinda,
       UTC+8). Tekan berulang pada hari yang sama → pesan cooldown, saldo
       dan jumlah event tidak bertambah. Akun cooldown tetap bisa membantu
       teman yang belum klaim; akun yang hanya diam tidak dihitung. Event
       lama per menit pada hari yang sama tetap dihormati. Protokol sukses:
       `N|sukses|<pesan>|25`; cooldown: `N|cooldown|<pesan>`. Cek dasbor
       `https://<server>/` → bagian Dunia Bersama/Koin.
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

## Batas bukti & performa (jujur)

- **20 pemain per ruang/instance** distrik adalah kapasitas/target server;
  pemain ke-21 masuk ruang/instance berikutnya secara otomatis.
- **60 pemain global per server** (env `EW_KAPASITAS_DUNIA`); di atas
  itu server menolak dengan "dunia penuh".
- Rate limit chat 6 pesan/10 detik, filter kasar, mute/kick admin.
- Validasi gerak: kecepatan ≤16 sat/dtk, lompatan ≤2 per pesan, batas
  dunia ±256 — pelanggaran dikoreksi `W|` (anti teleport/speed hack).
- E2E dua Chrome dan uji beban 21 klien WebSocket membuktikan **server dan
  website**, bukan APK Samsung/EXE, bukan FPS/kelancaran 20 avatar di
  perangkat nyata. Uji beban menggunakan klien protokol headless; latensi
  server bukan metrik FPS dan screenshot Chrome bukan bukti perangkat.
- **Metaverse hanya terbukti penuh jika dua akun LMS asli pada perangkat
  nyata saling melihat avatar bergerak dan bertukar chat dua arah**. Untuk
  klaim perangkat tersebut, catat model perangkat, OS, versi APK/EXE,
  server dan dua akun LMS terpisah serta bukti rekaman; bila belum ada,
  statusnya **belum terbukti**. Jangan mengekstrapolasi hasil Chrome atau
  uji beban menjadi bukti Samsung/EXE/FPS 20 avatar.
- **Gamifikasi ≠ metaverse.** Misi, badge, koin, peringkat, kuis dan
  sertifikat LMS adalah gamifikasi; keberadaan fitur itu tidak membuktikan
  avatar bersama, chat dua arah, atau performa perangkat.
- Log uji beban: `cargo test -p lms-server --test beban_metaverse`
  (21 klien WebSocket); e2e dua Chrome dan screenshot ada di CI job
  `uji metaverse`/artefak `uji-metaverse` bila job tersebut berhasil.

## Yang belum ada (batas jujur v1)

- Indoor (LearningRoom/Gallery/AI Mentor) belum menampilkan avatar
  pemain lain (chat tetap jalan); fokus v1 = kota terbuka (Plaza).
- Toko/lapak pemain, papan pengumuman/event, dan kuis+sertifikat
  tetap sepenuhnya di LMS (bukan di dunia 3D).
- Emote: keyboard `G` (desktop) — tombol emote mobile menyusul.
- Tanpa voice chat; tanpa asset Minecraft bundelan (tetap lokal).
