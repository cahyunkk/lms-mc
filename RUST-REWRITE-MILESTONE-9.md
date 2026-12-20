# Milestone 9 — Asset Orisinal + Importer Minecraft Lokal + Rombak Controller

Tanggal: 19 Desember 2026. Status: paket uji terbuild dan teruji di mesin
Linux/browser headless; **belum teruji di PC/HP Fajar** — testimoni Fajar
adalah gerbang berikutnya. Dashboard 70% -> 85% (bukan 90+ sebelum uji
perangkat). Tidak deploy, server/domain tidak disentuh.

## Keputusan asset dan temuan lisensi PrismarineJS

Fajar meng-ACC: importer asset Minecraft lokal dari instalasi legal
pengguna + asset orisinal berkualitas untuk bawaan EXE/APK/member tanpa
Minecraft. Ia tidak mengklaim asset Mojang sebagai milik proyek;
Entrepreneur World bukan Minecraft, asset Minecraft hanya bantuan/
referensi kualitas visual.

Repo https://github.com/PrismarineJS/minecraft-assets diperiksa
(README/root, 19 Des 2026): README menyatakan repo menyediakan asset
Minecraft banyak versi (1.8.8–1.21.8) + JSON pembantu, dihasilkan
otomatis. Root repo **tidak memuat berkas LICENSE** dan endpoint lisensi
GitHub mengembalikan 404 (tidak ada lisensi terdeteksi). Sebagian situs
pihak ketiga menyebut "MIT" untuk repo/data PrismarineJS, tetapi tekstur
di dalamnya adalah karya Mojang Studios; lisensi kode/data tidak
melisensikan ulang asset Mojang. Kesimpulan: repo hanya dipakai sebagai
checklist nama blok/material dan referensi mapping importer. **Tidak ada
asset Mojang dari repo itu (atau sumber lain) yang dibundel, disalin ke
repo ini, dimasukkan ke EXE/APK/zip, diunggah ke server, atau diunduh
app untuk member.** Nama game berbeda tidak mengubah hak cipta asset.

## Diagnosis visual M8

Detail: `crates/game/assets-original/AUDIT-VISUAL-M8.md`. Inti: tekstur
16px noise salt-and-pepper tanpa bentuk material, tiling parah tanpa
variasi/mipmap, palet neon bertabrakan (rumput hijau mentah, dinding
ungu/teal polos, emas kuning), lighting/fog/sky datar, NPC kubus polos
tanpa wajah, UI formulir datar menutupi >50% layar.

## Asset bawaan orisinal baru

`crates/game/assets-original/` + generator deterministik
`tools/generate_assets.py`: 64 tile blok 64x64 (supersample 256px,
fBm tileable, bevel, variasi hue), indeks 0–30 semantik sama atlas lama,
31–63 variasi anti-tiling/material baru (jalan tanah, bata batu, beton,
aspal, seng, kain lapak, bambu, terakota, keramik, pintu, jendela,
peti, tong, papan, spanduk, lampion, palem, batu pasir, marmer,
genteng glasir, rumbia, overlay lumut/retak), atlas terkuantisasi
~111 KiB, 18 ikon UI, panel/tombol/joystick, langit/awan/matahari,
6 karakter NPC wajah+torso. Palet muted tropis Samarinda/Mahakam.
Provenance: `ASSET_LICENSES.md` — semua orisinal prosedural proyek,
nol asset Mojang/pihak ketiga. Terintegrasi ke engine (embed atlas,
downscale runtime, remapping, lapisan prosedural -> pack orisinal ->
impor lokal pengguna).

## Engine/visual

AO diperlembut, cardinal shading asimetris, glow lampu, shader fog
mengikuti pemain + air transparan beranimasi + daun bergoyang (fallback
material bawaan), fasad berlapis (alas, trim, shutter, planter, pintu,
awning, papan, lampu, cerobong), 4 jenis pohon, lapak/gerobak/bangku/
pagar sungai/rel jembatan/lampu jalan, NPC/avatar berwajah berpakaian
beranimasi idle/jalan + bayangan blob, langit gradasi + matahari + awan
balok + burung, HUD kartu misi ringkas, panel membulat, menu berwarna,
layar muat tidak hitam.

## Importer Minecraft lokal (opsional)

`crates/game/src/asset_lokal.rs` + menu ASSET: BAWAAN / MINECRAFT LOKAL
+ PILIH ASSET LOKAL. Membaca tekstur blok dari jar/folder `.minecraft`
legal milik pengguna di perangkatnya sendiri (deteksi otomatis
%APPDATA%/.minecraft, dialog pilih berkas Windows, picker berkas
web/APK), mapping 30 tile (modern + nama lama), tint biome, frame
pertama tekstur animasi, fallback per-tile ke bawaan, cache hanya lokal
di perangkat (jangan dibagikan), tidak diunggah. Di kode hanya ada nama
berkas sebagai kunci mapping. Test hanya fixture jar buatan sendiri
berisi PNG dummy orisinal — bukan asset Mojang asli. Folder khusus
Horizon tidak diketahui pasti; jalur .minecraft standar/dialog/env/
`minecraft-lokal.txt` didukung.

## Controller (rombak)

PC: klik dunia = pointer lock mouse look (Esc lepas, fallback drag),
sensitivitas 1–10, invert Y, WASD relatif kamera dengan akselerasi/
decelerasi vektor (tanah 46, udara 16, air 14; jalan 5,2 sprint 8,4),
sprint Shift/double-tap W, lompat coyote 0,12 dtk + buffer 0,15 dtk +
potong lompat, kamera halus anti-jitter/tembus, zoom halus, F interaksi,
panel melepas pointer lock. HP: joystick mengambang, deadzone radial
0,14 + kurva pangkat 1,35, kamera drag sisi lawan, multi-touch
joystick+kamera+lompat bersamaan + antrean tap agar tap antar-frame
tidak tertelan, tombol besar. Pengaturan MENU > KONTROL & SENSITIVITAS
tersimpan: sens mouse/sentuh, invert Y, ukuran/opacity tombol, sisi
joystick, mode mouse, reset bawaan. Gamepad web (stick/A/X/Start/RT/
L3/Y) terimplementasi jalur kode, **belum teruji perangkat nyata**;
native EXE belum ada backend gamepad.

## Bukti uji

- `cargo fmt --check` bersih; `cargo test --workspace` game **20/20** +
  server **21/21** (termasuk importer fixture, kurva analog, atlas/
  dekorasi M9); clippy sisa 4 warning lama di asset_lokal.rs.
- WASM `game.wasm` 850.228 byte; browser headless desktop+HP: render
  bukan hitam, diagonal, sprint, lompat airborne, menu 12 baris, panel
  kontrol + sens tersimpan, panel usaha, HP joystick+kamera bersamaan,
  multi-touch lompat, tap menu. Screenshot:
  `uji-visual-milestone9-engine/` (hub, pasar, sungai/bukit, NPC dekat,
  menu, panel usaha, HP, 17 screenshot input).
- FPS headless SwiftShader software rendah (desktop 2,4–2,8; HP 5,3–5,6)
  — bukan GPU nyata; scene lebih kaya dari M8.
- Paket `dist-app/` zip root langsung: BACA-DULU.txt +
  EntrepreneurWorld.exe 3.209.216 byte (PE32+ GUI x86-64, belum
  code-signed) + EntrepreneurWorld.apk 438.970 byte v0.9.0 debug-signed
  (apksigner v2+v3 lulus; build-apk diperbaiki memasukkan inner class
  file chooser). Zip SHA-256
  `6d2f250845f1f3f3216a432a13ba934ba86005c806640fcc64796f5028438c70`.
  Tidak ada asset Mojang di paket.

## Batasan jujur

Belum teruji di PC/HP Fajar: rasa controller, pointer lock di iframe
LMS nyata, dialog Windows/file chooser APK, performa GPU nyata, gamepad
nyata. Font masih bawaan macroquad; papan tanda blank; tombol INTERAKSI
HP portrait sebagian tertutup status bar HTML (landscape disarankan).
LMS server penuh belum tertanam di EXE/APK (demo lokal + progres lokal;
sinkron di versi web). Visual membaik nyata dari M8 tetapi penilaian
final adalah testimoni Fajar, bukan screenshot kami.
