# Panduan Deploy LMS Mulai Usaha Samarinda × Entrepreneur World

Dokumen ini adalah **paket deploy lokal** (Milestone 4). Tidak ada langkah
di sini yang sudah dijalankan ke server live; deploy sungguhan dilakukan
manual oleh pemilik server mengikuti checklist di bawah.

Target: **hanya** `lms.wangstore.my.id`. Root domain dan `www` tidak
diatur oleh berkas contoh di `deploy/` dan tidak boleh ikut diubah.

## Arsitektur produksi

```
Browser ──HTTPS──> Nginx/Caddy (lms.wangstore.my.id)
                     └──HTTP 127.0.0.1:3100──> lms-server (Rust/Axum)
                                                  ├── SQLite (LMS_DB)
                                                  ├── unggahan (LMS_DATA_DIR/berkas)
                                                  └── static/game (WASM, terproteksi login)
```

- Satu binary Rust + SQLite; tanpa server database terpisah.
- `LMS_ENV=production`: cookie sesi `Secure; HttpOnly; SameSite=Lax`,
  header HSTS + CSP + header keamanan lain, **seed demo mati**.
- Admin awal dibuat sekali dari `LMS_ADMIN_EMAIL`/`LMS_ADMIN_PASSWORD`
  (minimal 12 karakter). Tidak ada kata sandi di repo/image.
- Pembatas laju in-memory per IP/pengguna: masuk 10/5 menit per
  IP+email (60/5 menit per IP), daftar 5/jam per IP+email (20/jam per
  IP), Asisten Usaha 20/menit per pengguna, unggah materi 20/jam per
  pengguna. Satu instance saja; bila kelak multi-instance, batas ini
  perlu penyimpanan bersama atau aturan di reverse proxy.
- Sesi kedaluwarsa (bawaan 7 hari) dan maks 5 sesi aktif per pengguna.
- `/healthz` = liveness, `/readyz` = DB + berkas game siap.
- Log satu baris `key=value` per permintaan (tanpa query/cookie/rahasia)
  ke stderr: `journalctl -u lms` atau `docker logs`.

## Variabel lingkungan

Lihat `.env.example` di root proyek. Ringkasnya:

| Variabel | Bawaan | Keterangan |
| --- | --- | --- |
| `LMS_ENV` | `development` | `production` di server |
| `LMS_BIND` / `PORT` | `127.0.0.1` / `3100` | Docker: `0.0.0.0` di kontainer |
| `LMS_ROOT` | `.` | direktori berisi `static/game` |
| `LMS_DB` | `lms.db` | berkas SQLite |
| `LMS_DATA_DIR` | `data` | unggahan di `$LMS_DATA_DIR/berkas` |
| `LMS_ADMIN_NAME/EMAIL/PASSWORD` | — | admin awal, dibuat bila email belum ada |
| `LMS_TRUST_PROXY` | `0` | `1` hanya di belakang proxy lokal contoh |
| `LMS_COOKIE_SECURE` | mengikuti `LMS_ENV` | paksa `1`/`0` bila perlu |
| `LMS_SEED_DEMO` | non-produksi saja | jangan `1` di produksi |
| `LMS_SESSION_TTL_DAYS` | `7` (1–30) | umur sesi |
| `LMS_SESSION_MAX_PER_USER` | `5` (1–20) | sesi aktif per pengguna |

Berkas env berisi rahasia: `chmod 600`, pemilik root (systemd) atau
pengguna deploy (Docker), jangan commit.

## Pilihan A: Docker

Prasyarat: Docker dengan BuildKit di server/build machine.

```bash
# Dari root proyek. .dockerignore disarankan berisi:
#   target/  *.db  *.db-wal  *.db-shm  data/  uji-visual*/
docker build -t lms-entrepreneur-world:2026-12-18 .

mkdir -p /srv/lms/data
cp .env.example /srv/lms/lms.env   # isi LMS_ADMIN_*; sesuaikan path Docker:
#   LMS_BIND=0.0.0.0  LMS_ROOT=/app  LMS_DB=/data/lms.db  LMS_DATA_DIR=/data
chmod 600 /srv/lms/lms.env

docker run -d --name lms --restart unless-stopped \
  --env-file /srv/lms/lms.env \
  -p 127.0.0.1:3100:3100 \
  -v /srv/lms/data:/data \
  lms-entrepreneur-world:2026-12-18

curl -fsS http://127.0.0.1:3100/healthz
curl -fsS http://127.0.0.1:3100/readyz
docker logs -f lms
```

Image berjalan non-root (uid 10001), healthcheck bawaan, dan volume
`/data` berisi `lms.db` + `berkas/`. Port hanya diikat ke loopback;
publik masuk lewat Nginx/Caddy.

## Pilihan B: systemd (binary langsung)

```bash
# Di mesin build (butuh toolchain Rust + target wasm32):
./build-game.sh
cargo build --release -p lms-server

# Di server:
sudo useradd --system --home-dir /opt/lms --shell /usr/sbin/nologin lms
sudo mkdir -p /opt/lms/static/game /var/lib/lms/berkas /etc/lms
sudo install -m 0755 target/release/lms-server /opt/lms/lms-server
sudo cp static/game/index.html static/game/game.wasm \
        static/game/mq_js_bundle.js /opt/lms/static/game/
sudo cp .env.example /etc/lms/lms.env   # isi admin awal; LMS_TRUST_PROXY=1
sudo chmod 600 /etc/lms/lms.env
sudo chown -R lms:lms /var/lib/lms
sudo cp deploy/lms.service /etc/systemd/system/lms.service
sudo systemctl daemon-reload
sudo systemctl enable --now lms
curl -fsS http://127.0.0.1:3100/readyz
journalctl -u lms -f
```

## Reverse proxy + HTTPS (pilih satu)

Hanya subdomain `lms.wangstore.my.id`; pastikan DNS A/AAAA subdomain
itu menunjuk server sebelum meminta sertifikat.

- **Nginx**: salin `deploy/nginx-lms.conf` ke
  `/etc/nginx/sites-available/lms`, symlink ke `sites-enabled`, lalu
  `certbot --nginx -d lms.wangstore.my.id`, `nginx -t`, reload.
  Konfig contoh menimpa `X-Forwarded-For` dengan IP klien asli.
- **Caddy**: pakai `deploy/Caddyfile`; Caddy mengurus HTTPS otomatis.

Keduanya membatasi body 130 MB (video 100 MB + PDF 20 MB + overhead).
Atur `LMS_TRUST_PROXY=1` hanya dengan proxy lokal ini; **jangan**
aktifkan bila aplikasi bisa diakses langsung dari internet, karena
`X-Forwarded-For` bisa dipalsukan untuk mengakali pembatas laju.

## Masuk pertama & verifikasi

1. Buka `https://lms.wangstore.my.id/masuk`, masuk sebagai admin awal.
2. Ganti kata sandi admin di **Profil**, lalu hapus
   `LMS_ADMIN_PASSWORD` dari berkas env dan restart layanan
   (admin tidak dibuat ulang; env hanya untuk pembuatan pertama).
3. Checklist asap:
   - [ ] `/healthz` dan `/readyz` hijau lewat HTTPS.
   - [ ] Tidak ada petunjuk akun demo di halaman masuk; akun
         `*@mulaiusaha.id` demo tidak bisa masuk.
   - [ ] Cookie sesi berflag `Secure; HttpOnly; SameSite=Lax`.
   - [ ] Daftar siswa baru → daftar kursus → materi → kuis.
   - [ ] Profil → ubah avatar → Praktik: iframe game termuat
         (`?avatar=<warna>-<aksesori>-<topi>`) dan misi bisa selesai.
   - [ ] Unggah PDF/video materi sebagai instruktur/admin, putar video.
   - [ ] Video YouTube materi tampil (CSP mengizinkan youtube-nocookie).
   - [ ] Uji di HP Android/iOS sungguhan (performa WASM + sentuh).

## Backup & restore

```bash
# Backup (aman saat server jalan; snapshot SQLite konsisten):
sudo LMS_DB=/var/lib/lms/lms.db LMS_DATA_DIR=/var/lib/lms \
     LMS_BACKUP_DIR=/var/backups/lms scripts/backup.sh

# Contoh cron harian 02.30 (crontab root):
# 30 2 * * * LMS_DB=/var/lib/lms/lms.db LMS_DATA_DIR=/var/lib/lms /opt/lms/scripts/backup.sh >>/var/log/lms-backup.log 2>&1

# Restore (layanan harus berhenti; konfirmasi ketik RESTORE):
sudo systemctl stop lms
sudo LMS_DB=/var/lib/lms/lms.db LMS_DATA_DIR=/var/lib/lms \
     scripts/restore.sh /var/backups/lms/lms-backup-YYYYMMDD-HHMMSS
sudo chown -R lms:lms /var/lib/lms
sudo systemctl start lms
curl -fsS http://127.0.0.1:3100/readyz
```

Untuk Docker sesuaikan path ke volume (`/srv/lms/data/lms.db`,
`LMS_DATA_DIR=/srv/lms/data`) dan hentikan kontainer sebelum restore.
Simpan salinan backup di luar server (retensi bawaan 14 hari) dan uji
restore berkala di mesin lain. Restore membuat salinan keselamatan
`pre-restore-<stamp>/` sebelum menimpa.

## Pembaruan & rollback

1. Backup dulu (di atas), catat versi/tag yang sedang jalan.
2. Build image/binary baru dengan tag versi baru; jangan timpa tag lama.
3. Deploy, cek `/readyz`, log, dan checklist asap singkat.
4. Migrasi DB bersifat aditif/idempoten (kolom/tabel baru), jadi binary
   lama umumnya tetap bisa membaca DB baru. Rollback aplikasi:
   jalankan kembali tag/binary sebelumnya. Rollback data hanya lewat
   restore backup (kehilangan data sejak backup) — putuskan sadar.
5. Docker: `docker stop lms && docker rm lms`, lalu `docker run`
   dengan tag lama dan volume/env yang sama.
   systemd: simpan `lms-server.prev` sebelum menimpa, kembalikan lalu
   `systemctl restart lms`.

## Keamanan & operasional

- [ ] `LMS_ENV=production`, `LMS_SEED_DEMO` tidak diatur/`0`.
- [ ] Kata sandi admin awal kuat, sudah diganti, env `chmod 600`.
- [ ] Port 3100 tidak terbuka ke internet (hanya loopback + proxy).
- [ ] Firewall hanya 80/443 (+ SSH terbatas); pembaruan OS otomatis.
- [ ] Audit dependensi berkala: `cargo install cargo-audit` lalu
      `cargo audit` di root proyek (belum terpasang di mesin dev M4).
- [ ] Pin image dasar (`rust:1-bookworm`, `debian:bookworm-slim`) ke
      digest saat rilis resmi dan build ulang berkala untuk patch.
- [ ] Pantau disk: unggahan video 100 MB/berkas dan backup harian.
- [ ] Log tidak memuat rahasia; tetap batasi akses `journalctl`/log.

## Pemecahan masalah

- `/readyz` 503 `game:gagal` → `static/game/index.html`/`game.wasm`
  belum ada di `LMS_ROOT`; jalankan `./build-game.sh` / periksa volume.
- Masuk selalu gagal setelah deploy → periksa log
  `event=admin_awal_*`; admin hanya dibuat bila email belum terdaftar.
- Cookie tidak tersimpan di HTTPS → pastikan `LMS_ENV=production` dan
  proxy meneruskan HTTPS dengan benar (cookie `Secure`).
- 429 terlalu cepat di jaringan sekolah → pembatas per IP kasar;
  pastikan `LMS_TRUST_PROXY=1` + proxy menimpa `X-Forwarded-For`,
  agar IP siswa tidak semuanya terbaca `127.0.0.1`.
- Unggahan 413 → batas body proxy (130 MB contoh) atau berkas melebihi
  batas aplikasi (PDF 20 MB, video 100 MB).
