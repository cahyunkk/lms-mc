# Milestone 5 — Engine Voxel Kelas Horizon

Fajar meminta memakai Horizon
(https://github.com/tr4m0ryp/Minecraft-rust.git) sebagai basis karena
visual game Milestone 4 (plaza kubus warna polos) terlalu jelek dan
tidak mirip Minecraft. Milestone ini merombak engine game
Entrepreneur World menjadi engine voxel sungguhan yang berjalan di
browser (WebAssembly), bukan tambal renderer kecil.

## Provenance Horizon

Horizon adalah client native wgpu yang sangat besar dan membaca
aset dari salinan Minecraft pemain, sehingga crate-nya tidak bisa
ditempel langsung ke browser. Yang diport secara substansial adalah
arsitektur dan tekniknya (lisensi MIT untuk karya asli Horizon;
detail pemetaan + teks lisensi di `THIRD_PARTY_NOTICES.md`):

- Section/chunk meshing 16x16 (`horizon-client-render/src/mesher.rs`)
  → dunia 80x30x80 blok, 36 chunk, mesh dibangun sekali per chunk.
- Neighbour face culling → hanya muka terlihat yang dikeluarkan:
  35.267 muka dari ±192.000 sel dunia.
- Bucket solid/translucent (`SectionMesh`) → bucket opak dan
  translusen (air/kaca/daun/tanaman) digambar berurutan.
- Cardinal shading `mesher/lighting.rs` (atas 1.0, bawah 0.5,
  utara/selatan 0.8, barat/timur 0.6) dibakar ke warna vertex.
- Ambient occlusion per vertex dari blok sisi+sudut, diagonal quad
  dibalik mengikuti keseimbangan AO (smooth lighting Horizon).
- Texture atlas → satu atlas 31 tile, seluruh piksel 16x16 digambar
  prosedural orisinal (rumput, tanah, batu, pasir, kayu, daun, air,
  kaca, bata, atap, jalan, papan, batu bulat, dinding, emas, lampu,
  karpet, rak buku, layar, tanaman, bunga, salju, kerikil).
- Terrain bernoise (`horizon-world` worldgen) → value-noise
  deterministik, perbukitan tepi, sungai berkelok + jembatan kayu,
  kolam, pantai pasir, salju di ketinggian.
- Collision blok (`horizon-world` collision) → AABB pemain per
  sumbu, gravitasi, lompat, step-assist satu blok.

Tidak ada aset/tekstur/data/kode Mojang, launcher, atau autentikasi
bypass yang dipakai. Dunia, tekstur, bangunan, dan gameplay orisinal
Entrepreneur World.

## Yang berubah

- Baru: `crates/game/src/voxel.rs` (±1.400 baris): grid blok,
  generasi terrain/bangunan/vegetasi, chunk meshing + face culling,
  AO + cardinal shading, atlas prosedural, collision, interior
  4 ruangan voxel.
- `crates/game/src/main.rs`: plaza kubus polos diganti mesh voxel;
  kamera drag/QE yaw+pitch, orang pertama/ketiga (C); gerakan
  relatif kamera; lompat Space/tombol LOMPAT; fisika voxel;
  langit (matahari kotak, awan voxel, kabut jarak); bayangan
  avatar/NPC; kapasitas drawcall macroquad dinaikkan
  (60.000 vertex/90.000 indeks) + submesh ≤8.000 vertex agar tidak
  ada geometri terpotong.
- Bangunan usaha dari blok: Ruang Belajar, Ruang Mentor AI, Galeri
  Bisnis, Kios Modal/Bursa, Arena Tantangan — dinding bertekstur,
  jendela kaca, pintu, tiang sudut kayu, lantai papan, atap
  bertingkat menjorok, cerobong, papan tanda, lampu, lapak dagangan.
- Dipertahankan: misi Ide Usaha/Modal Awal/Tantangan + deep-link,
  NPC/mentor, ekonomi (B), avatar (V), kualitas (K), suara (M),
  HUD Indonesia, event sync LMS, semua fitur LMS Milestone 1–4.
- `THIRD_PARTY_NOTICES.md` (provenance + lisensi MIT Horizon),
  README diperbarui, aria-label kontrol diperbarui.

## Bukti uji

- `cargo fmt --all -- --check` bersih.
- `cargo clippy --workspace --all-targets -- -D warnings` bersih;
  clippy game target `wasm32-unknown-unknown` bersih.
- `cargo test --workspace`: 21/21 server + 8/8 game (termasuk uji
  face culling 6→10 muka, terrain deterministik + sungai, collision,
  atlas, statistik dunia 36 chunk/35.267 muka).
- Release build server lulus; `game.wasm` 490.181 byte
  (Milestone 4: ±462 KB; naik ±28 KB untuk engine voxel).
- Browser headless (Chromium + SwiftShader) membuka game WASM asli:
  - `uji-visual-milestone5/desktop-plaza-voxel.png` — plaza
    bertekstur, bangunan beratap, air mancur, lampu, pohon.
  - `desktop-sungai-jembatan.png` — terrain bertingkat, sungai,
    jembatan kayu, pohon, bunga (kamera diputar via drag).
  - `desktop-jalan.png`, `desktop-lompat.png` — gerak WASD + lompat.
  - `desktop-misi-selesai.png` — misi Ide Usaha selesai, +25 koin,
    event `ide-usaha-selesai` terkirim (501 hanya karena server uji
    statis Python tidak menerima POST; di LMS asli endpoint ada).
  - `desktop-interior-galeri.png` — masuk Galeri Bisnis via pintu,
    interior voxel + prompt keluar.
  - `desktop-panel-usaha.png`, `desktop-panel-avatar.png`,
    `desktop-orang-pertama.png` — panel B/V dan kamera C jalan.
  - `hp-plaza-voxel.png` (390x844) — tanpa overflow, tombol sentuh
    termasuk LOMPAT tidak bertumpuk.
  - Console: tidak ada error aplikasi dan tidak ada lagi warning
    `geometry() exceeded max drawcall size, clamping`; tersisa log
    plugin macroquad bawaan, satu `glBindTexture deleted` per muat
    (sudah ada sebelum Milestone 5), dan 501 POST server uji statis.
- FPS headless SwiftShader (render perangkat lunak): desktop
  ±22–29 FPS kualitas Tinggi, HP ±14 FPS kualitas Rendah otomatis.
  Ini bukan ukuran GPU/HP nyata.

## Risiko tersisa

- Performa HP/GPU nyata belum terukur; kualitas Rendah membatasi
  radius chunk 34 blok sebagai pengaman.
- Kamera orang ketiga bisa masuk ke daun/dinding saat sangat dekat
  (belum ada camera collision).
- Air belum mengalir (permukaan beranimasi sederhana), belum ada
  siklus siang-malam, blok belum bisa dihancurkan/dipasang pemain.
- Deploy tetap belum dilakukan; server/domain tidak disentuh.
  Preview publik siap diperbarui parent dengan `game.wasm` baru.
