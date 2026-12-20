//! Importer asset Minecraft **lokal milik pengguna** (Milestone 9).
//!
//! Batasan keras yang dijaga modul ini:
//! - Tidak ada tekstur/model/suara/font/logo Mojang yang dibundel,
//!   disalin ke repo, server, APK, EXE, zip distribusi, atau screenshot
//!   publik. Yang ada di kode ini hanya *nama berkas* tekstur blok
//!   (mis. `grass_block_top.png`) sebagai kunci pemetaan.
//! - Saat runtime, atas pilihan pengguna sendiri, modul membaca tekstur
//!   blok dari instalasi Minecraft Java/Horizon **legal milik pengguna**
//!   di perangkatnya sendiri: berkas versi `.jar`, folder instalasi
//!   (`.minecraft`), folder `assets`, atau asset/resource pack `.zip`
//!   yang dipilih pengguna. Berkas tidak diunggah dan tidak dibagikan.
//! - Hasil ekstraksi hanya disimpan sebagai cache lokal di perangkat
//!   pengguna (di samping berkas simpanan game / IndexedDB browser),
//!   supaya tidak perlu memilih ulang tiap main. Cache itu milik
//!   pengguna dan tidak boleh ikut dibagikan bersama paket game.
//! - Member tanpa Minecraft tetap memakai asset bawaan orisinal
//!   Entrepreneur World; kegagalan impor selalu jatuh kembali ke
//!   asset bawaan (per tile bila hanya sebagian tekstur ditemukan).

use std::collections::HashMap;
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

/// Ukuran tile atlas hasil impor (sama dengan `TILE_PX` di voxel.rs).
pub const TILE_PX: usize = 32;
/// Jumlah tile atlas Entrepreneur World.
pub const JUMLAH_TILE: usize = 72;

// Paket asset lokal boleh sampai 1 GB (mis. resource pack HD penuh).
const MAKS_UKURAN_PAKET: usize = 1024 * 1024 * 1024;
const MAKS_UKURAN_ENTRI: u32 = 8 * 1024 * 1024;

/// Hasil impor: tile atlas RGBA 32x32 per indeks tile Entrepreneur World.
#[derive(Clone, Debug, Default)]
pub struct HasilImpor {
    pub tiles: Vec<(usize, Vec<u8>)>,
    /// Nama sumber yang aman ditampilkan (nama berkas/folder saja,
    /// bukan jalur lengkap perangkat pengguna).
    pub sumber: String,
    /// Nama tekstur yang benar-benar ditemukan (untuk status/diagnosis/test).
    #[allow(dead_code)]
    pub nama_tekstur: Vec<String>,
    /// Indeks tile yang tidak ditemukan di sumber (tetap bawaan).
    pub tile_gagal: Vec<usize>,
    /// Total tile yang dipetakan (penyebut status "x dari y tile").
    pub total_dicari: usize,
    /// Berkas yang ditemukan tetapi rusak/ukuran salah (tile terkait
    /// jatuh kembali ke lapisan di bawahnya, game tidak crash).
    pub galat: Vec<String>,
    /// Frame animasi air diam (`water_still`) sebagai tile RGBA 32x32
    /// per frame, maks 32 frame dari strip vertikal sumber. Tile 13
    /// selalu sama dengan frame pertama bila vec ini tidak kosong.
    /// Kosong bila sumber tidak punya `water_still`/`water_flow`
    /// (mis. cache format lama). Main/voxel tinggal memutar frame ini
    /// (saran: ganti frame tiap ~0,1-0,2 detik) ke slot tile 13.
    pub animasi_air: Vec<Vec<u8>>,
    /// Frame animasi air mengalir (`water_flow`), format sama dengan
    /// `animasi_air`. Atlas tidak punya slot tile bebas untuk air
    /// mengalir terpisah (semua tile 0-63 terpakai kecuali 24 layar
    /// orisinal), jadi frame ini disediakan sebagai data tambahan;
    /// bila `water_still` tidak ada, tile 13 + `animasi_air` jatuh
    /// kembali ke frame `water_flow` ini.
    pub animasi_air_flow: Vec<Vec<u8>>,
    /// UI override dari sumber yang sama (jar/zip/folder):
    /// textures/gui + ui/ slot. Kosong = UI bawaan.
    pub ui: UiLokal,
}

impl HasilImpor {
    pub fn jumlah(&self) -> usize {
        self.tiles.len()
    }
}

/// Pemetaan tile Entrepreneur World -> kandidat nama tekstur blok
/// Minecraft (nama modern dulu, lalu nama lama pra-1.13), plus tint
/// opsional untuk tekstur yang di Minecraft diwarnai biome
/// (rumput/daun/tanaman aslinya abu-abu dan ditint saat render).
/// Tile 24 (layar grafik usaha) sengaja tidak dipetakan: tidak ada
/// padanannya, jadi selalu memakai asset bawaan orisinal.
///
/// Tint mengikuti warna biome plains Minecraft: rumput `#91BD59`
/// (0.57, 0.74, 0.35), daun oak `#59AE30` (0.35, 0.68, 0.19),
/// daun spruce `#619961` (0.38, 0.60, 0.38), air `#3F76E4`
/// (0.25, 0.46, 0.89). Varian tile 32/33/34/49 digeser sedikit dari
/// warna dasarnya agar kota tidak monoton. Tekstur sumber vanilla
/// untuk tile bertint ini memang abu-abu; resource pack yang sudah
/// berwarna akan ikut tergelapkan oleh tint, sama seperti di
/// Minecraft sendiri.
type EntriPetaTile = (usize, &'static [&'static str], Option<[f32; 3]>);
const PETA_TILE: &[EntriPetaTile] = &[
    (
        0,
        &["grass_block_top", "grass_top"],
        Some([0.57, 0.74, 0.35]),
    ),
    (1, &["grass_block_side", "grass_side"], None),
    (2, &["dirt"], None),
    (3, &["stone"], None),
    (4, &["sand"], None),
    (5, &["oak_log", "log_oak"], None),
    (6, &["oak_log_top", "log_oak_top"], None),
    (7, &["oak_leaves", "leaves_oak"], Some([0.35, 0.68, 0.19])),
    (8, &["oak_planks", "planks_oak"], None),
    (9, &["glass"], None),
    (10, &["bricks", "brick"], None),
    (
        11,
        &[
            "red_terracotta",
            "hardened_clay_stained_red",
            "spruce_planks",
        ],
        None,
    ),
    (12, &["dirt_path_top", "grass_path_top"], None),
    (13, &["water_still", "water_flow"], Some([0.25, 0.46, 0.89])),
    (14, &["cobblestone"], None),
    (15, &["white_concrete", "quartz_block_side"], None),
    (16, &["purple_concrete"], None),
    (17, &["cyan_concrete"], None),
    (18, &["gold_block"], None),
    (19, &["glowstone", "sea_lantern"], None),
    (20, &["red_wool", "wool_colored_red"], None),
    (21, &["purple_wool", "wool_colored_purple"], None),
    (22, &["cyan_wool", "wool_colored_cyan"], None),
    (23, &["bookshelf"], None),
    (
        25,
        &["short_grass", "grass", "tallgrass"],
        Some([0.57, 0.74, 0.35]),
    ),
    (26, &["poppy", "flower_rose"], None),
    (27, &["dandelion", "flower_dandelion"], None),
    (28, &["snow"], None),
    (29, &["grass_block_snow", "grass_side_snowed"], None),
    (30, &["gravel"], None),
    // Milestone 10: tile dekorasi/fasad/varian 31-63 yang benar-benar
    // terlihat di dunia ikut dipetakan, supaya mode Minecraft lokal
    // tidak campur aduk dengan asset bawaan di separuh kota.
    (
        31,
        &["dark_oak_planks", "spruce_planks", "planks_big_oak"],
        None,
    ),
    (
        32,
        &["grass_block_top", "grass_top"],
        Some([0.62, 0.78, 0.38]),
    ),
    (
        33,
        &["grass_block_top", "grass_top"],
        Some([0.50, 0.68, 0.32]),
    ),
    (34, &["oak_leaves", "leaves_oak"], Some([0.39, 0.72, 0.22])),
    (
        35,
        &["spruce_leaves", "leaves_spruce"],
        Some([0.38, 0.60, 0.38]),
    ),
    (36, &["terracotta", "hardened_clay"], None),
    (
        37,
        &["dirt_path_top", "grass_path_top", "coarse_dirt"],
        None,
    ),
    (
        38,
        &["spruce_planks", "birch_planks", "planks_spruce"],
        None,
    ),
    (39, &["stone_bricks", "stonebrick"], None),
    (40, &["barrel_side", "oak_log", "log_oak"], None),
    (41, &["barrel_side", "oak_log", "log_oak"], None),
    (42, &["barrel_top", "oak_log_top", "log_oak_top"], None),
    (43, &["oak_trapdoor", "oak_planks", "planks_oak"], None),
    (44, &["oak_door_bottom", "door_wood_lower"], None),
    (64, &["oak_door_top", "door_wood_upper"], None),
    (45, &["red_wool", "wool_colored_red"], None),
    (46, &["cyan_wool", "wool_colored_cyan"], None),
    (47, &["purple_wool", "wool_colored_purple"], None),
    (48, &["oak_log", "log_oak", "oak_planks"], None),
    (
        49,
        &["fern", "short_grass", "grass"],
        Some([0.50, 0.70, 0.32]),
    ),
    (50, &["allium", "lilac_top", "flower_allium"], None),
    (51, &["andesite", "cobblestone"], None),
    (
        52,
        &["flowering_azalea_leaves", "azalea_leaves", "oak_leaves"],
        None,
    ),
    (53, &["cyan_terracotta", "hardened_clay_stained_cyan"], None),
    (54, &["deepslate_tiles", "stone_bricks"], None),
    (55, &["terracotta", "hardened_clay"], None),
    (
        56,
        &["white_terracotta", "smooth_quartz", "quartz_block_side"],
        None,
    ),
    (57, &["hay_block_side"], None),
    (58, &["hay_block_top"], None),
    (59, &["white_concrete", "quartz_block_side"], None),
    (60, &["purple_concrete"], None),
    (61, &["cyan_concrete"], None),
    (62, &["sandstone", "sandstone_normal"], None),
    (63, &["coarse_dirt", "rooted_dirt", "dirt"], None),
];

/// Tile daun: alpha dijadikan cutout tegas (<128 -> 0, >=128 -> 255)
/// agar tidak pucat/berbintik setengah transparan seperti daun
/// "fast graphics" Minecraft. Tile kaca (9) TIDAK termasuk: alpha
/// kaca dipertahankan apa adanya.
const TILE_DAUN: &[usize] = &[7, 34, 35, 49, 52];

/// Tile yang memang boleh membawa alpha (daun, kaca, air, tanaman,
/// bunga, lubang jendela pintu). Selain tile di sini, blok padat
/// dipaksa opaque penuh
/// seperti Minecraft.
///
/// Keluhan pengguna: "rumputnya itu seperti tembus pandang". Blok
/// padat yang satu-dua pikselnya setengah transparan (sisa anti-alias
/// resource pack, atau tekstur HD hasil skala) membuat seluruh muka
/// diblend: warna di belakangnya ikut tembus dan blok terlihat
/// berlubang. Minecraft tidak pernah membiarkan itu karena blok padat
/// ditulis ke depth buffer sebagai opaque. Aturan ini yang ditiru di
/// sini, bukan pekerjaan tambal per tekstur.
const TILE_BERALFA: &[usize] = &[7, 9, 13, 25, 26, 27, 34, 35, 44, 49, 50, 52, 64];

/// Overlay sisi rumput (ditint, ditempel di atas tile 1 bila ada).
const OVERLAY_SISI_RUMPUT: &[&str] = &["grass_block_side_overlay", "grass_side_overlay"];

/// Semua nama berkas tekstur yang dicari, tanpa ekstensi.
fn nama_dicari() -> Vec<&'static str> {
    let mut hasil = Vec::new();
    for (_, kandidat, _) in PETA_TILE {
        hasil.extend(kandidat.iter().copied());
    }
    hasil.extend(OVERLAY_SISI_RUMPUT.iter().copied());
    hasil
}

/// Apakah jalur entri di dalam jar/zip adalah tekstur blok yang dicari?
/// Menerima tata letak jar/resource-pack
/// (`assets/minecraft/textures/block/x.png`), folder asset pack
/// (`textures/block/x.png`), dan berkas lepas di akar pack (`x.png`).
/// Jalur lain (termasuk `../` untuk zip-slip) tidak pernah ditulis ke
/// disk; modul ini hanya membaca entri yang cocok dari memori.
fn nama_dari_jalur(jalur: &str) -> Option<String> {
    let normal = jalur.replace('\\', "/").to_lowercase();
    let berkas = normal.rsplit('/').next()?;
    let nama = berkas.strip_suffix(".png")?;
    if !nama_dicari().contains(&nama) {
        return None;
    }
    let cocok = normal == format!("{nama}.png")
        || normal.ends_with(&format!("assets/minecraft/textures/block/{nama}.png"))
        || normal.ends_with(&format!("textures/block/{nama}.png"))
        || normal.ends_with(&format!("textures/blocks/{nama}.png"));
    cocok.then(|| nama.to_owned())
}

// --- CRC-32 (IEEE) untuk verifikasi entri zip & cache ---

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

// --- Pembaca ZIP/JAR minimal (stored + deflate) ---

struct EntriZip {
    nama_jalur: String,
    metode: u16,
    flag: u16,
    crc: u32,
    ukuran_kompres: u32,
    ukuran_asli: u32,
    offset_lokal: u32,
}

fn u16le(data: &[u8], i: usize) -> Result<u16, String> {
    data.get(i..i + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "Berkas jar/zip terpotong.".to_owned())
}

fn u32le(data: &[u8], i: usize) -> Result<u32, String> {
    data.get(i..i + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "Berkas jar/zip terpotong.".to_owned())
}

fn parse_zip(data: &[u8]) -> Result<Vec<EntriZip>, String> {
    if data.len() > MAKS_UKURAN_PAKET {
        return Err("Berkas terlalu besar (maks 1 GB).".to_owned());
    }
    if data.len() < 22 {
        return Err("Berkas bukan jar/zip yang valid.".to_owned());
    }
    // Cari End Of Central Directory dari belakang (komentar maks 64 KiB).
    let awal_cari = data.len().saturating_sub(22 + 65_535);
    let mut eocd = None;
    for i in (awal_cari..=data.len() - 22).rev() {
        if &data[i..i + 4] == b"PK\x05\x06" {
            let komentar = u16le(data, i + 20)? as usize;
            if i + 22 + komentar == data.len() {
                eocd = Some(i);
                break;
            }
        }
    }
    let eocd = eocd.ok_or("Berkas bukan jar/zip yang valid (penutup zip tidak ditemukan).")?;
    let jumlah = u16le(data, eocd + 10)? as usize;
    let ukuran_cd = u32le(data, eocd + 12)? as usize;
    let offset_cd = u32le(data, eocd + 16)? as usize;
    if jumlah == 0xFFFF || ukuran_cd == 0xFFFF_FFFF || offset_cd == 0xFFFF_FFFF {
        return Err("Format ZIP64 tidak didukung importer ini.".to_owned());
    }
    if offset_cd
        .checked_add(ukuran_cd)
        .is_none_or(|akhir| akhir > data.len())
    {
        return Err("Berkas jar/zip rusak (direktori zip di luar berkas).".to_owned());
    }
    let mut entri = Vec::new();
    let mut pos = offset_cd;
    for _ in 0..jumlah {
        if data.get(pos..pos + 4) != Some(b"PK\x01\x02".as_slice()) {
            return Err("Berkas jar/zip rusak (entri direktori tidak valid).".to_owned());
        }
        let panjang_nama = u16le(data, pos + 28)? as usize;
        let panjang_extra = u16le(data, pos + 30)? as usize;
        let panjang_komentar = u16le(data, pos + 32)? as usize;
        let nama_bytes = data
            .get(pos + 46..pos + 46 + panjang_nama)
            .ok_or("Berkas jar/zip terpotong.")?;
        entri.push(EntriZip {
            nama_jalur: String::from_utf8_lossy(nama_bytes).into_owned(),
            flag: u16le(data, pos + 8)?,
            metode: u16le(data, pos + 10)?,
            crc: u32le(data, pos + 16)?,
            ukuran_kompres: u32le(data, pos + 20)?,
            ukuran_asli: u32le(data, pos + 24)?,
            offset_lokal: u32le(data, pos + 42)?,
        });
        pos += 46 + panjang_nama + panjang_extra + panjang_komentar;
    }
    Ok(entri)
}

fn ekstrak_entri(data: &[u8], entri: &EntriZip) -> Result<Vec<u8>, String> {
    if entri.flag & 0x1 != 0 {
        return Err(format!(
            "Entri {} terenkripsi, tidak bisa dibaca.",
            entri.nama_jalur
        ));
    }
    if entri.ukuran_asli > MAKS_UKURAN_ENTRI {
        return Err(format!(
            "Tekstur {} terlalu besar ({} byte).",
            entri.nama_jalur, entri.ukuran_asli
        ));
    }
    let pos = entri.offset_lokal as usize;
    if data.get(pos..pos + 4) != Some(b"PK\x03\x04".as_slice()) {
        return Err("Berkas jar/zip rusak (header lokal tidak valid).".to_owned());
    }
    let panjang_nama = u16le(data, pos + 26)? as usize;
    let panjang_extra = u16le(data, pos + 28)? as usize;
    let awal = pos + 30 + panjang_nama + panjang_extra;
    let akhir = awal
        .checked_add(entri.ukuran_kompres as usize)
        .filter(|a| *a <= data.len())
        .ok_or("Berkas jar/zip terpotong.")?;
    let kompres = &data[awal..akhir];
    let hasil = match entri.metode {
        0 => kompres.to_vec(),
        8 => {
            let mut pembaca =
                flate2::read::DeflateDecoder::new(kompres).take(entri.ukuran_asli as u64 + 1);
            let mut buf = Vec::with_capacity(entri.ukuran_asli as usize);
            pembaca
                .read_to_end(&mut buf)
                .map_err(|e| format!("Gagal membuka kompresi {}: {e}", entri.nama_jalur))?;
            buf
        }
        metode => {
            return Err(format!(
                "Metode kompresi zip {metode} pada {} tidak didukung.",
                entri.nama_jalur
            ))
        }
    };
    if hasil.len() != entri.ukuran_asli as usize {
        return Err(format!(
            "Ukuran {} tidak cocok setelah dibuka.",
            entri.nama_jalur
        ));
    }
    if crc32(&hasil) != entri.crc {
        return Err(format!(
            "CRC {} tidak cocok; berkas mungkin rusak.",
            entri.nama_jalur
        ));
    }
    Ok(hasil)
}

// --- Dekode PNG -> tile 32x32 ---

/// Perlakuan alpha saat tekstur sumber dijadikan tile.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ModeAlpha {
    /// Alpha dipertahankan (termasuk kaca).
    Biasa,
    /// Daun: alpha <128 -> 0, >=128 -> 255 (cutout tegas).
    DaunCutout,
    /// Air: alpha piksel tak-tembus dijepit ke 180..=220, mendekati
    /// translusensi air Minecraft (~0,8) dan tidak pernah terlalu
    /// rendah/pucat; piksel alpha 0 tetap 0.
    Air,
}

fn dekode_png(png: &[u8]) -> Result<macroquad::prelude::Image, String> {
    macroquad::prelude::Image::from_file_with_format(
        png,
        Some(macroquad::prelude::ImageFormat::Png),
    )
    .map_err(|e| format!("PNG tidak bisa didekode: {e}"))
}

/// Skalakan region persegi sumber ke tile 32x32, terapkan tint +
/// mode alpha. `gambar.bytes` RGBA baris-per-baris.
///
/// Sumber lebih besar dari 32 (tekstur HD) di-rata-ratakan per kotak
/// dengan pooling sadar-alfa (alpha = maksimum kotak, warna =
/// rata-rata berbobot alpha) — bukan point-sample: garis tangkai
/// 1px hasil anti-alias pack HD tidak boleh hilang/putus. Sumber
/// <= 32 (native/upscale) tetap nearest-neighbour seperti sebelumnya.
#[allow(clippy::too_many_arguments)]
fn region_ke_tile(
    bytes: &[u8],
    lebar_sumber: usize,
    sx0: usize,
    sy0: usize,
    lebar_region: usize,
    tinggi_region: usize,
    tint: Option<[f32; 3]>,
    mode: ModeAlpha,
) -> Vec<u8> {
    let mut tile = vec![0u8; TILE_PX * TILE_PX * 4];
    for y in 0..TILE_PX {
        let ry0 = sy0 + y * tinggi_region / TILE_PX;
        let ry1 = if tinggi_region > TILE_PX {
            sy0 + ((y + 1) * tinggi_region / TILE_PX)
                .min(tinggi_region)
                .max(y * tinggi_region / TILE_PX + 1)
        } else {
            ry0 + 1
        };
        for x in 0..TILE_PX {
            let rx0 = sx0 + x * lebar_region / TILE_PX;
            let rx1 = if lebar_region > TILE_PX {
                sx0 + ((x + 1) * lebar_region / TILE_PX)
                    .min(lebar_region)
                    .max(x * lebar_region / TILE_PX + 1)
            } else {
                rx0 + 1
            };
            // Pooling sadar-alfa: alpha = maksimum kotak, warna =
            // rata-rata berbobot alpha (piksel transparan tidak
            // menggelapkan). Kotak opak penuh = rata-rata biasa.
            let mut jumlah_rgb = [0u32; 3];
            let mut berat = 0u32;
            let mut alpha_maks = 0u8;
            for sy in ry0..ry1 {
                for sx in rx0..rx1 {
                    let si = (sy * lebar_sumber + sx) * 4;
                    let a = bytes[si + 3];
                    alpha_maks = alpha_maks.max(a);
                    let a32 = a as u32;
                    for c in 0..3 {
                        jumlah_rgb[c] += bytes[si + c] as u32 * a32;
                    }
                    berat += a32;
                }
            }
            let di = (y * TILE_PX + x) * 4;
            let mut rgba = if berat == 0 {
                [0u8, 0, 0, 0]
            } else {
                [
                    (jumlah_rgb[0] / berat) as u8,
                    (jumlah_rgb[1] / berat) as u8,
                    (jumlah_rgb[2] / berat) as u8,
                    alpha_maks,
                ]
            };
            if let Some(t) = tint {
                for (kanal, faktor) in rgba[..3].iter_mut().zip(t) {
                    *kanal = (*kanal as f32 * faktor).round().clamp(0.0, 255.0) as u8;
                }
            }
            rgba[3] = match mode {
                ModeAlpha::Biasa => rgba[3],
                ModeAlpha::DaunCutout => {
                    if rgba[3] < 128 {
                        rgba = [0, 0, 0, 0];
                        0
                    } else {
                        255
                    }
                }
                ModeAlpha::Air => {
                    if rgba[3] == 0 {
                        0
                    } else {
                        rgba[3].clamp(180, 220)
                    }
                }
            };
            tile[di..di + 4].copy_from_slice(&rgba);
        }
    }
    tile
}

/// Dekode satu PNG menjadi tile RGBA 32x32 (nearest-neighbour).
/// Tekstur animasi (tinggi kelipatan lebar, mis. air 16x512) diambil
/// frame pertamanya. Tekstur HD (32/64/...) diskalakan turun.
fn png_ke_tile(png: &[u8], tint: Option<[f32; 3]>, mode: ModeAlpha) -> Result<Vec<u8>, String> {
    let gambar = dekode_png(png)?;
    let (lebar, tinggi) = (gambar.width, gambar.height);
    if !(8..=2048).contains(&lebar) || !(8..=8192).contains(&tinggi) {
        return Err(format!("Ukuran tekstur {lebar}x{tinggi} tidak wajar."));
    }
    let tinggi_frame = if tinggi > lebar && tinggi % lebar == 0 {
        lebar // strip animasi: frame pertama di atas
    } else {
        tinggi
    };
    Ok(region_ke_tile(
        &gambar.bytes,
        lebar as usize,
        0,
        0,
        lebar as usize,
        tinggi_frame as usize,
        tint,
        mode,
    ))
}

/// Maks frame animasi air yang disimpan (strip vanilla 32 frame).
pub const MAKS_FRAME_AIR: usize = 32;

/// Semua frame strip vertikal air (`water_still`/`water_flow`)
/// sebagai tile RGBA 32x32 bertint air plains. PNG bukan strip
/// (tinggi bukan kelipatan lebar) menghasilkan tepat 1 frame.
/// Frame dibatasi `MAKS_FRAME_AIR` pertama.
fn png_ke_frame_air(png: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let gambar = dekode_png(png)?;
    let (lebar, tinggi) = (gambar.width, gambar.height);
    if !(8..=2048).contains(&lebar) || !(8..=8192).contains(&tinggi) {
        return Err(format!("Ukuran tekstur air {lebar}x{tinggi} tidak wajar."));
    }
    let tint_air = Some([0.25, 0.46, 0.89]); // #3F76E4, sama PETA_TILE 13
    if tinggi > lebar && tinggi % lebar == 0 {
        let jumlah = ((tinggi / lebar) as usize).min(MAKS_FRAME_AIR);
        Ok((0..jumlah)
            .map(|f| {
                region_ke_tile(
                    &gambar.bytes,
                    lebar as usize,
                    0,
                    f * lebar as usize,
                    lebar as usize,
                    lebar as usize,
                    tint_air,
                    ModeAlpha::Air,
                )
            })
            .collect())
    } else {
        Ok(vec![region_ke_tile(
            &gambar.bytes,
            lebar as usize,
            0,
            0,
            lebar as usize,
            tinggi as usize,
            tint_air,
            ModeAlpha::Air,
        )])
    }
}

/// Susun tile dari peta nama-tekstur -> bytes PNG yang sudah terkumpul.
fn susun_tile(
    png_per_nama: &HashMap<String, Vec<u8>>,
    sumber: String,
) -> Result<HasilImpor, String> {
    let mut tiles = Vec::new();
    let mut nama_tekstur = Vec::new();
    let mut tile_gagal = Vec::new();
    let mut galat_terakhir = String::new();
    let mut galat: Vec<String> = Vec::new();
    for (tile, kandidat, tint) in PETA_TILE {
        for nama in *kandidat {
            let Some(png) = png_per_nama.get(*nama) else {
                continue;
            };
            let mode = if TILE_DAUN.contains(tile) {
                ModeAlpha::DaunCutout
            } else if *tile == 13 {
                ModeAlpha::Air
            } else {
                ModeAlpha::Biasa
            };
            match png_ke_tile(png, *tint, mode) {
                Ok(mut rgba) => {
                    // Blok padat (bukan daun/kaca/air/tanaman/bunga)
                    // selalu opaque penuh. Piksel setengah transparan
                    // pada tekstur pack membuat muka diblend dan blok
                    // tampak tembus pandang; Minecraft tidak pernah
                    // menampilkan blok padat seperti itu.
                    if !TILE_BERALFA.contains(tile) {
                        for piksel in rgba.as_chunks_mut::<4>().0.iter_mut() {
                            piksel[3] = 255;
                        }
                    }
                    if *tile == 9 {
                        // Kaca blok = cutout: alpha dibinarisasi
                        // (<128 transparan, >=128 opak).
                        for piksel in rgba.as_chunks_mut::<4>().0.iter_mut() {
                            piksel[3] = if piksel[3] < 128 { 0 } else { 255 };
                        }
                    }
                    tiles.push((*tile, rgba));
                    nama_tekstur.push((*nama).to_owned());
                    break;
                }
                Err(e) => {
                    galat_terakhir = format!("{nama}.png: {e}");
                    galat.push(galat_terakhir.clone());
                }
            }
        }
        if !tiles.iter().any(|(t, _)| t == tile) {
            tile_gagal.push(*tile);
        }
    }
    // Tempel overlay sisi rumput (ditint) di atas tile sisi rumput.
    if let Some((_, sisi)) = tiles.iter_mut().find(|(t, _)| *t == 1) {
        for nama in OVERLAY_SISI_RUMPUT {
            if let Some(png) = png_per_nama.get(*nama) {
                if let Ok(overlay) = png_ke_tile(png, Some([0.57, 0.74, 0.35]), ModeAlpha::Biasa) {
                    for (dasar, atas) in sisi
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(overlay.as_chunks::<4>().0.iter())
                    {
                        let a = atas[3] as f32 / 255.0;
                        for k in 0..3 {
                            dasar[k] =
                                (atas[k] as f32 * a + dasar[k] as f32 * (1.0 - a)).round() as u8;
                        }
                        dasar[3] = dasar[3].max(atas[3]);
                    }
                    nama_tekstur.push((*nama).to_owned());
                }
                break;
            }
        }
    }
    if tiles.is_empty() {
        return Err(if galat_terakhir.is_empty() {
            "Tidak ada tekstur blok yang dikenali. Pastikan berkasnya jar versi \
             Minecraft Java, folder instalasi .minecraft, atau asset pack \
             berisi assets/minecraft/textures/block/*.png."
                .to_owned()
        } else {
            format!("Tekstur ditemukan tetapi gagal dibaca ({galat_terakhir}).")
        });
    }
    tiles.sort_by_key(|(t, _)| *t);
    // Frame animasi air: still utama, flow terpisah; tile 13 di atas
    // sudah frame pertama kandidat yang menang (still, else flow).
    let mut frame_air = |nama: &str| -> Vec<Vec<u8>> {
        match png_per_nama.get(nama) {
            Some(png) => match png_ke_frame_air(png) {
                Ok(frame) => frame,
                Err(e) => {
                    // Tile 13 mungkin sudah mencatat galat yang sama.
                    let pesan = format!("{nama}.png: {e}");
                    if !galat.contains(&pesan) {
                        galat.push(pesan);
                    }
                    Vec::new()
                }
            },
            None => Vec::new(),
        }
    };
    let animasi_air_flow = frame_air("water_flow");
    let mut animasi_air = frame_air("water_still");
    if animasi_air.is_empty() {
        animasi_air = animasi_air_flow.clone();
    }
    Ok(HasilImpor {
        tiles,
        sumber,
        nama_tekstur,
        tile_gagal,
        total_dicari: PETA_TILE.len(),
        galat,
        animasi_air,
        animasi_air_flow,
        ui: UiLokal::default(),
    })
}

/// Impor dari bytes jar/zip (jar versi Minecraft atau asset pack zip).
/// Hanya entri tekstur blok yang dicari yang dibuka; isi lain diabaikan.
pub fn impor_dari_zip(data: &[u8], sumber: &str) -> Result<HasilImpor, String> {
    let entri = parse_zip(data)?;
    let mut png_per_nama: HashMap<String, Vec<u8>> = HashMap::new();
    let mut berkas_ui: HashMap<String, Vec<u8>> = HashMap::new();
    for e in &entri {
        // UI override dari jar/zip yang sama (textures/gui, ui/).
        let jalur_norm = e.nama_jalur.replace('\\', "/").to_lowercase();
        let kandidat_ui = SLOT_UI
            .iter()
            .flat_map(|slot| slot.kandidat.iter())
            .any(|k| jalur_norm == k.jalur || jalur_norm.ends_with(&format!("/{}", k.jalur)));
        if kandidat_ui && !berkas_ui.contains_key(&jalur_norm) {
            if let Ok(bytes) = ekstrak_entri(data, e) {
                // Kunci dinormalkan ke jalur kandidat agar
                // susun_ui_lokal menemukannya.
                for slot in SLOT_UI {
                    for k in slot.kandidat {
                        if jalur_norm == k.jalur || jalur_norm.ends_with(&format!("/{}", k.jalur)) {
                            berkas_ui.entry(k.jalur.to_owned()).or_insert(bytes.clone());
                        }
                    }
                }
            }
        }
        let Some(nama) = nama_dari_jalur(&e.nama_jalur) else {
            continue;
        };
        // Bila ada duplikat, jalur terpendek (paling "resmi") menang:
        // simpan yang pertama kecuali yang sudah ada jalurnya lebih panjang
        // tidak bisa dibandingkan tanpa menyimpan jalur; cukup yang pertama.
        if png_per_nama.contains_key(&nama) {
            continue;
        }
        png_per_nama.insert(nama, ekstrak_entri(data, e)?);
    }
    let mut hasil = susun_tile(&png_per_nama, sumber.to_owned())?;
    hasil.ui = susun_ui_lokal(&berkas_ui);
    Ok(hasil)
}

// --- Cache lokal (hanya di perangkat pengguna) ---

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const MAGIC_CACHE: &[u8; 8] = b"EWASSET2";
/// Format lama (tanpa frame animasi air); tetap bisa dibaca, frame
/// animasinya kosong dan tile 13 memakai frame pertamanya saja.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const MAGIC_CACHE_LAMA: &[u8; 8] = b"EWASSET1";

/// Serialisasi cache v2: magic + jumlah + (tile, panjang, RGBA) +
/// sumber + frame `animasi_air` + frame `animasi_air_flow` + CRC.
/// Pembaca menerima v2 dan v1 lama (fallback aman, tanpa galat).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn cache_ke_bytes(hasil: &HasilImpor) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(MAGIC_CACHE);
    buf.extend_from_slice(&(hasil.tiles.len() as u32).to_le_bytes());
    for (tile, rgba) in &hasil.tiles {
        buf.push(*tile as u8);
        buf.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
        buf.extend_from_slice(rgba);
    }
    buf.extend_from_slice(&(hasil.sumber.len() as u32).to_le_bytes());
    buf.extend_from_slice(hasil.sumber.as_bytes());
    for frame_set in [&hasil.animasi_air, &hasil.animasi_air_flow] {
        let frame_valid: Vec<&Vec<u8>> = frame_set
            .iter()
            .filter(|f| f.len() == TILE_PX * TILE_PX * 4)
            .take(MAKS_FRAME_AIR)
            .collect();
        buf.extend_from_slice(&(frame_valid.len() as u32).to_le_bytes());
        for frame in frame_valid {
            buf.extend_from_slice(frame);
        }
    }
    let crc = crc32(&buf);
    buf.extend_from_slice(&crc.to_le_bytes());
    buf
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn cache_dari_bytes(data: &[u8]) -> Result<HasilImpor, String> {
    let rusak = || "Cache asset lokal rusak; impor ulang dari berkas Minecraft-mu.".to_owned();
    if data.len() < 8 + 4 + 4 + 4 || (&data[..8] != MAGIC_CACHE && &data[..8] != MAGIC_CACHE_LAMA) {
        return Err(rusak());
    }
    let versi_baru = &data[..8] == MAGIC_CACHE;
    let (isi, crc_bytes) = data.split_at(data.len() - 4);
    if crc32(isi) != u32::from_le_bytes(crc_bytes.try_into().map_err(|_| rusak())?) {
        return Err(rusak());
    }
    let mut pos = 8usize;
    let baca_u32 = |pos: &mut usize| -> Result<u32, String> {
        let v = u32le(isi, *pos).map_err(|_| rusak())?;
        *pos += 4;
        Ok(v)
    };
    let jumlah = baca_u32(&mut pos)? as usize;
    if jumlah == 0 || jumlah > JUMLAH_TILE {
        return Err(rusak());
    }
    let mut tiles = Vec::new();
    for _ in 0..jumlah {
        let tile = *isi.get(pos).ok_or_else(rusak)? as usize;
        pos += 1;
        let panjang = baca_u32(&mut pos)? as usize;
        if tile >= JUMLAH_TILE || panjang != TILE_PX * TILE_PX * 4 {
            return Err(rusak());
        }
        let rgba = isi.get(pos..pos + panjang).ok_or_else(rusak)?.to_vec();
        pos += panjang;
        tiles.push((tile, rgba));
    }
    let panjang_sumber = baca_u32(&mut pos)? as usize;
    let sumber_bytes = isi.get(pos..pos + panjang_sumber).ok_or_else(rusak)?;
    let sumber = String::from_utf8_lossy(sumber_bytes).into_owned();
    pos += panjang_sumber;
    // v2: dua set frame animasi air (panjang frame tetap 32x32 RGBA).
    let baca_frame = |pos: &mut usize| -> Result<Vec<Vec<u8>>, String> {
        if !versi_baru {
            return Ok(Vec::new());
        }
        let jumlah_frame = baca_u32(pos)? as usize;
        if jumlah_frame > MAKS_FRAME_AIR {
            return Err(rusak());
        }
        let mut frame_set = Vec::new();
        for _ in 0..jumlah_frame {
            let panjang = TILE_PX * TILE_PX * 4;
            frame_set.push(isi.get(*pos..*pos + panjang).ok_or_else(rusak)?.to_vec());
            *pos += panjang;
        }
        Ok(frame_set)
    };
    let animasi_air = baca_frame(&mut pos)?;
    let animasi_air_flow = baca_frame(&mut pos)?;
    if pos != isi.len() {
        return Err(rusak());
    }
    let total_dicari = PETA_TILE.len();
    let tile_gagal: Vec<usize> = PETA_TILE
        .iter()
        .map(|(t, _, _)| *t)
        .filter(|t| !tiles.iter().any(|(ada, _)| ada == t))
        .collect();
    Ok(HasilImpor {
        tiles,
        sumber: format!("{sumber} (cache lokal)"),
        nama_tekstur: Vec::new(),
        tile_gagal,
        total_dicari,
        galat: Vec::new(),
        animasi_air,
        animasi_air_flow,
        ui: UiLokal::default(),
    })
}

// --- Native (EXE/desktop): folder, deteksi instalasi, dialog berkas ---

#[cfg(not(target_arch = "wasm32"))]
fn nama_tampil(jalur: &Path) -> String {
    jalur
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "asset lokal".to_owned())
}

/// Baca tekstur dari folder `.../textures/block` (atau folder block itu).
#[cfg(not(target_arch = "wasm32"))]
fn impor_dari_folder_block(folder: &Path, sumber: String) -> Result<HasilImpor, String> {
    let mut png_per_nama = HashMap::new();
    for nama in nama_dicari() {
        let berkas = folder.join(format!("{nama}.png"));
        if let Ok(bytes) = std::fs::read(&berkas) {
            if bytes.len() as u64 <= MAKS_UKURAN_ENTRI as u64 {
                png_per_nama.insert(nama.to_owned(), bytes);
            }
        }
    }
    susun_tile(&png_per_nama, sumber)
}

/// Jelajahi folder terbatas (kedalaman maks 5, kecuali cabang
/// `mod-content` Horizon) mencari folder
/// `assets/minecraft/textures/block` dan berkas jar/zip kandidat.
/// Folder dunia/log dilewati agar deteksi Horizon/launcher tidak
/// menghabiskan waktu di save pemain.
#[cfg(not(target_arch = "wasm32"))]
fn jelajah_sumber(akar: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut folder_block = Vec::new();
    let mut jars: Vec<(bool, std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut antre: Vec<(PathBuf, usize)> = vec![(akar.to_path_buf(), 0)];
    let mut dikunjungi = 0usize;
    while let Some((folder, kedalaman)) = antre.pop() {
        dikunjungi += 1;
        if dikunjungi > 4000 {
            break;
        }
        let normal = folder.to_string_lossy().replace('\\', "/").to_lowercase();
        if normal.ends_with("assets/minecraft/textures/block")
            || normal.ends_with("textures/block")
            || normal.ends_with("textures/blocks")
        {
            folder_block.push(folder.clone());
        }
        let Ok(isi) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entri in isi.flatten() {
            let jalur = entri.path();
            let nama = entri.file_name().to_string_lossy().to_lowercase();
            if jalur.is_dir() {
                // Horizon (versi baru) menyimpan hasil prepare di
                // `.horizon-cache/mod-content/<hash>/assets/minecraft/textures/block`
                // (kedalaman 7). Cabang mod-content diberi jatah lebih
                // agar teksturnya terjangkau; cabang lain tetap 5.
                let batas = if normal.contains("/.horizon-cache/mod-content") {
                    8
                } else {
                    5
                };
                if kedalaman < batas
                    && !matches!(
                        nama.as_str(),
                        "saves"
                            | "logs"
                            | "screenshots"
                            | "crash-reports"
                            | ".git"
                            | "node_modules"
                            | "debug"
                            | "backups"
                    )
                {
                    antre.push((jalur, kedalaman + 1));
                }
            } else if jalur
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jar") || e.eq_ignore_ascii_case("zip"))
            {
                let meta = entri.metadata().ok();
                let ukuran = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                if (100..=MAKS_UKURAN_PAKET as u64).contains(&ukuran) {
                    let di_versions = jalur
                        .to_string_lossy()
                        .replace('\\', "/")
                        .to_lowercase()
                        .contains("/versions/");
                    let mtime = meta
                        .and_then(|m| m.modified().ok())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    jars.push((di_versions, mtime, ukuran, jalur));
                }
            }
        }
    }
    // Jar versi resmi dulu, lalu terbaru, lalu terbesar (jar Minecraft
    // jauh lebih besar dari jar mod kecil yang tidak berisi tekstur).
    jars.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
    });
    (
        folder_block,
        jars.into_iter().take(10).map(|(_, _, _, p)| p).collect(),
    )
}

/// Impor dari jalur pilihan pengguna: berkas `.jar`/`.zip`, folder
/// instalasi `.minecraft`, folder Horizon/instance launcher, folder
/// versi, folder asset pack, atau folder block langsung. Untuk folder,
/// semua sumber kandidat di dalamnya dicoba dan yang tile-nya paling
/// banyak yang dipakai (jar mod kecil tidak mengalahkan jar Minecraft).
#[cfg(not(target_arch = "wasm32"))]
pub fn impor_dari_jalur(jalur: &Path) -> Result<HasilImpor, String> {
    if jalur.is_file() {
        let data = std::fs::read(jalur)
            .map_err(|e| format!("Tidak bisa membaca {}: {e}", nama_tampil(jalur)))?;
        return impor_dari_zip(&data, &nama_tampil(jalur));
    }
    if !jalur.is_dir() {
        return Err(format!("Jalur {} tidak ditemukan.", nama_tampil(jalur)));
    }
    let sumber = nama_tampil(jalur);
    let mut terbaik: Option<HasilImpor> = None;
    fn pertimbangkan(terbaik: &mut Option<HasilImpor>, hasil: HasilImpor) {
        if terbaik
            .as_ref()
            .is_none_or(|lama| hasil.jumlah() > lama.jumlah())
        {
            *terbaik = Some(hasil);
        }
    }
    // Folder block langsung / tata letak pack standar di akar.
    for relatif in [
        "assets/minecraft/textures/block",
        "textures/block",
        "block",
        ".",
    ] {
        let folder = if relatif == "." {
            jalur.to_path_buf()
        } else {
            jalur.join(relatif)
        };
        if folder.is_dir() {
            if let Ok(hasil) = impor_dari_folder_block(&folder, sumber.clone()) {
                pertimbangkan(&mut terbaik, hasil);
            }
        }
    }
    if terbaik.as_ref().is_some_and(|h| h.jumlah() >= 60) {
        return Ok(terbaik.unwrap());
    }
    let (folder_block, jars) = jelajah_sumber(jalur);
    for folder in folder_block {
        if let Ok(hasil) = impor_dari_folder_block(&folder, sumber.clone()) {
            pertimbangkan(&mut terbaik, hasil);
        }
    }
    for jar in jars {
        if terbaik.as_ref().is_some_and(|h| h.jumlah() >= 60) {
            break;
        }
        if let Ok(data) = std::fs::read(&jar) {
            if let Ok(hasil) = impor_dari_zip(&data, &nama_tampil(&jar)) {
                pertimbangkan(&mut terbaik, hasil);
            }
        }
    }
    terbaik.ok_or_else(|| {
        format!(
            "Di folder {sumber} tidak ditemukan jar versi Minecraft atau folder \
             assets/minecraft/textures/block. Pilih berkas .jar di folder \
             versions\\<versi>\\ instalasi Minecraft-mu, atau folder .minecraft-nya."
        )
    })
}

// --- Milestone 13: UI override lokal ---
//
// Lapisan UI dari folder `assets-lokal/` pengguna sendiri, prioritas
// per slot: `ui/` (struktur utama Entrepreneur World) >
// `textures/gui/...` (struktur resource pack) >
// `assets/minecraft/textures/gui/...` (struktur jar/pack Minecraft).
// Di dalam satu lapisan, sprite modern menang atas crop legacy
// `widgets.png`. Berkas rusak/ukuran tak wajar hanya membuat slot
// itu jatuh ke kandidat berikutnya / UI bawaan + tercatat di galat;
// tidak pernah crash dan tidak ada asset Mojang yang dibundel.
//
// Pemetaan slot -> kandidat (urut prioritas):
//   panel           ui/panel.png
//   button          ui/button.png
//                   textures/gui/sprites/widget/button.png
//                   textures/gui/widgets.png        crop (0,66,200,20)
//                   assets/minecraft/textures/gui/sprites/widget/button.png
//                   assets/minecraft/textures/gui/widgets.png crop sama
//   button_hover    ui/button_hover.png (alias ui/button_highlighted.png)
//                   .../sprites/widget/button_highlighted.png
//                   widgets.png crop (0,86,200,20)   (+ versi assets/...)
//   button_disabled ui/button_disabled.png
//                   .../sprites/widget/button_disabled.png
//                   widgets.png crop (0,46,200,20)   (+ versi assets/...)
//   hotbar          ui/hotbar.png
//                   textures/gui/sprites/hud/hotbar.png (182x22)
//                   widgets.png crop (0,0,182,22)    (+ versi assets/...)
//   hotbar_selection ui/hotbar_selection.png
//                   textures/gui/sprites/hud/hotbar_selection.png (24x23)
//                   widgets.png crop (0,22,24,22)    (+ versi assets/...)
//   icon_coin/map/mission/avatar/business
//                   ui/icon_coin.png, ui/icon_map.png,
//                   ui/icon_mission.png, ui/icon_avatar.png,
//                   ui/icon_business.png (tanpa padanan Minecraft;
//                   panel/ikon memang hanya dari struktur ui/ pengguna)
// Crop legacy memakai koordinat atlas widgets.png klasik 256x256
// (button disabled/normal/hover di y 46/66/86, hotbar di (0,0),
// selection di (0,22)); pack HD (512/1024) diskalakan proporsional.

/// Jumlah slot UI yang dicari (penyebut status "UI x/y").
pub const JUMLAH_UI_DICARI: usize = 11;

/// Satu gambar UI hasil muat: RGBA mentah ukuran asli sumber
/// (tidak diskalakan; main yang menggambar/stretch/nine-slice).
#[derive(Clone, Debug)]
pub struct UiGambar {
    pub lebar: u32,
    pub tinggi: u32,
    /// RGBA baris-per-baris, panjang `lebar * tinggi * 4`.
    pub rgba: Vec<u8>,
    /// Jalur relatif sumber yang menang, mis. `ui/button.png` atau
    /// `textures/gui/widgets.png#button` untuk hasil crop legacy.
    /// Relatif saja, bukan jalur lengkap perangkat pengguna.
    #[allow(dead_code)]
    pub sumber: String,
    /// Border nine-slice yang disarankan dalam piksel sumber,
    /// urutan [kiri, atas, kanan, bawah]: panel 8, button 3,
    /// hotbar 2, selection/ikon 0. Sudah dijepit agar muat di
    /// gambar kecil. Main boleh mengabaikannya dan stretch biasa.
    #[allow(dead_code)]
    pub border: [u32; 4],
}

/// UI override dari `assets-lokal/`; slot `None` = pakai UI bawaan.
#[derive(Clone, Debug)]
pub struct UiLokal {
    pub panel: Option<UiGambar>,
    pub button: Option<UiGambar>,
    pub button_hover: Option<UiGambar>,
    pub button_disabled: Option<UiGambar>,
    pub hotbar: Option<UiGambar>,
    pub hotbar_selection: Option<UiGambar>,
    pub icon_coin: Option<UiGambar>,
    pub icon_map: Option<UiGambar>,
    pub icon_mission: Option<UiGambar>,
    pub icon_avatar: Option<UiGambar>,
    pub icon_business: Option<UiGambar>,
    /// Slot yang berhasil dimuat (pembilang status "UI x/y").
    pub jumlah_terpakai: usize,
    /// Total slot yang dicari (`JUMLAH_UI_DICARI`).
    pub jumlah_dicari: usize,
    /// Berkas UI yang ditemukan tetapi rusak/terlalu besar.
    pub galat: Vec<String>,
    /// Status ringkas siap tampil, mis. "UI lokal: 5/11 override aktif".
    pub status: String,
}

impl Default for UiLokal {
    fn default() -> Self {
        UiLokal {
            panel: None,
            button: None,
            button_hover: None,
            button_disabled: None,
            hotbar: None,
            hotbar_selection: None,
            icon_coin: None,
            icon_map: None,
            icon_mission: None,
            icon_avatar: None,
            icon_business: None,
            jumlah_terpakai: 0,
            jumlah_dicari: JUMLAH_UI_DICARI,
            galat: Vec::new(),
            status: format!("UI lokal: 0/{JUMLAH_UI_DICARI} override (UI bawaan)."),
        }
    }
}

impl UiLokal {
    #[cfg(test)]
    pub fn ada(&self) -> bool {
        self.jumlah_terpakai > 0
    }
}

fn status_ui(terpakai: usize, dicari: usize, jumlah_galat: usize) -> String {
    let mut status = if terpakai == 0 {
        format!("UI lokal: 0/{dicari} override (UI bawaan)")
    } else {
        format!("UI lokal: {terpakai}/{dicari} override aktif")
    };
    if jumlah_galat > 0 {
        status.push_str(&format!("; {jumlah_galat} berkas UI bermasalah"));
    }
    status.push('.');
    status
}

struct KandidatUi {
    jalur: &'static str,
    border: [u32; 4],
    /// Crop (x, y, lebar, tinggi) dalam koordinat widgets.png 256x256.
    crop: Option<[u32; 4]>,
}

const fn kandidat(jalur: &'static str, border: u32) -> KandidatUi {
    KandidatUi {
        jalur,
        border: [border; 4],
        crop: None,
    }
}

const fn kandidat_crop(jalur: &'static str, border: u32, crop: [u32; 4]) -> KandidatUi {
    KandidatUi {
        jalur,
        border: [border; 4],
        crop: Some(crop),
    }
}

struct SlotUi {
    /// Nama slot untuk label sumber crop, mis. `widgets.png#button`.
    nama: &'static str,
    kandidat: &'static [KandidatUi],
}

/// Tabel slot UI; urutan harus sama dengan urutan pengisian di
/// `susun_ui_lokal` (panel, button, hover, disabled, hotbar,
/// selection, coin, map, mission, avatar, business).
const SLOT_UI: &[SlotUi] = &[
    SlotUi {
        nama: "panel",
        kandidat: &[kandidat("ui/panel.png", 8)],
    },
    SlotUi {
        nama: "button",
        kandidat: &[
            kandidat("ui/button.png", 3),
            kandidat("textures/gui/sprites/widget/button.png", 3),
            kandidat_crop("textures/gui/widgets.png", 3, [0, 66, 200, 20]),
            kandidat("assets/minecraft/textures/gui/sprites/widget/button.png", 3),
            kandidat_crop(
                "assets/minecraft/textures/gui/widgets.png",
                3,
                [0, 66, 200, 20],
            ),
        ],
    },
    SlotUi {
        nama: "button_hover",
        kandidat: &[
            kandidat("ui/button_hover.png", 3),
            kandidat("ui/button_highlighted.png", 3),
            kandidat("textures/gui/sprites/widget/button_highlighted.png", 3),
            kandidat_crop("textures/gui/widgets.png", 3, [0, 86, 200, 20]),
            kandidat(
                "assets/minecraft/textures/gui/sprites/widget/button_highlighted.png",
                3,
            ),
            kandidat_crop(
                "assets/minecraft/textures/gui/widgets.png",
                3,
                [0, 86, 200, 20],
            ),
        ],
    },
    SlotUi {
        nama: "button_disabled",
        kandidat: &[
            kandidat("ui/button_disabled.png", 3),
            kandidat("textures/gui/sprites/widget/button_disabled.png", 3),
            kandidat_crop("textures/gui/widgets.png", 3, [0, 46, 200, 20]),
            kandidat(
                "assets/minecraft/textures/gui/sprites/widget/button_disabled.png",
                3,
            ),
            kandidat_crop(
                "assets/minecraft/textures/gui/widgets.png",
                3,
                [0, 46, 200, 20],
            ),
        ],
    },
    SlotUi {
        nama: "hotbar",
        kandidat: &[
            kandidat("ui/hotbar.png", 2),
            kandidat("textures/gui/sprites/hud/hotbar.png", 2),
            kandidat_crop("textures/gui/widgets.png", 2, [0, 0, 182, 22]),
            kandidat("assets/minecraft/textures/gui/sprites/hud/hotbar.png", 2),
            kandidat_crop(
                "assets/minecraft/textures/gui/widgets.png",
                2,
                [0, 0, 182, 22],
            ),
        ],
    },
    SlotUi {
        nama: "hotbar_selection",
        kandidat: &[
            kandidat("ui/hotbar_selection.png", 0),
            kandidat("textures/gui/sprites/hud/hotbar_selection.png", 0),
            kandidat_crop("textures/gui/widgets.png", 0, [0, 22, 24, 22]),
            kandidat(
                "assets/minecraft/textures/gui/sprites/hud/hotbar_selection.png",
                0,
            ),
            kandidat_crop(
                "assets/minecraft/textures/gui/widgets.png",
                0,
                [0, 22, 24, 22],
            ),
        ],
    },
    SlotUi {
        nama: "icon_coin",
        kandidat: &[kandidat("ui/icon_coin.png", 0)],
    },
    SlotUi {
        nama: "icon_map",
        kandidat: &[kandidat("ui/icon_map.png", 0)],
    },
    SlotUi {
        nama: "icon_mission",
        kandidat: &[kandidat("ui/icon_mission.png", 0)],
    },
    SlotUi {
        nama: "icon_avatar",
        kandidat: &[kandidat("ui/icon_avatar.png", 0)],
    },
    SlotUi {
        nama: "icon_business",
        kandidat: &[kandidat("ui/icon_business.png", 0)],
    },
];

/// Batas wajar gambar UI: tiap sisi 1..=4096 (pack HD), total
/// piksel <= 8 juta, berkas <= 8 MiB (dicek pemanggil folder).
fn png_ke_ui(png: &[u8], kandidat: &KandidatUi, nama_slot: &str) -> Result<UiGambar, String> {
    if png.len() as u64 > MAKS_UKURAN_ENTRI as u64 {
        return Err(format!("berkas {} byte terlalu besar", png.len()));
    }
    let gambar = dekode_png(png)?;
    let (lebar, tinggi) = (gambar.width as u32, gambar.height as u32);
    if !(1..=4096).contains(&lebar)
        || !(1..=4096).contains(&tinggi)
        || lebar as u64 * tinggi as u64 > 8_388_608
    {
        return Err(format!("ukuran {lebar}x{tinggi} tidak wajar untuk UI"));
    }
    let (lebar_akhir, tinggi_akhir, rgba, sumber) = match kandidat.crop {
        None => (
            lebar,
            tinggi,
            gambar.bytes.clone(),
            kandidat.jalur.to_owned(),
        ),
        Some([cx, cy, cw, ch]) => {
            // Skalakan koordinat atlas 256 ke ukuran sumber nyata
            // (pack HD 512/1024; atlas lebih kecil ikut mengecil).
            let skala_x = lebar as f64 / 256.0;
            let skala_y = tinggi as f64 / 256.0;
            let x0 = (cx as f64 * skala_x).round() as u32;
            let y0 = (cy as f64 * skala_y).round() as u32;
            let w = ((cw as f64 * skala_x).round() as u32).max(1);
            let h = ((ch as f64 * skala_y).round() as u32).max(1);
            if x0 + w > lebar || y0 + h > tinggi {
                return Err(format!(
                    "atlas {lebar}x{tinggi} terlalu kecil untuk crop {nama_slot}"
                ));
            }
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in y0..y0 + h {
                let awal = ((y * lebar + x0) * 4) as usize;
                rgba.extend_from_slice(&gambar.bytes[awal..awal + (w * 4) as usize]);
            }
            (w, h, rgba, format!("{}#{nama_slot}", kandidat.jalur))
        }
    };
    // Jepit border agar nine-slice selalu muat (gambar kecil).
    let maks_x = lebar_akhir.saturating_sub(1) / 2;
    let maks_y = tinggi_akhir.saturating_sub(1) / 2;
    let border = [
        kandidat.border[0].min(maks_x),
        kandidat.border[1].min(maks_y),
        kandidat.border[2].min(maks_x),
        kandidat.border[3].min(maks_y),
    ];
    Ok(UiGambar {
        lebar: lebar_akhir,
        tinggi: tinggi_akhir,
        rgba,
        sumber,
        border,
    })
}

/// Susun `UiLokal` dari peta jalur-relatif -> bytes PNG yang sudah
/// terkumpul (kunci tidak peka huruf besar/kecil dan pemisah `\`).
/// Inti murni `baca_ui_lokal`; juga bisa dipakai main untuk sumber
/// lain (mis. entri zip) tanpa menyentuh disk.
pub fn susun_ui_lokal(berkas: &HashMap<String, Vec<u8>>) -> UiLokal {
    let normal: HashMap<String, &Vec<u8>> = berkas
        .iter()
        .map(|(jalur, bytes)| (jalur.replace('\\', "/").to_lowercase(), bytes))
        .collect();
    let mut slot_terisi: Vec<Option<UiGambar>> = Vec::new();
    let mut galat: Vec<String> = Vec::new();
    for slot in SLOT_UI {
        let mut terisi = None;
        for kandidat in slot.kandidat {
            let Some(png) = normal.get(kandidat.jalur) else {
                continue;
            };
            match png_ke_ui(png, kandidat, slot.nama) {
                Ok(gambar) => {
                    terisi = Some(gambar);
                    break;
                }
                Err(e) => galat.push(format!(
                    "{}: {e}; slot {} fallback ke kandidat/UI bawaan.",
                    kandidat.jalur, slot.nama
                )),
            }
        }
        slot_terisi.push(terisi);
    }
    debug_assert_eq!(slot_terisi.len(), JUMLAH_UI_DICARI);
    let jumlah_terpakai = slot_terisi.iter().filter(|s| s.is_some()).count();
    let mut iter = slot_terisi.into_iter();
    let mut ambil = move || iter.next().unwrap_or(None);
    UiLokal {
        panel: ambil(),
        button: ambil(),
        button_hover: ambil(),
        button_disabled: ambil(),
        hotbar: ambil(),
        hotbar_selection: ambil(),
        icon_coin: ambil(),
        icon_map: ambil(),
        icon_mission: ambil(),
        icon_avatar: ambil(),
        icon_business: ambil(),
        jumlah_terpakai,
        jumlah_dicari: JUMLAH_UI_DICARI,
        status: status_ui(jumlah_terpakai, JUMLAH_UI_DICARI, galat.len()),
        galat,
    }
}

/// Baca UI override dari akar `assets-lokal/` (folder yang berisi
/// `ui/`, `textures/`, atau `assets/`). Hanya berkas kandidat yang
/// dikenal yang dibaca; berkas terlalu besar dicatat sebagai galat
/// dan slotnya fallback, sama seperti berkas rusak.
#[cfg(not(target_arch = "wasm32"))]
pub fn baca_ui_lokal(akar: &Path) -> UiLokal {
    let mut berkas: HashMap<String, Vec<u8>> = HashMap::new();
    let mut galat_awal: Vec<String> = Vec::new();
    for slot in SLOT_UI {
        for kandidat in slot.kandidat {
            if berkas.contains_key(kandidat.jalur) {
                continue;
            }
            let jalur = akar.join(kandidat.jalur);
            let Ok(meta) = std::fs::metadata(&jalur) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            if meta.len() > MAKS_UKURAN_ENTRI as u64 {
                galat_awal.push(format!(
                    "{}: berkas {} byte terlalu besar; slot fallback ke kandidat/UI bawaan.",
                    kandidat.jalur,
                    meta.len()
                ));
                continue;
            }
            if let Ok(bytes) = std::fs::read(&jalur) {
                berkas.insert(kandidat.jalur.to_owned(), bytes);
            }
        }
    }
    let mut ui = susun_ui_lokal(&berkas);
    if !galat_awal.is_empty() {
        galat_awal.extend(ui.galat);
        ui.galat = galat_awal;
        ui.status = status_ui(ui.jumlah_terpakai, ui.jumlah_dicari, ui.galat.len());
    }
    ui
}

// --- Folder assets-lokal/ di samping EXE (Milestone 12) ---
//
// Prioritas lapisan asset (didokumentasikan di MENU + BACA-DULU):
//   1. folder `assets-lokal/` pengguna di samping EXE (tertinggi),
//   2. importer Minecraft/Horizon lokal yang dipilih pengguna,
//   3. asset bawaan orisinal Entrepreneur World.
// Folder dibaca otomatis saat game dibuka dan bisa dimuat ulang dari
// MENU tanpa build ulang / tanpa restart. Struktur yang diterima:
//   assets-lokal/block/<nama>.png
//   assets-lokal/textures/block/<nama>.png
//   assets-lokal/assets/minecraft/textures/block/<nama>.png
//   assets-lokal/<nama>.png
//   assets-lokal/skins/<skin>.png   (muncul di panel AVATAR)
//   assets-lokal/ui/<slot>.png      (UI override, lihat SLOT_UI)
//   assets-lokal/textures/gui/...   (sprite gui Minecraft pengguna)
//   assets-lokal/assets/minecraft/textures/gui/...
//   assets-lokal/manifest.txt       (opsional: `nama_tile = berkas.png`)
// Nama tekstur memakai nama umum Minecraft (grass_block_top.png,
// dirt.png, stone.png, oak_planks.png, ...) sesuai PETA_TILE. PNG
// 16/32/64/HD dan strip animasi (frame pertama) didukung png_ke_tile;
// berkas rusak hanya membuat tile itu fallback, tidak crash.

/// Hasil membaca folder `assets-lokal/`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default)]
pub struct FolderLokal {
    #[allow(dead_code)]
    pub ada_folder: bool,
    /// Tile override folder (None bila kosong/semua rusak).
    pub hasil: Option<HasilImpor>,
    /// (nama berkas, bytes PNG) skin di `assets-lokal/skins/`.
    pub skins: Vec<(String, Vec<u8>)>,
    /// UI override dari `assets-lokal/ui/` + struktur gui Minecraft
    /// pengguna (Milestone 13); slot kosong = UI bawaan.
    pub ui: UiLokal,
    /// Galat berkas rusak/ukuran salah (untuk status MENU).
    pub galat: Vec<String>,
    /// Status ringkas siap tampil.
    pub status: String,
}

/// Gabungkan dua lapisan tile: `atas` menimpa `dasar` per tile.
/// Dipakai untuk prioritas assets-lokal > importer > bawaan.
pub fn gabung_tiles(dasar: Option<HasilImpor>, atas: Option<HasilImpor>) -> Option<HasilImpor> {
    match (dasar, atas) {
        (None, atas) => atas,
        (dasar, None) => dasar,
        (Some(mut dasar), Some(atas)) => {
            for (tile, rgba) in atas.tiles {
                if let Some(slot) = dasar.tiles.iter_mut().find(|(t, _)| *t == tile) {
                    slot.1 = rgba;
                } else {
                    dasar.tiles.push((tile, rgba));
                }
            }
            dasar.tiles.sort_by_key(|(t, _)| *t);
            dasar.nama_tekstur.extend(atas.nama_tekstur);
            dasar.galat.extend(atas.galat);
            // Frame animasi lapisan atas menang bila ada; bila folder
            // hanya override sebagian tile tanpa air, animasi importer
            // tetap dipakai.
            if !atas.animasi_air.is_empty() {
                dasar.animasi_air = atas.animasi_air;
            }
            if !atas.animasi_air_flow.is_empty() {
                dasar.animasi_air_flow = atas.animasi_air_flow;
            }
            dasar.tile_gagal = PETA_TILE
                .iter()
                .map(|(t, _, _)| *t)
                .filter(|t| !dasar.tiles.iter().any(|(ada, _)| ada == t))
                .collect();
            // UI per slot: lapisan atas (folder) menang.
            macro_rules! gabung_slot {
                ($slot:ident) => {
                    if atas.ui.$slot.is_some() {
                        dasar.ui.$slot = atas.ui.$slot;
                    }
                };
            }
            gabung_slot!(panel);
            gabung_slot!(button);
            gabung_slot!(button_hover);
            gabung_slot!(button_disabled);
            gabung_slot!(hotbar);
            gabung_slot!(hotbar_selection);
            gabung_slot!(icon_coin);
            gabung_slot!(icon_map);
            gabung_slot!(icon_mission);
            gabung_slot!(icon_avatar);
            gabung_slot!(icon_business);
            dasar.ui.jumlah_terpakai = [
                &dasar.ui.panel,
                &dasar.ui.button,
                &dasar.ui.button_hover,
                &dasar.ui.button_disabled,
                &dasar.ui.hotbar,
                &dasar.ui.hotbar_selection,
                &dasar.ui.icon_coin,
                &dasar.ui.icon_map,
                &dasar.ui.icon_mission,
                &dasar.ui.icon_avatar,
                &dasar.ui.icon_business,
            ]
            .iter()
            .filter(|slot| slot.is_some())
            .count();
            dasar.ui.status = status_ui(
                dasar.ui.jumlah_terpakai,
                dasar.ui.jumlah_dicari,
                dasar.ui.galat.len(),
            );
            dasar.sumber = format!("{} + {}", atas.sumber, dasar.sumber);
            Some(dasar)
        }
    }
}

/// Baca folder `assets-lokal/` di samping EXE (folder_app).
#[cfg(not(target_arch = "wasm32"))]
pub fn baca_folder_lokal(folder_app: &Path) -> FolderLokal {
    let akar = folder_app.join("assets-lokal");
    if !akar.is_dir() {
        return FolderLokal {
            status:
                "Folder assets-lokal/ belum ada di samping EXE (paket menyertakan template-nya)."
                    .to_owned(),
            ..Default::default()
        };
    }
    let mut galat: Vec<String> = Vec::new();
    // 1) Manifest opsional: `nama_tile = jalur/relatif.png`.
    let mut png_per_nama: HashMap<String, Vec<u8>> = HashMap::new();
    if let Ok(isi) = std::fs::read_to_string(akar.join("manifest.txt")) {
        for baris in isi.lines() {
            let baris = baris.trim();
            if baris.is_empty() || baris.starts_with('#') {
                continue;
            }
            let Some((nama, berkas)) = baris.split_once('=') else {
                continue;
            };
            let nama = nama.trim().to_lowercase();
            let berkas = berkas.trim().trim_matches('"');
            if !nama_dicari().contains(&nama.as_str())
                || berkas.contains("..")
                || berkas.starts_with(['/', '\\'])
            {
                galat.push(format!("manifest.txt: baris '{baris}' diabaikan."));
                continue;
            }
            match std::fs::read(akar.join(berkas)) {
                Ok(bytes) if bytes.len() as u64 <= MAKS_UKURAN_ENTRI as u64 => {
                    png_per_nama.insert(nama, bytes);
                }
                _ => galat.push(format!("manifest.txt: {berkas} tidak terbaca.")),
            }
        }
    }
    // 2) Struktur folder standar, urut prioritas per nama tekstur.
    for relatif in [
        "block",
        "textures/block",
        "assets/minecraft/textures/block",
        "assets/minecraft/textures/blocks",
        ".",
    ] {
        let folder = if relatif == "." {
            akar.clone()
        } else {
            akar.join(relatif)
        };
        if !folder.is_dir() {
            continue;
        }
        for nama in nama_dicari() {
            if png_per_nama.contains_key(nama) {
                continue;
            }
            let berkas = folder.join(format!("{nama}.png"));
            if let Ok(bytes) = std::fs::read(&berkas) {
                if bytes.len() as u64 <= MAKS_UKURAN_ENTRI as u64 {
                    png_per_nama.insert(nama.to_owned(), bytes);
                } else {
                    galat.push(format!("{nama}.png terlalu besar, diabaikan."));
                }
            }
        }
    }
    let hasil = if png_per_nama.is_empty() {
        None
    } else {
        match susun_tile(&png_per_nama, "assets-lokal/".to_owned()) {
            Ok(mut h) => {
                galat.append(&mut h.galat);
                Some(h)
            }
            Err(e) => {
                galat.push(e);
                None
            }
        }
    };
    // 3) Skin PNG di assets-lokal/skins/.
    let mut skins: Vec<(String, Vec<u8>)> = Vec::new();
    if let Ok(isi) = std::fs::read_dir(akar.join("skins")) {
        let mut berkas: Vec<PathBuf> = isi
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
            .collect();
        berkas.sort();
        for jalur in berkas.into_iter().take(64) {
            if let Ok(bytes) = std::fs::read(&jalur) {
                if bytes.len() <= 4 * 1024 * 1024 {
                    skins.push((nama_tampil(&jalur), bytes));
                } else {
                    galat.push(format!(
                        "skins/{} terlalu besar, diabaikan.",
                        nama_tampil(&jalur)
                    ));
                }
            }
        }
    }
    // 4) UI override (ui/ > textures/gui > assets/minecraft/textures/gui).
    let ui = baca_ui_lokal(&akar);
    galat.extend(ui.galat.iter().cloned());
    let mut hasil = hasil;
    match &mut hasil {
        Some(h) => h.ui = ui.clone(),
        None if ui.jumlah_terpakai > 0 => {
            hasil = Some(HasilImpor {
                sumber: "assets-lokal/".to_owned(),
                total_dicari: PETA_TILE.len(),
                tile_gagal: PETA_TILE.iter().map(|(t, _, _)| *t).collect(),
                ui: ui.clone(),
                ..Default::default()
            });
        }
        None => {}
    }
    let jumlah_tile = hasil.as_ref().map(|h| h.jumlah()).unwrap_or(0);
    let fallback = hasil
        .as_ref()
        .map(|h| h.tile_gagal.len())
        .unwrap_or(PETA_TILE.len());
    let status = format!(
        "assets-lokal/: {jumlah_tile} tile override aktif, {fallback} tile fallback ke lapisan bawah, {} skin folder, UI {}/{} override{}.",
        skins.len(),
        ui.jumlah_terpakai,
        ui.jumlah_dicari,
        if galat.is_empty() {
            String::new()
        } else {
            format!("; {} berkas bermasalah (lihat pesan)", galat.len())
        }
    );
    FolderLokal {
        ada_folder: true,
        hasil,
        skins,
        ui,
        galat,
        status,
    }
}

/// Kandidat jalur deteksi otomatis, urut prioritas: env
/// `EW_MINECRAFT_JAR`/`EW_MINECRAFT_DIR`, berkas petunjuk
/// `minecraft-lokal.txt` di samping game, jar/pack di samping game,
/// lalu instalasi umum: `.minecraft` standar, folder `horizon`
/// (Horizon menyimpan instance/aset di %APPDATA%\\horizon), dan
/// folder instance launcher umum (Modrinth, Prism, MultiMC,
/// ATLauncher, CurseForge). Semua hanya dibaca di perangkat pengguna.
#[cfg(not(target_arch = "wasm32"))]
pub fn kandidat_deteksi(folder_app: &Path) -> Vec<PathBuf> {
    let mut hasil: Vec<PathBuf> = Vec::new();
    let mut tambah = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !hasil.contains(&p) {
            hasil.push(p);
        }
    };
    for var in ["EW_MINECRAFT_JAR", "EW_MINECRAFT_DIR"] {
        if let Ok(nilai) = std::env::var(var) {
            if !nilai.trim().is_empty() {
                tambah(PathBuf::from(nilai.trim()));
            }
        }
    }
    if let Ok(isi) = std::fs::read_to_string(folder_app.join("minecraft-lokal.txt")) {
        for baris in isi.lines() {
            let baris = baris.trim().trim_matches('"');
            if !baris.is_empty() && !baris.starts_with('#') {
                tambah(PathBuf::from(baris));
                break;
            }
        }
    }
    for nama in [
        "minecraft.jar",
        "asset-lokal.zip",
        "asset-lokal.jar",
        "minecraft-assets.zip",
        "minecraft-assets-26.4.1.zip",
    ] {
        tambah(folder_app.join(nama));
    }
    // Folder asset pack yang BISA DIEDIT pengguna (juga dibaca sebagai
    // lapisan di atas zip): cukup salin pack ke samping EXE, ubah
    // teksturnya, lalu MUAT ULANG ASSET LOKAL. Semua subfolder pack
    // (textures, models, blockstates, font, lang, sounds, ...) boleh
    // ada; engine hanya memakai `textures/block`.
    for nama in [
        "minecraft-assets-26.4.1",
        "minecraft-assets",
        "asset-pack",
        "assets-minecraft",
    ] {
        tambah(folder_app.join(nama));
    }
    // Windows: %APPDATA% adalah rumah .minecraft DAN horizon.
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(basis) = std::env::var(var) {
            let basis = PathBuf::from(basis);
            tambah(basis.join(".minecraft"));
            tambah(basis.join("horizon"));
            // Data launcher Horizon: minecraft/ unduhan resmi +
            // versions/*/.local/.../assets hasil prepare (dijelajahi).
            tambah(basis.join("horizon-launcher"));
            tambah(basis.join("com.modrinth.theseus"));
            tambah(basis.join("gdlauncher_carbon"));
            tambah(basis.join("ModrinthApp").join("profiles"));
            tambah(basis.join("PrismLauncher").join("instances"));
            tambah(basis.join("MultiMC").join("instances"));
            tambah(basis.join("ATLauncher").join("instances"));
            tambah(basis.join("gdlauncher_next").join("instances"));
        }
    }
    if let Ok(profil) = std::env::var("USERPROFILE") {
        let profil = PathBuf::from(profil);
        let roaming = profil.join("AppData").join("Roaming");
        tambah(roaming.join(".minecraft"));
        tambah(roaming.join("horizon"));
        tambah(roaming.join("horizon-launcher"));
        tambah(
            profil
                .join("curseforge")
                .join("minecraft")
                .join("Instances"),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        tambah(home.join(".minecraft"));
        tambah(home.join(".local").join("share").join("horizon"));
        tambah(
            home.join(".local")
                .join("share")
                .join("PrismLauncher")
                .join("instances"),
        );
        tambah(
            home.join(".local")
                .join("share")
                .join("multimc")
                .join("instances"),
        );
        tambah(
            home.join("Library")
                .join("Application Support")
                .join("minecraft"),
        );
        tambah(
            home.join("Library")
                .join("Application Support")
                .join("horizon"),
        );
    }
    hasil
}

/// Satu sumber asset lokal yang terdeteksi ada di perangkat pengguna.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct SumberTerdeteksi {
    /// Label ramah untuk UI, mis. "Minecraft Java (.minecraft)".
    pub label: String,
    #[allow(dead_code)]
    pub jalur: PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
fn label_sumber(jalur: &Path) -> String {
    let normal = jalur.to_string_lossy().replace('\\', "/").to_lowercase();
    if normal.contains("horizon-launcher") {
        "Horizon Launcher (data unduhan)".to_owned()
    } else if normal.contains("/horizon") || normal.ends_with("horizon") {
        "Horizon (folder horizon)".to_owned()
    } else if normal.contains(".minecraft") {
        "Minecraft Java (.minecraft)".to_owned()
    } else if normal.contains("modrinth") {
        "Modrinth (profiles)".to_owned()
    } else if normal.contains("prismlauncher") {
        "Prism Launcher (instances)".to_owned()
    } else if normal.contains("multimc") {
        "MultiMC (instances)".to_owned()
    } else if normal.contains("atlauncher") {
        "ATLauncher (instances)".to_owned()
    } else if normal.contains("curseforge") {
        "CurseForge (Instances)".to_owned()
    } else {
        nama_tampil(jalur)
    }
}

/// Sumber yang benar-benar ada (untuk prompt pertama buka & menu
/// ASSET). Hanya memeriksa keberadaan jalur, belum membaca tekstur.
#[cfg(not(target_arch = "wasm32"))]
pub fn deteksi_sumber(folder_app: &Path) -> Vec<SumberTerdeteksi> {
    kandidat_deteksi(folder_app)
        .into_iter()
        .filter(|p| p.exists())
        .map(|jalur| SumberTerdeteksi {
            label: label_sumber(&jalur),
            jalur,
        })
        .collect()
}

/// Daftar folder yang dicari deteksi (untuk pesan error yang bisa
/// ditindaklanjuti pengguna bila tidak ada yang ditemukan).
#[cfg(not(target_arch = "wasm32"))]
pub fn daftar_folder_dicari(folder_app: &Path) -> Vec<String> {
    kandidat_deteksi(folder_app)
        .into_iter()
        .skip(3) // env/txt/samping game tidak perlu ditampilkan
        .take(8)
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// Jalur cache lokal di samping berkas simpanan game.
#[cfg(not(target_arch = "wasm32"))]
pub fn jalur_cache(folder_app: &Path) -> PathBuf {
    folder_app.join("entrepreneur-world-asset-cache.bin")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn simpan_cache(folder_app: &Path, hasil: &HasilImpor) {
    // Cache hanya lokal di perangkat pengguna; gagal menulis tidak fatal.
    let _ = std::fs::write(jalur_cache(folder_app), cache_ke_bytes(hasil));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn hapus_cache(folder_app: &Path) {
    let _ = std::fs::remove_file(jalur_cache(folder_app));
}

/// Impor otomatis native: coba kandidat deteksi berurutan; bila semua
/// gagal, pakai cache lokal terakhir; bila itu pun tidak ada, kembalikan
/// galat yang menjelaskan cara memilih berkas sendiri.
#[cfg(not(target_arch = "wasm32"))]
pub fn impor_otomatis(folder_app: &Path) -> Result<HasilImpor, String> {
    let mut galat = Vec::new();
    let mut terpilih: Option<HasilImpor> = None;
    for kandidat in kandidat_deteksi(folder_app) {
        if !kandidat.exists() {
            continue;
        }
        // Folder asset pack yang BISA DIEDIT diproses sebagai lapisan
        // tambahan (menambal tile yang belum ada), bukan pengganti.
        // Dengan begitu pack parsial (mis. hanya textures/block hasil
        // suntingan pengguna) tetap memakai tile lain dari zip penuh.
        if kandidat.is_dir() {
            match impor_dari_jalur(&kandidat) {
                Ok(sebagian) => {
                    terpilih = gabung_tiles(terpilih, Some(sebagian));
                }
                Err(e) => galat.push(e),
            }
            continue;
        }
        if terpilih.as_ref().is_some_and(|h| h.jumlah() >= 60) {
            continue;
        }
        match impor_dari_jalur(&kandidat) {
            Ok(hasil) => {
                terpilih = gabung_tiles(terpilih, Some(hasil));
            }
            Err(e) => galat.push(e),
        }
    }
    if let Some(hasil) = terpilih {
        simpan_cache(folder_app, &hasil);
        return Ok(hasil);
    }
    if let Ok(data) = std::fs::read(jalur_cache(folder_app)) {
        if let Ok(hasil) = cache_dari_bytes(&data) {
            return Ok(hasil);
        }
    }
    Err(if galat.is_empty() {
        format!(
            "Minecraft/Horizon tidak ditemukan. Folder yang dicari: {}. \
             Tekan PILIH ASSET LOKAL dan pilih berkas .jar di \
             .minecraft\\versions\\<versi>\\ atau folder .minecraft/horizon-mu.",
            daftar_folder_dicari(folder_app).join("; ")
        )
    } else {
        galat.join(" ")
    })
}

/// Dialog pilih berkas native. `Ok(None)` = pengguna membatalkan,
/// `Err` = dialog tidak tersedia di platform ini (UI menjelaskan
/// alternatif deteksi otomatis / minecraft-lokal.txt).
#[cfg(not(target_arch = "wasm32"))]
pub fn pilih_berkas_dialog() -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        dialog_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        dialog_unix()
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "windows")))]
fn dialog_unix() -> Result<Option<PathBuf>, String> {
    // Linux/macOS dev: zenity bila terpasang; selain itu jujur tidak bisa.
    let keluaran = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Pilih jar Minecraft / asset pack milikmu",
            "--file-filter=Jar/Zip | *.jar *.zip",
        ])
        .output();
    match keluaran {
        Ok(o) if o.status.success() => {
            let jalur = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            Ok(if jalur.is_empty() {
                None
            } else {
                Some(PathBuf::from(jalur))
            })
        }
        Ok(_) => Ok(None), // dibatalkan pengguna
        Err(_) => Err(
            "Dialog pilih berkas tidak tersedia di perangkat ini. Tulis jalur \
             jar/folder Minecraft-mu di minecraft-lokal.txt di samping game, \
             lalu tekan PILIH ASSET LOKAL lagi."
                .to_owned(),
        ),
    }
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn dialog_windows() -> Result<Option<PathBuf>, String> {
    // GetOpenFileNameW (comdlg32) langsung via FFI agar EXE tetap satu
    // berkas tanpa dependensi dialog tambahan.
    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut std::ffi::c_void,
        h_instance: *mut std::ffi::c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *mut std::ffi::c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut std::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }
    fn lebar(teks: &str) -> Vec<u16> {
        teks.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let filter =
        lebar("Jar Minecraft / asset pack (*.jar;*.zip)\0*.jar;*.zip\0Semua berkas (*.*)\0*.*\0");
    let judul = lebar("Pilih jar Minecraft / asset pack milikmu (hanya dibaca lokal)");
    let mut buffer = vec![0u16; 32_768];
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: buffer.as_mut_ptr(),
        n_max_file: buffer.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: judul.as_ptr(),
        // OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR
        flags: 0x0000_0800 | 0x0000_1000 | 0x0000_0008,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null_mut(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    // SAFETY: struktur diinisialisasi penuh, buffer hidup selama panggilan,
    // filter/judul NUL-terminated UTF-16.
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Ok(None); // dibatalkan pengguna
    }
    let panjang = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    let jalur = String::from_utf16_lossy(&buffer[..panjang]);
    Ok(if jalur.is_empty() {
        None
    } else {
        Some(PathBuf::from(jalur))
    })
}

#[cfg(test)]
mod uji {
    use super::*;
    use std::io::Write;

    /// PNG dummy orisinal buatan test (warna polos/gradasi sendiri,
    /// BUKAN asset Mojang): RGBA 8-bit, zlib via flate2.
    fn png_dummy(lebar: u32, tinggi: u32, warna: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        fn chunk(tipe: &[u8; 4], isi: &[u8], keluar: &mut Vec<u8>) {
            keluar.extend_from_slice(&(isi.len() as u32).to_be_bytes());
            keluar.extend_from_slice(tipe);
            keluar.extend_from_slice(isi);
            let mut crc_data = tipe.to_vec();
            crc_data.extend_from_slice(isi);
            keluar.extend_from_slice(&crc32(&crc_data).to_be_bytes());
        }
        let mut mentah = Vec::new();
        for y in 0..tinggi {
            mentah.push(0u8); // filter None
            for x in 0..lebar {
                mentah.extend_from_slice(&warna(x, y));
            }
        }
        let mut kompresor =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        kompresor.write_all(&mentah).unwrap();
        let idat = kompresor.finish().unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&lebar.to_be_bytes());
        ihdr.extend_from_slice(&tinggi.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
        chunk(b"IHDR", &ihdr, &mut png);
        chunk(b"IDAT", &idat, &mut png);
        chunk(b"IEND", &[], &mut png);
        png
    }

    fn png_polos(rgba: [u8; 4]) -> Vec<u8> {
        png_dummy(16, 16, |_, _| rgba)
    }

    /// Jar/zip fixture buatan sendiri (stored + deflate), isi dummy.
    fn buat_zip(entri: &[(&str, Vec<u8>, bool)]) -> Vec<u8> {
        let mut lokal = Vec::new();
        let mut pusat = Vec::new();
        for (nama, isi, deflate) in entri {
            let (metode, kompres): (u16, Vec<u8>) = if *deflate {
                let mut k =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                k.write_all(isi).unwrap();
                (8, k.finish().unwrap())
            } else {
                (0, isi.clone())
            };
            let offset = lokal.len() as u32;
            let crc = crc32(isi);
            lokal.extend_from_slice(b"PK\x03\x04");
            lokal.extend_from_slice(&20u16.to_le_bytes());
            lokal.extend_from_slice(&0u16.to_le_bytes());
            lokal.extend_from_slice(&metode.to_le_bytes());
            lokal.extend_from_slice(&[0; 4]); // waktu/tanggal
            lokal.extend_from_slice(&crc.to_le_bytes());
            lokal.extend_from_slice(&(kompres.len() as u32).to_le_bytes());
            lokal.extend_from_slice(&(isi.len() as u32).to_le_bytes());
            lokal.extend_from_slice(&(nama.len() as u16).to_le_bytes());
            lokal.extend_from_slice(&0u16.to_le_bytes());
            lokal.extend_from_slice(nama.as_bytes());
            lokal.extend_from_slice(&kompres);

            pusat.extend_from_slice(b"PK\x01\x02");
            pusat.extend_from_slice(&20u16.to_le_bytes()); // versi pembuat
            pusat.extend_from_slice(&20u16.to_le_bytes()); // versi perlu
            pusat.extend_from_slice(&0u16.to_le_bytes()); // flag
            pusat.extend_from_slice(&metode.to_le_bytes());
            pusat.extend_from_slice(&[0; 4]); // waktu/tanggal
            pusat.extend_from_slice(&crc.to_le_bytes());
            pusat.extend_from_slice(&(kompres.len() as u32).to_le_bytes());
            pusat.extend_from_slice(&(isi.len() as u32).to_le_bytes());
            pusat.extend_from_slice(&(nama.len() as u16).to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes()); // extra
            pusat.extend_from_slice(&0u16.to_le_bytes()); // komentar
            pusat.extend_from_slice(&0u16.to_le_bytes()); // disk
            pusat.extend_from_slice(&0u16.to_le_bytes()); // atribut internal
            pusat.extend_from_slice(&0u32.to_le_bytes()); // atribut eksternal
            pusat.extend_from_slice(&offset.to_le_bytes());
            pusat.extend_from_slice(nama.as_bytes());
        }
        let offset_cd = lokal.len() as u32;
        let mut zip = lokal;
        zip.extend_from_slice(&pusat);
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&(entri.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(entri.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(pusat.len() as u32).to_le_bytes());
        zip.extend_from_slice(&offset_cd.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    #[test]
    fn blok_padat_opaque_daun_tetap_cutout() {
        // Keluhan pengguna: "rumputnya itu seperti tembus pandang".
        // Tekstur padat yang membawa piksel setengah transparan (sisa
        // anti-alias pack/HD) tidak boleh membuat blok diblend.
        let jar = buat_zip(&[
            // Rumput atas: seluruhnya alpha 90 (hampir tembus).
            (
                "assets/minecraft/textures/block/grass_block_top.png",
                png_polos([200, 200, 200, 90]),
                true,
            ),
            // Sisi rumput: sebagian tembus.
            (
                "assets/minecraft/textures/block/grass_block_side.png",
                png_dummy(16, 16, |_, y| {
                    if y < 8 {
                        [120, 160, 80, 70]
                    } else {
                        [130, 95, 65, 0]
                    }
                }),
                false,
            ),
            // Daun: cutout harus tetap dipertahankan.
            (
                "assets/minecraft/textures/block/oak_leaves.png",
                png_dummy(16, 16, |x, _| {
                    if x < 8 {
                        [60, 140, 40, 255]
                    } else {
                        [60, 140, 40, 0]
                    }
                }),
                true,
            ),
        ]);
        let hasil = impor_dari_zip(&jar, "fixture-alpha.jar").unwrap();
        for indeks in [0usize, 1, 32, 33] {
            let Some(px) = tile(&hasil, indeks) else {
                continue;
            };
            assert!(
                px.as_chunks::<4>().0.iter().all(|c| c[3] == 255),
                "blok padat tile {indeks} harus opaque penuh"
            );
        }
        let daun = tile(&hasil, 7).expect("daun terpetakan");
        let alpha: Vec<u8> = daun.as_chunks::<4>().0.iter().map(|c| c[3]).collect();
        assert!(alpha.contains(&0), "daun harus punya lubang cutout");
        assert!(alpha.contains(&255), "daun padat harus opaque");
        assert!(
            alpha.iter().all(|a| *a == 0 || *a == 255),
            "daun tidak boleh setengah transparan"
        );
    }
    fn tile(hasil: &HasilImpor, indeks: usize) -> Option<&[u8]> {
        hasil
            .tiles
            .iter()
            .find(|(t, _)| *t == indeks)
            .map(|(_, rgba)| rgba.as_slice())
    }

    #[test]
    fn impor_jar_fixture_mapping_tint_animasi_overlay() {
        let jar = buat_zip(&[
            // Rumput atas abu-abu (seperti tekstur bertint) -> harus hijau.
            (
                "assets/minecraft/textures/block/grass_block_top.png",
                png_polos([200, 200, 200, 255]),
                true,
            ),
            (
                "assets/minecraft/textures/block/grass_block_side.png",
                png_polos([120, 80, 50, 255]),
                false,
            ),
            (
                "assets/minecraft/textures/block/grass_block_side_overlay.png",
                png_dummy(16, 16, |_, y| {
                    if y < 4 {
                        [200, 200, 200, 255]
                    } else {
                        [0, 0, 0, 0]
                    }
                }),
                true,
            ),
            (
                "assets/minecraft/textures/block/dirt.png",
                png_polos([10, 20, 30, 255]),
                true,
            ),
            // Air animasi 16x64: frame pertama biru, sisanya merah.
            (
                "assets/minecraft/textures/block/water_still.png",
                png_dummy(16, 64, |_, y| {
                    if y < 16 {
                        [0, 0, 255, 255]
                    } else {
                        [255, 0, 0, 255]
                    }
                }),
                true,
            ),
            // Entri tak relevan & jalur berbahaya harus diabaikan.
            (
                "assets/minecraft/textures/entity/creeper.png",
                png_polos([1, 2, 3, 255]),
                false,
            ),
            ("../../dirt.png", png_polos([99, 99, 99, 255]), false),
            (
                "META-INF/MANIFEST.MF",
                b"Manifest-Version: 1.0\n".to_vec(),
                false,
            ),
        ]);
        let hasil = impor_dari_zip(&jar, "fixture.jar").unwrap();
        assert_eq!(hasil.sumber, "fixture.jar");
        // Tile dasar 0,1,2,13 + varian M10 32,33 (rumput) & 63 (tanah).
        assert_eq!(hasil.jumlah(), 7, "{:?}", hasil.nama_tekstur);
        assert_eq!(hasil.total_dicari, PETA_TILE.len());
        assert!(hasil.tile_gagal.contains(&3));
        assert!(!hasil.tile_gagal.contains(&0));
        let rumput = tile(&hasil, 0).unwrap();
        assert!(
            rumput[1] > rumput[0] && rumput[1] > rumput[2],
            "tint rumput hijau"
        );
        let sisi = tile(&hasil, 1).unwrap();
        // Baris atas tertutup overlay bertint hijau, bawah tetap tanah.
        assert!(sisi[1] > sisi[0], "overlay sisi rumput hijau di atas");
        let bawah = (31 * TILE_PX) * 4;
        assert_eq!(&sisi[bawah..bawah + 3], &[120, 80, 50]);
        assert_eq!(&tile(&hasil, 2).unwrap()[..4], &[10, 20, 30, 255]);
        let air = tile(&hasil, 13).unwrap();
        // Biru murni ditint air plains #3F76E4: (0,0,255)->(0,0,227).
        assert_eq!(&air[..3], &[0, 0, 227], "frame pertama animasi air");
        assert!((180..=220).contains(&air[3]), "alpha air {}", air[3]);
        assert_eq!(hasil.animasi_air.len(), 4, "strip 16x64 = 4 frame");
        assert_eq!(&hasil.animasi_air[0][..], air, "tile 13 = frame pertama");
        // Frame kedua merah ditint: (255,0,0)->(64,0,0).
        assert_eq!(&hasil.animasi_air[1][..3], &[64, 0, 0]);
        assert!(hasil.animasi_air_flow.is_empty());
        assert!(tile(&hasil, 24).is_none(), "layar selalu bawaan orisinal");
    }

    #[test]
    fn nama_lama_dan_pack_akar_diterima() {
        let pack = buat_zip(&[
            ("grass_top.png", png_polos([180, 180, 180, 255]), false),
            (
                "textures/block/log_oak.png",
                png_polos([90, 70, 40, 255]),
                true,
            ),
        ]);
        let hasil = impor_dari_zip(&pack, "pack.zip").unwrap();
        assert!(tile(&hasil, 0).is_some());
        assert_eq!(&tile(&hasil, 5).unwrap()[..3], &[90, 70, 40]);
    }

    #[test]
    fn galat_jelas_dan_fallback() {
        assert!(impor_dari_zip(b"bukan zip", "x.jar").is_err());
        assert!(impor_dari_zip(&[], "x.jar").is_err());
        let kosong = buat_zip(&[("readme.txt", b"halo".to_vec(), false)]);
        let galat = impor_dari_zip(&kosong, "x.zip").unwrap_err();
        assert!(galat.contains("Tidak ada tekstur blok"), "{galat}");
        // PNG rusak pada tekstur yang dicari -> galat, bukan panik.
        let rusak = buat_zip(&[(
            "assets/minecraft/textures/block/stone.png",
            b"bukan png".to_vec(),
            false,
        )]);
        assert!(impor_dari_zip(&rusak, "x.jar").is_err());
        // Zip terpotong.
        let jar = buat_zip(&[("dirt.png", png_polos([1, 1, 1, 255]), true)]);
        assert!(impor_dari_zip(&jar[..jar.len() / 2], "x.jar").is_err());
    }

    #[test]
    fn cache_roundtrip_dan_rusak_terdeteksi() {
        let jar = buat_zip(&[
            ("dirt.png", png_polos([7, 8, 9, 255]), true),
            (
                "water_still.png",
                png_dummy(16, 32, |_, y| {
                    if y < 16 {
                        [200, 200, 200, 255]
                    } else {
                        [100, 100, 100, 255]
                    }
                }),
                true,
            ),
        ]);
        let hasil = impor_dari_zip(&jar, "fixture.jar").unwrap();
        assert_eq!(hasil.animasi_air.len(), 2);
        let bytes = cache_ke_bytes(&hasil);
        assert_eq!(&bytes[..8], b"EWASSET2");
        let kembali = cache_dari_bytes(&bytes).unwrap();
        assert_eq!(kembali.tiles, hasil.tiles);
        assert_eq!(
            kembali.animasi_air, hasil.animasi_air,
            "frame ikut cache v2"
        );
        assert!(kembali.sumber.contains("cache lokal"));
        // Cache format lama EWASSET1 (tanpa frame) tetap terbaca.
        let mut lama = b"EWASSET1".to_vec();
        lama.extend_from_slice(&1u32.to_le_bytes());
        lama.push(2u8);
        lama.extend_from_slice(&((TILE_PX * TILE_PX * 4) as u32).to_le_bytes());
        lama.extend_from_slice(&vec![9u8; TILE_PX * TILE_PX * 4]);
        lama.extend_from_slice(&("lama.jar".len() as u32).to_le_bytes());
        lama.extend_from_slice(b"lama.jar");
        let crc = crc32(&lama);
        lama.extend_from_slice(&crc.to_le_bytes());
        let dari_lama = cache_dari_bytes(&lama).unwrap();
        assert_eq!(dari_lama.jumlah(), 1);
        assert!(dari_lama.animasi_air.is_empty());
        assert!(dari_lama.sumber.contains("lama.jar"));
        let mut rusak = bytes.clone();
        rusak[20] ^= 0xFF;
        assert!(cache_dari_bytes(&rusak).is_err());
        assert!(cache_dari_bytes(b"pendek").is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn impor_folder_assets_dan_dot_minecraft() {
        let dasar = std::env::temp_dir().join(format!(
            "ew-asset-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let block = dasar.join("pack/assets/minecraft/textures/block");
        std::fs::create_dir_all(&block).unwrap();
        std::fs::write(block.join("stone.png"), png_polos([50, 50, 55, 255])).unwrap();
        std::fs::write(block.join("sand.png"), png_polos([220, 200, 150, 255])).unwrap();
        let hasil = impor_dari_jalur(&dasar.join("pack")).unwrap();
        assert_eq!(hasil.jumlah(), 2);
        assert_eq!(&tile(&hasil, 3).unwrap()[..3], &[50, 50, 55]);

        // Struktur .minecraft/versions/<versi>/<versi>.jar
        let versi = dasar.join(".minecraft/versions/1.21-fixture");
        std::fs::create_dir_all(&versi).unwrap();
        let jar = buat_zip(&[(
            "assets/minecraft/textures/block/gravel.png",
            png_polos([100, 95, 90, 255]),
            true,
        )]);
        std::fs::write(versi.join("1.21-fixture.jar"), &jar).unwrap();
        let hasil = impor_dari_jalur(&dasar.join(".minecraft")).unwrap();
        assert_eq!(hasil.sumber, "1.21-fixture.jar");
        assert!(tile(&hasil, 30).is_some());

        // Cache di folder app + impor_otomatis jatuh ke cache bila
        // tidak ada instalasi terdeteksi di folder fixture ini.
        // (Env deteksi mesin dev bisa saja menunjuk instalasi nyata;
        // karena itu hanya uji simpan/muat cache di sini.)
        simpan_cache(&dasar, &hasil);
        let data = std::fs::read(jalur_cache(&dasar)).unwrap();
        assert_eq!(cache_dari_bytes(&data).unwrap().tiles, hasil.tiles);
        hapus_cache(&dasar);
        assert!(!jalur_cache(&dasar).exists());

        assert!(impor_dari_jalur(&dasar.join("tidak-ada")).is_err());
        let _ = std::fs::remove_dir_all(&dasar);
    }
    #[test]
    fn mapping_mencakup_semua_tile_terlihat() {
        // Semua tile terlihat terpetakan kecuali 24 (layar grafik
        // usaha, sengaja orisinal) dan 65..=71 cadangan atlas.
        // Tile 64 = pintu atas (oak_door_top).
        for tile in 0..JUMLAH_TILE {
            let ada = PETA_TILE.iter().any(|(t, _, _)| *t == tile);
            assert_eq!(ada, tile != 24 && !(65..=71).contains(&tile), "tile {tile}");
        }
        assert_eq!(PETA_TILE.len(), 64);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn deteksi_dan_impor_struktur_horizon_fixture() {
        // Fixture meniru struktur folder Horizon/launcher (instance
        // bersarang + jar mod kecil pengganggu), isi PNG dummy orisinal.
        let dasar = std::env::temp_dir().join(format!(
            "ew-horizon-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let horizon = dasar.join("horizon");
        let versi = horizon.join("instances/utama/versions/1.21-fixture");
        std::fs::create_dir_all(&versi).unwrap();
        std::fs::create_dir_all(horizon.join("saves/dunia/region")).unwrap();
        // Jar "Minecraft" fixture: banyak tekstur dummy.
        let mut entri: Vec<(&str, Vec<u8>, bool)> = Vec::new();
        let nama: Vec<String> = [
            "grass_block_top",
            "dirt",
            "stone",
            "oak_planks",
            "glass",
            "stone_bricks",
            "barrel_side",
            "oak_door_bottom",
            "red_wool",
            "hay_block_side",
            "sandstone",
            "coarse_dirt",
        ]
        .iter()
        .map(|n| format!("assets/minecraft/textures/block/{n}.png"))
        .collect();
        for n in &nama {
            entri.push((n.as_str(), png_polos([80, 90, 70, 255]), true));
        }
        std::fs::write(versi.join("1.21-fixture.jar"), buat_zip(&entri)).unwrap();
        // Jar mod kecil di folder horizon: hanya 1 tekstur, tidak boleh menang.
        let mod_jar = buat_zip(&[(
            "assets/minecraft/textures/block/stone.png",
            png_polos([1, 1, 1, 255]),
            true,
        )]);
        std::fs::write(horizon.join("mod-kecil.jar"), &mod_jar).unwrap();

        let hasil = impor_dari_jalur(&horizon).unwrap();
        assert_eq!(hasil.sumber, "1.21-fixture.jar");
        assert!(
            hasil.jumlah() >= 12,
            "tile dari jar versi, bukan mod: {}",
            hasil.jumlah()
        );
        assert!(tile(&hasil, 39).is_some(), "stone_bricks terpetakan");
        assert!(tile(&hasil, 44).is_some(), "pintu terpetakan");
        assert!(tile(&hasil, 57).is_some(), "jerami terpetakan");

        // Deteksi: folder horizon di samping app terdaftar berlabel.
        let app = dasar.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(
            app.join("minecraft-lokal.txt"),
            horizon.to_string_lossy().as_ref(),
        )
        .unwrap();
        let terdeteksi = deteksi_sumber(&app);
        assert!(
            terdeteksi.iter().any(|s| s.label.contains("Horizon")),
            "{terdeteksi:?}"
        );
        let _ = std::fs::remove_dir_all(&dasar);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn impor_horizon_cache_mod_content_dalam() {
        // Horizon versi baru menyimpan hasil prepare di
        // `.horizon-cache/mod-content/<hash>/assets/minecraft/textures/block`
        // (kedalaman 7). Impor dari folder horizon harus tetap menemukannya.
        let dasar = std::env::temp_dir().join(format!(
            "ew-horizon-cache-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let horizon = dasar.join("horizon");
        let block = horizon
            .join(".horizon-cache/mod-content/b2964c3563f75ac6/assets/minecraft/textures/block");
        std::fs::create_dir_all(&block).unwrap();
        // Folder lain yang biasa ada di horizon (tidak berisi tekstur).
        std::fs::create_dir_all(horizon.join("saves/dunia/region")).unwrap();
        std::fs::create_dir_all(horizon.join("assets/skins/57")).unwrap();
        let nama = [
            "grass_block_top",
            "dirt",
            "stone",
            "oak_planks",
            "glass",
            "stone_bricks",
            "barrel_side",
            "oak_door_bottom",
            "red_wool",
            "hay_block_side",
            "sandstone",
            "coarse_dirt",
        ];
        for n in nama {
            std::fs::write(block.join(format!("{n}.png")), png_polos([80, 90, 70, 255])).unwrap();
        }
        let hasil = impor_dari_jalur(&horizon).unwrap();
        assert!(
            hasil.jumlah() >= 12,
            "tile dari folder block Horizon: {} ({})",
            hasil.jumlah(),
            hasil.sumber
        );
        assert!(tile(&hasil, 0).is_some(), "grass_block_top terpetakan");
        assert!(tile(&hasil, 39).is_some(), "stone_bricks terpetakan");
        assert!(tile(&hasil, 44).is_some(), "pintu terpetakan");
        assert!(tile(&hasil, 57).is_some(), "jerami terpetakan");
        let _ = std::fs::remove_dir_all(&dasar);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn folder_assets_lokal_override_rusak_skin_dan_reload() {
        // Fixture PNG orisinal: override sebagian, struktur minecraft,
        // manifest, berkas rusak, skin folder, lalu reload setelah
        // berkas diganti (tanpa build ulang).
        let dasar = std::env::temp_dir().join(format!(
            "ew-assets-lokal-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let akar = dasar.join("assets-lokal");
        std::fs::create_dir_all(akar.join("block")).unwrap();
        std::fs::create_dir_all(akar.join("assets/minecraft/textures/block")).unwrap();
        std::fs::create_dir_all(akar.join("skins")).unwrap();
        // block/ menang atas struktur minecraft untuk nama yang sama.
        std::fs::write(akar.join("block/stone.png"), png_polos([255, 0, 255, 255])).unwrap();
        std::fs::write(
            akar.join("assets/minecraft/textures/block/stone.png"),
            png_polos([10, 10, 10, 255]),
        )
        .unwrap();
        std::fs::write(
            akar.join("assets/minecraft/textures/block/dirt.png"),
            png_polos([0, 255, 255, 255]),
        )
        .unwrap();
        // Manifest menunjuk berkas bernama bebas.
        std::fs::write(akar.join("papan-saya.png"), png_polos([255, 255, 0, 255])).unwrap();
        std::fs::write(
            akar.join("manifest.txt"),
            "# contoh\noak_planks = papan-saya.png\nbaris-rusak-tanpa-sama\n",
        )
        .unwrap();
        // Berkas rusak: tile fallback + galat jelas, tidak crash.
        std::fs::write(akar.join("block/grass_block_top.png"), b"bukan png").unwrap();
        std::fs::write(akar.join("skins/skin-saya.png"), png_polos([1, 2, 3, 255])).unwrap();

        let folder = baca_folder_lokal(&dasar);
        assert!(folder.ada_folder);
        let hasil = folder.hasil.clone().expect("override folder terbaca");
        assert_eq!(
            &tile(&hasil, 3).unwrap()[0..3],
            &[255, 0, 255],
            "block/ menang"
        );
        assert_eq!(
            &tile(&hasil, 2).unwrap()[0..3],
            &[0, 255, 255],
            "struktur minecraft"
        );
        assert_eq!(&tile(&hasil, 8).unwrap()[0..3], &[255, 255, 0], "manifest");
        assert!(tile(&hasil, 0).is_none(), "grass rusak -> fallback");
        assert!(
            folder.galat.iter().any(|g| g.contains("grass_block_top")),
            "galat jelas: {:?}",
            folder.galat
        );
        assert_eq!(folder.skins.len(), 1);
        assert_eq!(folder.skins[0].0, "skin-saya.png");
        assert!(folder.status.contains("tile override"), "{}", folder.status);

        // Prioritas gabungan: folder menimpa importer per tile.
        let importer = susun_tile(
            &HashMap::from([
                ("stone".to_owned(), png_polos([9, 9, 9, 255])),
                ("sand".to_owned(), png_polos([8, 8, 8, 255])),
            ]),
            "importer-fixture".to_owned(),
        )
        .unwrap();
        let gabung = gabung_tiles(Some(importer), folder.hasil.clone()).unwrap();
        assert_eq!(
            &tile(&gabung, 3).unwrap()[0..3],
            &[255, 0, 255],
            "folder > importer"
        );
        assert_eq!(
            &tile(&gabung, 4).unwrap()[0..3],
            &[8, 8, 8],
            "importer tetap dipakai"
        );

        // Reload: ganti berkas, baca ulang, warna berubah.
        std::fs::write(akar.join("block/stone.png"), png_polos([0, 0, 255, 255])).unwrap();
        let folder2 = baca_folder_lokal(&dasar);
        let hasil2 = folder2.hasil.expect("reload terbaca");
        assert_eq!(
            &tile(&hasil2, 3).unwrap()[0..3],
            &[0, 0, 255],
            "reload tanpa restart"
        );

        // Folder tidak ada: status jelas, hasil kosong.
        let kosong = baca_folder_lokal(&dasar.join("tidak-ada"));
        assert!(!kosong.ada_folder && kosong.hasil.is_none());
        let _ = std::fs::remove_dir_all(&dasar);
    }
    #[test]
    fn ui_prioritas_sprite_legacy_dan_rusak_fallback() {
        // Fixture orisinal: warna polos buatan test, bukan asset Mojang.
        let berkas: HashMap<String, Vec<u8>> = HashMap::from([
            // ui/ menang atas textures/gui dan assets/minecraft.
            (
                "ui/button.png".to_owned(),
                png_dummy(200, 20, |_, _| [255, 0, 0, 255]),
            ),
            (
                "textures/gui/sprites/widget/button.png".to_owned(),
                png_dummy(200, 20, |_, _| [0, 255, 0, 255]),
            ),
            (
                "assets/minecraft/textures/gui/sprites/widget/button.png".to_owned(),
                png_dummy(200, 20, |_, _| [0, 0, 255, 255]),
            ),
            // Sprite modern: hover 200x20, hotbar 182x22, selection 24x23.
            (
                "textures/gui/sprites/widget/button_highlighted.png".to_owned(),
                png_dummy(200, 20, |_, _| [10, 200, 10, 255]),
            ),
            (
                "assets/minecraft/textures/gui/sprites/hud/hotbar.png".to_owned(),
                png_dummy(182, 22, |_, _| [40, 40, 40, 255]),
            ),
            (
                "textures/gui/sprites/hud/hotbar_selection.png".to_owned(),
                png_dummy(24, 23, |_, _| [255, 255, 255, 255]),
            ),
            (
                "ui/panel.png".to_owned(),
                png_dummy(64, 48, |_, _| [30, 30, 60, 230]),
            ),
            ("ui/icon_coin.png".to_owned(), png_polos([255, 215, 0, 255])),
            // Rusak: slot fallback, galat tercatat, tidak crash.
            ("ui/button_disabled.png".to_owned(), b"bukan png".to_vec()),
            (
                "textures/gui/sprites/widget/button_disabled.png".to_owned(),
                png_dummy(200, 20, |_, _| [90, 90, 90, 255]),
            ),
            ("ui/icon_map.png".to_owned(), b"rusak juga".to_vec()),
            // Ukuran tak wajar ditolak.
            (
                "ui/icon_mission.png".to_owned(),
                png_dummy(5000, 4, |_, _| [1, 1, 1, 255]),
            ),
        ]);
        let ui = susun_ui_lokal(&berkas);
        let button = ui.button.as_ref().unwrap();
        assert_eq!(&button.rgba[..3], &[255, 0, 0], "ui/ menang");
        assert_eq!(button.sumber, "ui/button.png");
        assert_eq!((button.lebar, button.tinggi), (200, 20));
        assert_eq!(button.border, [3, 3, 3, 3]);
        assert_eq!(button.rgba.len(), 200 * 20 * 4);
        assert_eq!(&ui.button_hover.as_ref().unwrap().rgba[..3], &[10, 200, 10]);
        // button_disabled ui rusak -> jatuh ke sprite textures/gui.
        let disabled = ui.button_disabled.as_ref().unwrap();
        assert_eq!(&disabled.rgba[..3], &[90, 90, 90], "fallback lapisan bawah");
        assert!(disabled.sumber.contains("sprites/widget/button_disabled"));
        let hotbar = ui.hotbar.as_ref().unwrap();
        assert_eq!((hotbar.lebar, hotbar.tinggi), (182, 22));
        let selection = ui.hotbar_selection.as_ref().unwrap();
        assert_eq!((selection.lebar, selection.tinggi), (24, 23));
        assert_eq!(ui.panel.as_ref().unwrap().border, [8, 8, 8, 8]);
        assert!(ui.icon_coin.is_some());
        assert!(ui.icon_map.is_none(), "ikon rusak -> bawaan");
        assert!(ui.icon_mission.is_none(), "ikon raksasa ditolak");
        assert!(ui.icon_avatar.is_none() && ui.icon_business.is_none());
        assert_eq!(ui.jumlah_dicari, JUMLAH_UI_DICARI);
        assert_eq!(ui.jumlah_terpakai, 7, "{}", ui.status);
        assert!(ui.status.contains("7/11"), "{}", ui.status);
        assert!(
            ui.galat
                .iter()
                .any(|g| g.contains("ui/button_disabled.png")),
            "{:?}",
            ui.galat
        );
        assert!(ui.galat.iter().any(|g| g.contains("ui/icon_map.png")));
        assert!(ui.galat.iter().any(|g| g.contains("ui/icon_mission.png")));

        // textures/gui menang atas assets/minecraft bila ui/ tidak ada.
        let berkas2: HashMap<String, Vec<u8>> = HashMap::from([
            (
                "textures/gui/sprites/widget/button.png".to_owned(),
                png_dummy(200, 20, |_, _| [0, 255, 0, 255]),
            ),
            (
                "assets/minecraft/textures/gui/sprites/widget/button.png".to_owned(),
                png_dummy(200, 20, |_, _| [0, 0, 255, 255]),
            ),
        ]);
        let ui2 = susun_ui_lokal(&berkas2);
        assert_eq!(&ui2.button.as_ref().unwrap().rgba[..3], &[0, 255, 0]);

        // Kosong: semua bawaan, status jelas.
        let kosong = susun_ui_lokal(&HashMap::new());
        assert_eq!(kosong.jumlah_terpakai, 0);
        assert!(kosong.status.contains("0/11"), "{}", kosong.status);
        assert!(!kosong.ada());
    }

    #[test]
    fn ui_legacy_widgets_crop_region() {
        // Atlas widgets.png fixture 256x256 orisinal: tiap region
        // warna beda sesuai koordinat klasik yang didokumentasikan.
        let widgets = png_dummy(256, 256, |x, y| {
            if y < 22 && x < 182 {
                [11, 0, 0, 255] // hotbar (0,0,182,22)
            } else if (22..44).contains(&y) && x < 24 {
                [22, 0, 0, 255] // selection (0,22,24,22)
            } else if (46..66).contains(&y) && x < 200 {
                [33, 0, 0, 255] // button disabled (0,46,200,20)
            } else if (66..86).contains(&y) && x < 200 {
                [44, 0, 0, 255] // button normal (0,66,200,20)
            } else if (86..106).contains(&y) && x < 200 {
                [55, 0, 0, 255] // button hover (0,86,200,20)
            } else {
                [0, 0, 0, 0]
            }
        });
        let ui = susun_ui_lokal(&HashMap::from([(
            "assets/minecraft/textures/gui/widgets.png".to_owned(),
            widgets,
        )]));
        let button = ui.button.as_ref().unwrap();
        assert_eq!((button.lebar, button.tinggi), (200, 20));
        assert_eq!(button.rgba[0], 44, "crop button normal");
        assert_eq!(
            button.sumber,
            "assets/minecraft/textures/gui/widgets.png#button"
        );
        assert_eq!(ui.button_hover.as_ref().unwrap().rgba[0], 55);
        assert_eq!(ui.button_disabled.as_ref().unwrap().rgba[0], 33);
        let hotbar = ui.hotbar.as_ref().unwrap();
        assert_eq!((hotbar.lebar, hotbar.tinggi), (182, 22));
        assert_eq!(hotbar.rgba[0], 11);
        let selection = ui.hotbar_selection.as_ref().unwrap();
        assert_eq!((selection.lebar, selection.tinggi), (24, 22));
        assert_eq!(selection.rgba[0], 22);
        assert_eq!(ui.jumlah_terpakai, 5);
    }

    #[test]
    fn air_frame_flow_daun_cutout_tint_dan_kaca() {
        // water_still strip 40 frame -> dibatasi 32; water_flow 2 frame.
        let hasil = susun_tile(
            &HashMap::from([
                (
                    "water_still".to_owned(),
                    png_dummy(16, 16 * 40, |_, y| {
                        let f = (y / 16) as u8;
                        [200, 200, 200, 100 + f] // alpha rendah harus dinaikkan
                    }),
                ),
                (
                    "water_flow".to_owned(),
                    png_dummy(16, 32, |_, _| [200, 200, 200, 255]),
                ),
                // Daun abu-abu 200 dengan alpha campuran.
                (
                    "oak_leaves".to_owned(),
                    png_dummy(16, 16, |x, _| {
                        [200, 200, 200, [0u8, 100, 200, 255][(x % 4) as usize]]
                    }),
                ),
                ("glass".to_owned(), png_polos([200, 230, 240, 100])),
                (
                    "grass_block_top".to_owned(),
                    png_polos([200, 200, 200, 255]),
                ),
            ]),
            "fixture".to_owned(),
        )
        .unwrap();
        assert_eq!(hasil.animasi_air.len(), MAKS_FRAME_AIR, "maks 32 frame");
        assert!(hasil
            .animasi_air
            .iter()
            .all(|f| f.len() == TILE_PX * TILE_PX * 4));
        assert_eq!(hasil.animasi_air_flow.len(), 2);
        assert_eq!(&hasil.animasi_air[0][..], tile(&hasil, 13).unwrap());
        // Abu-abu 200 ditint #3F76E4 -> (50,92,178); alpha 100 -> 180.
        assert_eq!(&hasil.animasi_air[0][..4], &[50, 92, 178, 180]);
        assert_eq!(hasil.animasi_air[5][3], 180, "alpha tidak terlalu rendah");
        // Daun: tint oak plains #59AE30 atas abu-abu 200 -> (70,136,38).
        let daun = tile(&hasil, 7).unwrap();
        let alpha: Vec<u8> = daun
            .as_chunks::<4>()
            .0
            .iter()
            .take(8)
            .map(|p| p[3])
            .collect();
        assert!(
            alpha.iter().all(|a| *a == 0 || *a == 255),
            "cutout: {alpha:?}"
        );
        // x=2 (alpha 200) diskalakan ke tile x=4..5.
        let piksel = &daun[4 * 4..4 * 4 + 4];
        assert_eq!(piksel, &[70, 136, 38, 255], "tint daun oak plains #59AE30");
        // Kaca blok = cutout Minecraft: alpha dibinarisasi
        // (100 < 128 -> transparan), bukan translusen.
        assert_eq!(tile(&hasil, 9).unwrap()[3], 0);
        // Rumput: tint #91BD59 atas abu-abu 200 -> (114,148,70).
        assert_eq!(&tile(&hasil, 0).unwrap()[..3], &[114, 148, 70]);

        // Hanya water_flow: tile 13 + animasi_air jatuh ke flow.
        let flow_saja = susun_tile(
            &HashMap::from([(
                "water_flow".to_owned(),
                png_dummy(16, 48, |_, _| [200, 200, 200, 255]),
            )]),
            "flow".to_owned(),
        )
        .unwrap();
        assert!(tile(&flow_saja, 13).is_some());
        assert_eq!(flow_saja.animasi_air.len(), 3);
        assert_eq!(flow_saja.animasi_air, flow_saja.animasi_air_flow);

        // Gabungan lapisan: folder tanpa air tidak menghapus animasi
        // importer; folder dengan air menimpanya.
        let folder_tanpa_air = susun_tile(
            &HashMap::from([("stone".to_owned(), png_polos([1, 1, 1, 255]))]),
            "folder".to_owned(),
        )
        .unwrap();
        let gabung = gabung_tiles(Some(hasil.clone()), Some(folder_tanpa_air)).unwrap();
        assert_eq!(gabung.animasi_air.len(), MAKS_FRAME_AIR);
        let gabung2 = gabung_tiles(Some(flow_saja), Some(hasil)).unwrap();
        assert_eq!(
            gabung2.animasi_air.len(),
            MAKS_FRAME_AIR,
            "lapisan atas menang"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn folder_ui_dan_air_terbaca_status_x_dari_y() {
        let dasar = std::env::temp_dir().join(format!(
            "ew-assets-lokal-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let akar = dasar.join("assets-lokal");
        std::fs::create_dir_all(akar.join("ui")).unwrap();
        std::fs::create_dir_all(akar.join("textures/gui/sprites/widget")).unwrap();
        std::fs::create_dir_all(akar.join("assets/minecraft/textures/gui/sprites/hud")).unwrap();
        std::fs::create_dir_all(akar.join("block")).unwrap();
        std::fs::write(
            akar.join("ui/button.png"),
            png_dummy(200, 20, |_, _| [255, 0, 0, 255]),
        )
        .unwrap();
        std::fs::write(
            akar.join("textures/gui/sprites/widget/button.png"),
            png_dummy(200, 20, |_, _| [0, 255, 0, 255]),
        )
        .unwrap();
        std::fs::write(
            akar.join("assets/minecraft/textures/gui/sprites/hud/hotbar.png"),
            png_dummy(182, 22, |_, _| [40, 40, 40, 255]),
        )
        .unwrap();
        std::fs::write(akar.join("ui/icon_coin.png"), b"rusak").unwrap();
        // Air strip di folder: frame ikut hasil folder.
        std::fs::write(
            akar.join("block/water_still.png"),
            png_dummy(16, 64, |_, _| [200, 200, 200, 255]),
        )
        .unwrap();

        let folder = baca_folder_lokal(&dasar);
        assert_eq!(
            &folder.ui.button.as_ref().unwrap().rgba[..3],
            &[255, 0, 0],
            "ui/ menang di folder"
        );
        assert!(
            folder.ui.hotbar.is_some(),
            "sprite assets/minecraft terbaca"
        );
        assert!(folder.ui.icon_coin.is_none(), "ikon rusak fallback");
        assert_eq!(folder.ui.jumlah_terpakai, 2);
        assert!(folder.status.contains("UI 2/11"), "{}", folder.status);
        assert!(
            folder.galat.iter().any(|g| g.contains("ui/icon_coin.png")),
            "{:?}",
            folder.galat
        );
        let hasil = folder.hasil.expect("tile air folder");
        assert_eq!(hasil.animasi_air.len(), 4, "frame air dari folder");
        assert!(tile(&hasil, 13).is_some());
        let _ = std::fs::remove_dir_all(&dasar);
    }
}
