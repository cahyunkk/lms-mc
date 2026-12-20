# Milestone 6 — Entrepreneur World NATIVE di Horizon

Arahan Fajar (2026-12-18): *"pakai horizon native persis.. world di
perbesar.. nggak masalah rada besar cik filenya.. aku bukan cuman mirip tapi
sama... paham"*. Hasil utama bukan lagi voxel WASM mirip-miripan, melainkan
paket konten untuk **client Horizon native asli** (repo
`tr4m0ryp/Minecraft-rust`, commit `2381ba865fee7292e263794c827fe694d4851bdf`),
sehingga grafiknya adalah grafik Minecraft/Horizon asli dari salinan
Minecraft legal pemain.

## Yang dibangun (`native-horizon/`)

1. **Datapack kota besar** — `datapack/entrepreneur-world/`, digenerate oleh
   `tools/generate_city.py`: 16 fungsi, 3.637 perintah, 2.304 `/fill`.
   Membangun Kota Usaha Samarinda **512×512 blok** (518×518 termasuk
   dinding/atap) dalam 6 tahap terjadwal di world Horizon normal:
   perataan plateau + dinding kota/menara, grid jalan raya, plaza +
   air mancur, Sungai Mahakam + 2 jembatan + dermaga + kapal, 40 lapak
   UMKM, 20 rumah, lahan pertanian, taman/pohon/lampu, 12 gedung usaha
   berinterior (Ruang Belajar, Galeri Bisnis, Kios Modal & Bursa, Mentor
   AI Bizzy, Arena Tantangan, Pasar Segiri, Koperasi, Gudang Logistik,
   Bank Usaha, Sentra Kuliner, Studio Kreatif, Balai Wirausaha), 15 NPC
   bernama, hologram Bahasa Indonesia.
2. **Misi & ekonomi in-game** — scoreboard `ew_coin` (sidebar), zona misi
   Ide Usaha +25 / Modal Awal +30 / Tantangan +40 EW Coin (idempoten per
   pemain), item EW Coin fisik, fungsi modal awal dan tukar coin→emerald,
   panduan `/function entrepreneur:bantuan`.
3. **Content mod Horizon API 0.2** — `content-mod/`, item EW Coin, blok
   EW Coin, Papan Usaha, tekstur PNG 16×16 orisinal, resep/loot/lang.
   Dibangun dengan tool resmi Horizon menjadi
   `content-mod/dist/entrepreneur_world.hmod` (8.146 byte) dan lolos
   `cargo-horizon-mod check`.
4. **Bridge LMS** — `bridge/`: sinkronisasi event misi native ke endpoint
   LMS yang sudah ada (`POST /api/progres-game`, idempoten `event_id`)
   memakai session cookie pemain sendiri; tanpa password/token tertanam.
5. **Installer Windows** — `scripts/install-windows.ps1` menyalin `.hmod`
   ke `horizon-mods/` dan datapack zip ke `saves/<world>/datapacks/`,
   dengan validasi folder dan instruksi langkah berikutnya.
6. **Paket distribusi** — `tools/build_package.py` menghasilkan
   `dist/entrepreneur-world-datapack.zip` dan
   `dist/EntrepreneurWorld-Native-Horizon.zip`.

## Batasan yang dipatuhi

- Tidak ada aset/kode Mojang di paket; tekstur content mod orisinal.
- Auth bypass fork (`REQUIRE_OWNER=false`, "free mc") **tidak** dipakai;
  jalur resmi: launcher Horizon + akun Microsoft pemilik Minecraft Java,
  aset disiapkan Horizon dari salinan pemain.
- Tidak deploy, server/domain tidak disentuh, `.local` turunan Minecraft
  tidak dibuat/dicommit.
- Atribusi lisensi MIT Horizon dicantumkan di `native-horizon/README.md`.

## Bukti uji di mesin ini

- `python3 native-horizon/tests/test_datapack.py` → OK (16 fungsi,
  2.304 fill, kota 518×518, fill ≤ 32.768 blok, referensi fungsi valid,
  konten wajib ada).
- `cargo-horizon-mod build` + `check` pada content mod → exit 0.
- `cargo check -p horizon-mods -p cargo-horizon-mod` pada repo Horizon →
  lulus (warning `[lints]` bawaan repo saja).
- `cargo check -p horizon-client --lib` (client native Horizon) → lulus
  exit 0 di mesin ini (210 detik; warning `[lints]` bawaan repo saja).
  Ini membuktikan kode client terkompilasi, bukan bahwa game sudah
  dijalankan dengan aset legal.
- Bridge: `cargo test` → 11/11 lulus (parsing/validasi/idempotensi/event
  log; lihat `bridge/README.md`).

## Belum terverifikasi / blocker persis

Mesin build ini **tidak punya Java, GPU, dan salinan Minecraft**, sehingga
client Horizon native belum bisa dijalankan di sini. Akibatnya belum ada
screenshot grafik asli dari paket ini, dan perilaku in-game (forceload
1024 chunk + pembangunan 6 tahap, summon NPC, zona misi, load content mod
di dunia nyata, bridge end-to-end) **menunggu uji di PC Fajar** yang punya
Minecraft legal + GPU. Ukuran unduhan Horizon + aset pemain memang besar
(ratusan MB–GB); itu diterima sesuai arahan Fajar.

Langkah uji di PC Fajar: ikuti `native-horizon/README.md` bagian
"Cara jalan di Windows".
