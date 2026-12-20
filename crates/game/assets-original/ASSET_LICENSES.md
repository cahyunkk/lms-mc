# Lisensi & Provenance Asset — Entrepreneur World

## Semua asset di folder ini orisinal buatan proyek

Seluruh berkas gambar di `crates/game/assets-original/` (tile, atlas,
ikon UI, panel/tombol, joystick, langit, karakter, preview) digambar
prosedural dari nol oleh `tools/generate_assets.py` di repositori ini,
dengan seed deterministik. Boleh menggunakan berkas, piksel, atau data yang
disalin dari game/produk lain.

Game ini dirancang agar member LMS tanpa akun Minecraft tetap bisa bermain penuh dengan asset
bawaan ini; tidak ada launcher, autentikasi, atau aset dari salinan
Minecraft pemain yang dipakai.

Font yang dipakai hanya untuk label pada gambar preview
(`preview/contact-sheet.png`, `preview/mock-plaza-iso.png`) adalah
DejaVu Sans dari sistem build; font itu tidak dibundel sebagai asset
game dan tidak menjadi bagian dari pack yang didistribusikan ke pemain.

## Lisensi pakai

Asset orisinal ini adalah karya proyek LMS Mulai Usaha Samarinda ×
Entrepreneur World dan boleh dipakai, diubah, dan didistribusikan
bersama game/LMS proyek ini (termasuk build EXE/APK/WASM untuk member),
dengan catatan provenance ini dipertahankan. Regenerasi/penyuntingan
dilakukan lewat `tools/generate_assets.py` agar asal-usulnya tetap
terlacak; daftar berkas + sha256 ada di `manifest.json`.

## Bukan bagian pack ini

- Kode engine voxel diadaptasi dari Horizon (MIT) — lihat
  `THIRD_PARTY_NOTICES.md` di root proyek; itu soal kode, bukan asset.
- Asset pihak ketiga apa pun yang kelak ditambahkan (mis. font UI,
  suara) wajib dicatat di berkas ini dengan nama, sumber, dan lisensinya
  sebelum dibundel.

## Skin bawaan orisinal (Milestone 11A)

Skin karakter di `skins/` (avatar pria/wanita dan NPC per peran: pedagang
galeri berkerudung, bankir/kios modal, panitia arena, kurir, desainer,
pengrajin tenun berpeci, barista, penjaga dermaga, guru, mentor, pedagang
amplang, teknisi, petani/logistik, juru masak) digambar prosedural dari nol
oleh `tools/generate_skins.py` di repositori ini (Python stdlib saja,
deterministik). Wajah, rambut/kerudung/peci/topi, dan pakaian per perannya
adalah desain orisinal proyek dengan palet sendiri; boleh meniru
Steve/Alex, skin Mojang/Microsoft, Marketplace, atau pihak ketiga mana pun,
dan. Format berkasnya mengikuti layout UV skin 64x64 modern (base + overlay, model classic/slim)
agar kompatibel dengan renderer voxel proyek; format/layout itu bukan aset
gambar siapa pun. Daftar berkas, peran, model, dan sha256 ada di
`skins/manifest.json`; preview tampang depan di `skins/contact-sheet.png`.
Skin orisinal ini boleh dipakai, diubah, dan didistribusikan bersama
game/LMS proyek ini (termasuk build EXE/APK/WASM untuk member), dengan
catatan provenance ini dipertahankan.

Skin custom hasil commission milik Fajar belum termasuk di pack ini dan
tidak diambil dari perangkatnya. Fajar menyatakan skin commission tersebut
mempunyai hak pakai penuh untuk proyek Entrepreneur World; bila berkasnya
dikirim oleh Fajar, skin itu dapat diintegrasikan sebagai skin bawaan
sesuai pernyataan hak pakai penuh tersebut, dengan nama pembuat/atribusi
dicatat di berkas ini dan di `skins/README.md` bila ia memberikannya.
Skin commission/Marketplace/pihak ketiga lain tidak dibundel tanpa
provenance dan izin eksplisit yang tercatat di berkas ini.

## Skin commission Fajar (Milestone 11)

Sepuluh skin di `skins-fajar/` (Red Coat White Hair, Purple Lava,
Pink Slim, Gradient Dark, Girl Emo, Girl Anime, Blindfold Dress,
Black Hair Black Hoodie, Black And White Faceless, Axolotl Pink)
disediakan Fajar pada 19 Desember 2026. Fajar menyatakan skin custom
hasil commission tersebut mempunyai hak pakai penuh untuk proyek
Entrepreneur World; atas dasar pernyataan itu skin dibundel sebagai
pilihan skin bawaan avatar/NPC. Nama pembuat/atribusi belum diberikan.
Detail file, model classic/slim terdeteksi, dan sha256:
`skins-fajar/README.md` + `skins-fajar/manifest.json`. Desain skin
tidak diubah (sha256 identik dengan unggahan Fajar).
