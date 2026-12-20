# Milestone 8 — App Mandiri EXE/APK + Fondasi Fungsi Entrepreneur World

Tanggal: 18 Desember 2026. Status: **terbuild dan teruji sejauh mesin Linux
ini mampu; belum teruji di PC/HP Fajar.** Horizon/Minecraft bukan jalur
utama lagi (member tanpa akun Minecraft Java akan terkunci); Horizon hanya
bonus opsional. Jalur utama: app mandiri EXE Windows + APK Android, tanpa
akun Minecraft, tanpa aset/kode Mojang, tanpa auth bypass/cracked.
Server/domain live tidak disentuh, tidak ada deploy.

## Deliverable

Semua di `dist-app/` (zip root langsung, tanpa folder nested):

| File | Ukuran | SHA-256 |
| --- | ---: | --- |
| `EntrepreneurWorld.exe` | 2.916.352 byte | `c57820d863e041a2d20845b3c4ca7eb2581ff0fcda1fa040139b41604891a727` |
| `EntrepreneurWorld.apk` | 225.978 byte | `eca6ad98a4d7bf9dab1b562aac042fa1ef151410019eccb504a0eec4e79b5155` |
| `EntrepreneurWorld-App-Mandiri.zip` | 1.517.648 byte | `0b2dc421bf355b41ec750706f703f19f6ee14a75a670955d7926be174905c301` |
| `BACA-DULU.txt` | 1.254 byte | instruksi install Bahasa Indonesia sederhana |

- EXE: game native macroquad yang sama, cross-build `cargo zigbuild
  --release -p entrepreneur-world --target x86_64-pc-windows-gnu`.
  `file`: PE32+ executable (GUI) x86-64. Import hanya DLL sistem Windows
  (KERNEL32/USER32/GDI32/IMM32/SHELL32/WS2_32/api-ms-win-crt-*), jadi
  double-click tanpa PowerShell/Horizon/Minecraft. Belum ditandatangani
  digital (SmartScreen mungkin muncul). Progres demo lokal di
  `entrepreneur-world-save.txt` di samping EXE.
- APK: shell LMS demo lokal + game WASM yang sama (`game.wasm` 517.098
  byte) di assets, WebView landscape fullscreen, DOM storage aktif.
  Dibangun manual tanpa Gradle/Capacitor: aapt2 -> javac -> d8 ->
  zipalign -> apksigner (`app-android/build-apk.sh`). Paket
  `id.mulaiusaha.entrepreneurworld` v0.8.0, minSdk 24, targetSdk 35,
  debug-signed, `apksigner verify` lulus v2+v3. Bukan wrapper kosong:
  ada shell LMS demo (3 misi, nama pemain lokal) dan game penuh.
  Batas jujur: LMS penuh (akun/materi/kuis server) belum di dalam APK;
  APK saat ini demo lokal + progres lokal, sinkron mengikuti server LMS
  setelah deploy. EXE juga demo lokal untuk game; sinkron misi ke LMS
  berjalan di versi web LMS (iframe) dan siap dihubungkan ke API yang
  sama.

## Audit awal (kekurangan fatal yang benar-benar ada)

Audit read-only subagent + uji kode menemukan, antara lain:

1. **Mesh tanaman silang korup**: vertex tanaman masuk bucket translusen
   tetapi indeks ke bucket opak -> segitiga liar/muka hilang.
2. Jarak render tersembunyi di mode kualitas; chunk bisa hilang utuh;
   kabut dibakar dari titik asal dunia, bukan pemain.
3. Misi bisa loncat urutan, tidak tersimpan lokal, reload memberi hadiah
   koin lokal berulang; pesan "dilaporkan ke LMS" sebelum fetch selesai
   (sukses palsu), tanpa antre/retry.
4. NPC plaza 4 biji tanpa nama/dialog; tanpa kompas/panah/jarak/minimap.
5. Multi-touch rusak (satu mouse position untuk gerak+kamera+tombol).
6. Kamera menembus dinding, pitch tidak bisa melihat ke atas, tanpa zoom.
7. Loading/error = layar kosong/hitam; tanpa petunjuk fokus keyboard.
8. Produksi hilang saat reload (bahan hangus); simpanan localStorage
   tercampur antar akun; API game tanpa rate-limit; urutan misi tidak
   ditegakkan server.
9. Native belum punya simpanan; suara native belum ada.
10. HUD tetap besar di HP, status misi menyesatkan, glyph tidak terbaca.

## Perbaikan

- **Render**: jarak render eksplisit Dekat 30 / Sedang 50 / Jauh 96 blok
  (tombol RENDER, tombol R, menu), culling chunk dengan toleransi agar
  tidak bolong/pop-in, bucket opak sebelum translusen, translusen
  jauh->dekat, kabut dikurangi, fondasi bangunan penuh + apron, 6
  bangunan distrik tambahan, pagar+lampu batas dunia ±32, tepi
  bukit/gunung diperkuat, bug mesh tanaman diperbaiki + test invariant
  semua indeks mesh valid.
- **Kontrol**: WASD/panah, Shift lari, Space lompat, drag mouse
  kiri/kanan, Q/E, roda mouse zoom, C orang pertama/ketiga, F interaksi,
  B usaha, V avatar, R render, K kualitas, M suara, Esc/P menu jeda,
  F11 layar penuh. Sentuh: joystick analog kiri + kamera geser sisi
  kanan + tombol LOMPAT/INTERAKSI/MENU/RENDER/USAHA/AVATAR/SUARA/
  KUALITAS, multi-touch dengan tracking touch id. Semua tombol tampil
  berfungsi. Kamera tidak menembus blok padat, pitch bisa ke atas, air
  memperlambat + lompat berenang, terminal velocity.
- **Menu/pengaturan**: Lanjut, Jarak Render, Kualitas, Suara, Kamera,
  Layar Penuh, Kembali ke Plaza, Bantuan Kontrol, Reset Simpanan Lokal
  (konfirmasi dua langkah). Pengaturan tersimpan otomatis.
- **NPC**: 12 NPC bernama + peran + label jarak, tersebar di plaza,
  dialog 3 tips bergiliran Bahasa Indonesia, prompt interaksi jelas.
- **Misi**: wajib urut Ide Usaha -> Modal Awal -> Tantangan di game
  **dan** server (409 bila prasyarat belum selesai), beacon hanya misi
  berikutnya, HUD tujuan + panah ASCII + jarak blok + kompas, minimap
  (tujuan kuning berdenyut, NPC biru, pemain+arah, sungai/jalan),
  status tersimpan lokal per pengguna, server meneruskan `selesai=`
  + `pengguna=` ke iframe sehingga reload tidak dobel reward.
- **Sinkron jujur**: antrean event misi persisten + retry 15 detik +
  saat online, status sinkron tampil ("Menyinkronkan...", "Misi
  tersinkron ke LMS.", sesi berakhir/offline dijelaskan), pesan game
  tidak lagi mengklaim terkirim sebelum ack server. Rate-limit API game
  60/menit/pengguna, batas angka ekonomi diperketat.
- **Ekonomi/avatar/suara**: produksi tersimpan dan lanjut setelah
  reload, transaksi juga bisa di depan Galeri plaza, reset aman,
  simpanan per pengguna (`ew-*-v2:<pengguna>`), suara native prosedural
  WAV, mute/kualitas/render/kamera tersimpan.
- **Loading/error**: overlay loading Bahasa Indonesia, cek WebGL di
  canvas sementara (probe di canvas game terbukti merusak konteks
  macroquad dan sudah diperbaiki), fetch+compile WASM diverifikasi,
  error jelas + tombol COBA LAGI, petunjuk klik fokus, panah/space
  tidak menggeser halaman.
- **Native**: simpanan file teks di samping executable
  (`EW_SAVE_PATH` bisa override), misi/ekonomi/avatar/pengaturan
  persisten, subsystem GUI Windows.

## Bukti uji nyata

- `cargo fmt --check` bersih; clippy workspace + game wasm32
  `-D warnings` bersih.
- `cargo test --workspace`: game **13/13**, server **21/21**.
- `./build-game.sh`: `game.wasm` 517.098 byte.
- Release build server + game native Linux lulus.
- Browser headless (Chromium SwiftShader) melawan LMS lokal:
  login demo siswa lulus; game render (canvas 1072x576, overlay hilang,
  bukan layar hitam); gerak W + lompat Space; R mengubah render
  Jauh/Dekat dan pengaturan tersimpan `[0,1,0,0]`; menu Esc, panel
  usaha B, panel avatar V, kamera C; tanpa login diarahkan ke halaman
  masuk yang jelas; HP 390x844 tanpa overflow horizontal.
- Misi end-to-end: jalan ke target Ide Usaha, F menyelesaikan misi,
  localStorage `[1,0,0]`, `POST /api/progres-game` HTTP 200
  `{ok:true,duplikat:false,hadiah:25}`, status "Misi tersinkron ke
  LMS.", HUD menjadi Misi 1/3 tujuan Modal Awal, dialog Bu Sari terbuka,
  reload praktik menampilkan badge SELESAI dan iframe
  `selesai=100&pengguna=u3` (tidak dobel).
- Ekonomi end-to-end: klik BELI Biji Kopi di panel usaha ->
  simpanan `[109,3,0,1,0,0,11,0,...]` (koin 120-11=109, kopi 2->3,
  total beli 11, event 1, produksi kosong -1). Angka konsisten.
- Screenshot di `uji-visual-milestone8/`: hub/misi, gerak/lompat,
  render jauh/dekat, menu, panel usaha/avatar, orang pertama,
  NPC prompt, misi selesai+dialog, reload tidak dobel, ekonomi beli,
  HP kontrol sentuh, error sesi.
- Paket: `file` EXE PE32+ GUI, import DLL sistem saja; APK
  `apksigner verify` v2+v3 lulus, `aapt dump badging` paket/versi/
  launchable activity benar, isi zip APK memuat manifest, classes.dex,
  shell, dan game WASM terbaru. Zip distribusi root berisi tepat
  BACA-DULU.txt + EXE + APK.

## Batasan jujur / belum teruji

- **EXE belum dijalankan di Windows Fajar; APK belum diinstall di HP
  Fajar.** Cross-build + struktur valid bukan bukti rasa main.
- Performa headless SwiftShader rendah (sekitar 5-21 FPS tergantung
  adegan/kualitas); GPU/HP nyata belum terukur. Kualitas otomatis
  menurunkan ke Rendah bila perlu; render Dekat membantu perangkat lemah.
- Console headless kadang menampilkan peringatan
  `glBindTexture called with an already deleted texture ID 17!`
  walau dunia/HUD tetap ter-render; perlu diamati di perangkat nyata.
- HP portrait sempit: HUD/kontrol padat; landscape disarankan (APK
  memaksa landscape). Minimap hanya tampil di layar lebar >520px.
- Misi masih interaksi titik target + dialog NPC, belum langkah
  amati/pilih/hitung/keputusan sedalam instruksi LMS.
- Ekonomi masih client-authoritative untuk peringkat praktik (bukan
  nilai resmi); server membatasi laju dan kewajaran angka.
- EXE belum code-signed; APK debug-signed (bukan Play Store).
- Preview publik web belum diperbarui ke Milestone 8 dalam pekerjaan
  ini; link lama masih Milestone 5. Preview web bukan EXE/APK.
- Deploy LMS tetap menunggu persetujuan dan akses server aman.

## Instruksi Fajar (singkat)

1. Unduh `EntrepreneurWorld-App-Mandiri.zip`, ekstrak.
2. Windows: klik dua kali `EntrepreneurWorld.exe`. Bila SmartScreen
   muncul: More info -> Run anyway (file dari tim LMS).
3. Android: salin `EntrepreneurWorld.apk` ke HP, ketuk, izinkan
   instal, buka app, main landscape.
4. Coba: jalan, lompat, kamera, MENU -> Jarak Render, bicara NPC,
   selesaikan Misi 1, buka panel USAHA, tutup-buka app (progres harus
   tetap). Kirim screenshot bila ada yang hitam/bolong/macet.
