# Milestone 7 — Rombak kota Entrepreneur World Horizon native v2

Arahan Fajar (2026-12-18) setelah uji in-game pertama kota v1 di PC-nya:
*"bangunan masihh melayang... nggak ada bukit" serta gungung gunung, nggak
ada npc, bangunan sedikit, misi masih belum jelas, dll.."* Screenshot pasar
menunjukkan tanah cokelat polos, lapak seragam warna-warni, area renggang.

## Diagnosis v1 (dari kode generator, bukan tebakan kosmetik)

1. **Melayang** — plateau kota hanya slab tipis (stone/dirt/grass y=60–64)
   tanpa skirt terrain/retaining. Di world flat, dari samping dan di tepi
   kota terlihat mengambang di atas kekosongan. Bangunan sendiri mulai di
   y=65 di atas apron y=64, jadi yang melayang adalah kotanya.
2. **Tanpa bukit/gunung** — tahap terrain meratakan seluruh 512×512 dan
   hanya menyisakan dinding kota.
3. **NPC tidak terlihat** — hanya 15 NPC tersebar di 512×512 (pemain di
   pasar tidak akan bertemu satu pun), dan semua nama NPC mengandung
   escape `\u2014` (em dash dari `json.dumps`) di dalam string SNBT
   single-quote. SNBT tidak mendukung escape `\u`, jadi summon villager
   rawan gagal parse total di Horizon.
4. **Bangunan sedikit** — 12 gedung + 20 rumah + 40 lapak untuk 512×512;
   Balai Wirausaha dan Pasar Segiri juga tumpang tindih plaza/hub.
5. **Misi belum jelas** — skor misi tidak pernah diinisialisasi, sehingga
   selector `scores={ew_ide=0}` bisa tidak match pemain baru; tidak ada
   urutan, penanda tujuan, atau panduan di dalam game selain hologram.
6. **Pasar mentah** — lapak berdiri di atas tanah/rumput tanpa paving,
   gang, atau variasi barang.

## Yang dibangun ulang (`native-horizon/`, generator ditulis ulang)

- **Fondasi/datum**: datum kota y=64; fondasi kota sedalam 14 blok;
  perimeter retaining + cincin pegunungan; setiap gedung/lapak punya
  fondasi stone-brick 6 blok di bawah datum, apron rata tanah, lantai
  y=64, dinding mulai y=65, tangga/portico masuk. 106 fill fondasi
  terverifikasi test.
- **Terrain**: 4 gunung + 4 bukit terasering deterministik (terrace
  rumput → batu → salju, pohon/batu di teras, puncak lantern + hologram
  nama), tinggi struktur maksimum y=97; cincin pegunungan perimeter
  dengan gerbang utara/selatan; Sungai Mahakam + 2 jembatan ber-rampa +
  dermaga ber-tiang + kapal tetap.
- **Kepadatan**: 12 gedung utama (fasad pilaster/cornice/jendela ber-sill,
  atap hip bertingkat; Balai & Pasar dipindah agar tidak menimpa plaza)
  + **94 bangunan kecil** 12 tipe (ruko, toko kelontong, warung kopi,
  kantor UMKM, kos siswa, bengkel, gudang, kafe, rumah warga, apotek,
  salon/laundry, studio foto) dengan variasi ukuran/tinggi/material/
  atap/awning/dekorasi, ditempatkan di grid lot yang menghormati jalan,
  sungai, pasar, lahan, gunung, dan gedung utama.
- **Pasar Segiri**: paving cobblestone, garis gang/drainase, 35 lapak
  berlantai + counter + kanopi belang 8 warna + barang/peti/lampu,
  gerbang masuk + papan nama.
- **Jalan/infrastruktur**: avenue grid + trotoar, marka tengah, zebra
  cross, 210 lampu jalan, 103 pohon, bangku plaza, halte, taman.
- **NPC**: **60 NPC** persisten (`PersistenceRequired`, invulnerable,
  NoAI, nama terlihat, tag unik `ew_npc_001..060`, profesi bervariasi),
  semua berdiri di y=65 di hub/pasar/plaza/dermaga/lahan/distrik;
  nama ASCII aman untuk SNBT.
- **Misi jelas**: spawn Hub Misi + Papan Misi besar; urutan berurutan
  Misi 1 Ide Usaha → 2 Modal Awal → 3 Tantangan (zona misi 2/3 terkunci
  sampai misi sebelumnya selesai); beacon beam berwarna (kuning/oranye/
  merah) di tiap tujuan; jalur karpet kuning → emas → merah; NPC
  pemandu; actionbar panduan tiap 5 detik; `/bantuan` menampilkan status
  dan tujuan berikutnya; skor diinisialisasi tiap tick; reward EW Coin
  dan event bridge `EW_EVENT misi=<slug>` tetap idempoten; modal awal
  sekarang sekali saja.
- **Upgrade path**: installer membackup datapack v1 (`.bak-<timestamp>`)
  lalu memasang v2; `build/start` membersihkan entitas lama dan
  membangun ulang 8 tahap menimpa area 512×512 yang sama di world lama.
  Zip baru `EntrepreneurWorld-Native-Horizon-v2.zip` (nama lama tetap
  disediakan sebagai salinan identik).
- **Preview**: denah top-down `native-horizon/preview-v2/city-map-v2.png`
  + `.svg` + `stats-v2.json`, diperiksa visual untuk kepadatan/terrain.

## Bukti uji (offline, mesin build ini)

- `python3 tools/generate_city.py` — 19 fungsi, 8.113 perintah.
- `python3 tests/test_datapack.py` — **OK v2**: 5.666 fill (semua
  ≤32.768), kota tepat 512×512, max_y=97, 60 NPC persisten di y=65
  bertag unik tanpa escape `\u`, 106 fill fondasi bawah datum, 460 fill
  teras gunung, inisialisasi skor + gating misi berurutan + actionbar
  panduan + event bridge terverifikasi, statistik kepadatan
  (94 bangunan kecil, 35 lapak, 8 bukit/gunung) lulus ambang test.
- Bridge tidak berubah: `cargo test` **11/11 lulus**.
- Zip final: `dist/EntrepreneurWorld-Native-Horizon-v2.zip`
  269.891 byte, sha256
  `86d6868b15460404550298b763768afc9957af7d9c1c27b67dc2106224854166`;
  datapack `dist/entrepreneur-world-datapack-v2.zip` 65.417 byte,
  sha256 `88808bfcf30dbeb9d3007a5ec647ab8f9c13569343fc11fca17d14ec17446711`.
  Isi zip diperiksa: datapack v2, content mod, bridge, installer,
  generator, tests, preview; tanpa aset Mojang/auth bypass.

## Belum terverifikasi (menunggu PC Fajar)

Mesin ini tidak punya Java/GPU/Minecraft, jadi v2 belum dijalankan
in-game di sini. Screenshot yang dibutuhkan dari Fajar: Hub Misi + Papan
Misi, Pasar Segiri, gunung/bukit dari dalam kota, NPC bernama terlihat,
beacon beam misi menyala, karpet misi, dan performa 8 tahap build
(8.113 perintah, lebih berat dari v1). Risiko tersisa: beacon butuh
piramida aktif (sudah disediakan 3×3 iron), villager Horizon mungkin
berperilaku beda dari vanilla, dan kepadatan distrik bisa terasa masih
kurang hidup sampai dilihat dari sudut pandang pemain.

## Instruksi upgrade untuk Fajar

1. Ekstrak zip v2, masuk folder dalamnya (yang ada `scripts\`).
2. `powershell -ExecutionPolicy Bypass -File .\scripts\install-windows.ps1 -GameFolder "$env:APPDATA\horizon" -WorldName "Entrepreneur World"`
3. Buka Horizon (mod ON), masuk world, jalankan `/reload` lalu
   `/function entrepreneur:build/start`, tunggu "Kota v2 selesai dibangun!".
4. Ikuti karpet kuning dari Hub Misi; kirim screenshot temuan in-game.
