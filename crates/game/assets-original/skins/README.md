# Skin bawaan orisinal — Entrepreneur World

Skin karakter bawaan game, digambar prosedural dari nol oleh
`tools/generate_skins.py` (Python stdlib saja, deterministik). Wajah,
rambut/kerudung/peci/topi, dan pakaian per peran adalah desain orisinal
proyek dengan palet sendiri; tidak meniru Steve/Alex, skin Mojang,
Marketplace, atau pihak ketiga mana pun, dan tidak ada piksel yang disalin
dari skin mana pun. Format berkas mengikuti layout UV skin 64x64 modern
(base + overlay) supaya kompatibel dengan renderer voxel proyek.

## Isi

`manifest.json` mendaftar tiap berkas, nama, peran, dan model
(`classic` lengan lebar 4 / `slim` lengan lebar 3). `contact-sheet.png`
adalah preview tampang depan (kepala+badan+lengan+kaki, overlay di atas
base) untuk penilaian visual.

## Layout UV (origin box)

| Bagian | Base | Overlay |
|---|---|---|
| Kepala | (0,0) 8x8x8 | hat (32,0) |
| Torso | (16,16) 8x4x12 | jacket (16,32) |
| Lengan kanan | (40,16) | sleeve (40,32) |
| Kaki kanan | (0,16) 4x4x12 | pants (0,32) |
| Kaki kiri | (16,48) | pants (0,48) |
| Lengan kiri | (32,48) | sleeve (48,48) |

Rumus muka box `(u,v,w,d,h)`: top `(u+d,v,w×d)`, bottom `(u+d+w,v,w×d)`,
west `(u,v+d,d×h)`, front `(u+d,v+d,w×h)`, east `(u+d+w,v+d,d×h)`,
back `(u+d+w+d,v+d,w×h)`. Lengan classic `w=4,d=4,h=12`; slim `w=3,d=4,h=12`.
Base layer opak penuh; overlay memakai transparansi (mis. muka tetap
terbuka, tangan/betis tidak tertutup).

## Regenerasi & validasi

```
python3 tools/generate_skins.py
```

Skrip menulis ulang semua PNG + manifest + contact sheet, lalu memvalidasi
baca-ulang tiap berkas: ukuran 64x64, base opak di semua region wajib,
overlay punya piksel transparan dan opak, overlay tidak menutup mata,
berkas tidak kosong. Kegagalan validasi membuat exit nonzero.

## Provenance & skin commission

Skin di folder ini adalah karya orisinal proyek dan boleh dipakai,
diubah, dan didistribusikan bersama game/LMS proyek ini (termasuk build
EXE/APK/WASM untuk member), dengan catatan provenance ini dipertahankan.

Skin custom hasil commission milik Fajar **belum** ada di folder ini dan
tidak diambil dari perangkatnya. Fajar menyatakan skin commission tersebut
mempunyai hak pakai penuh untuk proyek Entrepreneur World; bila berkasnya
dikirim oleh Fajar, skin itu dapat diintegrasikan sebagai skin bawaan
sesuai pernyataan hak pakai penuh tersebut, dengan nama pembuat/atribusi
dicatat di sini dan di `../ASSET_LICENSES.md` bila ia memberikannya.
Skin commission/Marketplace/pihak ketiga lain tidak dibundel tanpa
provenance dan izin eksplisit yang tercatat.
