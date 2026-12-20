//! Importer/parser skin **lokal milik pengguna** (Milestone 11, bagian B).
//!
//! Modul ini mandiri: koordinator cukup menambahkan `mod skin_lokal;`
//! lalu memakai API publik di bawah untuk UI/renderer. Modul ini tidak
//! menggambar apa pun dan tidak menyentuh jaringan/disk kecuali fungsi
//! native yang secara eksplisit membaca jalur pilihan pengguna dan
//! cache lokal di samping berkas simpanan game.
//!
//! ## Batasan provenance (penting)
//!
//! - Tidak ada skin Mojang/Microsoft, skin marketplace/berbayar, atau
//!   skin milik pihak lain yang dibundel, disalin ke repo, server, APK,
//!   EXE, zip distribusi, atau screenshot publik oleh modul ini. Yang
//!   ada di kode ini hanya *nama format/struktur* (ukuran 64x64/64x32,
//!   tata letak UV kotak, `skins.json`, `manifest.json`) dan fixture
//!   test buatan sendiri berwarna polos/penanda.
//! - Importer ini untuk skin yang dipilih pengguna sendiri di
//!   perangkatnya (PNG lepas, zip berisi PNG, Bedrock `.mcpack`,
//!   folder skin). Berkas tidak diunggah dan tidak dibagikan; hasil
//!   impor hanya boleh disimpan sebagai cache lokal di perangkat
//!   pengguna (lihat [`cache_skin_ke_bytes`]).
//! - Skin custom hasil commission: hak pakai/distribusinya tergantung
//!   kesepakatan dengan pembuatnya, jadi tidak diasumsikan boleh
//!   dibundel. Fajar menyatakan skin commission-nya mempunyai hak
//!   pakai penuh untuk proyek Entrepreneur World; berkasnya belum
//!   diterima modul ini dan tidak diambil dari PC-nya. Bila Fajar
//!   mengunggah berkas itu, koordinator dapat membundelnya sesuai
//!   pernyataan hak pakai penuh tersebut, dengan mencatat
//!   pembuat/atribusi bila diberikan serta provenance/izin eksplisit
//!   itu di catatan proyek. Sampai berkas dan pencatatan itu ada,
//!   jalur yang didukung di sini tetap impor lokal + cache lokal saja.
//!
//! ## Format yang diterima
//!
//! - PNG skin modern 64x64 (classic/slim) dan legacy 64x32.
//! - PNG HD kelipatan bulat 64 (128x128, 128x64, 192x192, ... maks
//!   1024x1024): di-downscale nearest-neighbour (sampel tengah blok)
//!   ke 64x64/64x32 lalu dinormalisasi seperti biasa.
//! - Zip berisi PNG skin di root/subfolder (PNG non-skin seperti
//!   `pack_icon.png` dilewati bila ada skin valid lain).
//! - Bedrock `.mcpack`/zip dengan `skins.json`
//!   (`localization_name`/`geometry`/`texture`) dan `manifest.json`
//!   opsional; nama tampilan diambil dari `texts/*.lang` bila ada.
//! - Native: berkas PNG/zip/mcpack atau folder berisi PNG
//!   (rekursif terbatas), plus deteksi kandidat folder skin umum.
//!
//! Semua hasil dinormalisasi ke RGBA 64x64 modern
//! ([`SkinImpor::rgba`] selalu `64*64*4` byte). Legacy 64x32
//! dikonversi: baris 0..32 disalin apa adanya (kepala, overlay
//! kepala/topi, badan, lengan kanan, kaki kanan), overlay
//! badan/lengan/kaki (jacket/sleeve/pants) dikosongkan transparan,
//! dan kaki/lengan kiri dibuat dengan mirror per muka dari
//! kanan (lihat [`normalisasi_rgba`]).
//!
//! ## Model classic/slim
//!
//! [`tebak_model`] adalah heuristik konservatif dari kolom lengan
//! yang tidak terpakai pada model slim. Heuristik bisa meleset
//! (mis. editor skin mengisi area tak terpakai dengan piksel opak),
//! jadi UI **wajib** tetap memberi toggle Classic/Slim dan memakai
//! pilihan pengguna sebagai kebenaran akhir; tebakan hanya nilai
//! awal. Untuk `skins.json`, `geometry` yang eksplisit
//! (mengandung `slim`/`alex`) mengalahkan tebakan piksel.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

/// Lebar/tinggi skin hasil normalisasi (modern 64x64).
pub const UKURAN_SKIN: u32 = 64;
/// Panjang `rgba` skin ternormalisasi: `64 * 64 * 4`.
pub const PANJANG_RGBA_SKIN: usize = (UKURAN_SKIN * UKURAN_SKIN * 4) as usize;
/// Batas jumlah skin dari satu paket/folder/cache.
pub const MAKS_JUMLAH_SKIN: usize = 64;

const MAKS_UKURAN_PAKET: usize = 64 * 1024 * 1024;
const MAKS_UKURAN_ENTRI: u32 = 8 * 1024 * 1024;
const MAKS_JUMLAH_ENTRI_ZIP: usize = 4096;
const MAKS_UKURAN_JSON: u32 = 1024 * 1024;
const MAKS_PANJANG_NAMA: usize = 64;

/// Model lengan skin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ModelSkin {
    /// Lengan lebar 4 px (model "Steve").
    #[default]
    Classic,
    /// Lengan lebar 3 px (model "Alex").
    Slim,
}

impl ModelSkin {
    /// Label Bahasa Indonesia untuk UI.
    pub fn label(self) -> &'static str {
        match self {
            ModelSkin::Classic => "Klasik (lengan 4 px)",
            ModelSkin::Slim => "Ramping / Slim (lengan 3 px)",
        }
    }

    /// Label pendek untuk tombol toggle.
    pub fn label_pendek(self) -> &'static str {
        match self {
            ModelSkin::Classic => "Klasik",
            ModelSkin::Slim => "Slim",
        }
    }

    /// Model lawan, untuk toggle UI.
    pub fn lawan(self) -> Self {
        match self {
            ModelSkin::Classic => ModelSkin::Slim,
            ModelSkin::Slim => ModelSkin::Classic,
        }
    }

    /// Lebar lengan dalam piksel tekstur (4 classic, 3 slim).
    pub fn lebar_lengan(self) -> u32 {
        match self {
            ModelSkin::Classic => 4,
            ModelSkin::Slim => 3,
        }
    }
}

/// Satu skin hasil impor, sudah dinormalisasi ke 64x64 modern.
///
/// `lebar`/`tinggi` adalah ukuran hasil normalisasi (selalu 64/64),
/// bukan ukuran berkas asal; ukuran asal hanya muncul di pesan error
/// bila ditolak. `model` adalah tebakan awal (atau dari
/// `skins.json`); UI boleh mengubahnya lewat toggle sebelum render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinImpor {
    /// Nama tampilan aman (tanpa jalur, maks 64 karakter).
    pub nama: String,
    pub model: ModelSkin,
    pub lebar: u32,
    pub tinggi: u32,
    /// RGBA baris-mayor 64x64, selalu [`PANJANG_RGBA_SKIN`] byte.
    /// Alpha lapisan **base sudah dinormalisasi menjadi 255**
    /// (perilaku Java: alpha base diabaikan) sehingga renderer
    /// boleh memakai alpha tekstur apa adanya tanpa skin berlubang;
    /// alpha lapisan overlay dipertahankan apa adanya.
    pub rgba: Vec<u8>,
}

impl SkinImpor {
    /// Piksel RGBA di (x, y) tekstur 64x64, `None` bila di luar.
    pub fn piksel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= UKURAN_SKIN || y >= UKURAN_SKIN || self.rgba.len() != PANJANG_RGBA_SKIN {
            return None;
        }
        let i = ((y * UKURAN_SKIN + x) * 4) as usize;
        Some([
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ])
    }

    /// Salinan dengan model diganti (untuk toggle Classic/Slim di UI).
    pub fn dengan_model(mut self, model: ModelSkin) -> Self {
        self.model = model;
        self
    }
}

/// Bersihkan nama tampilan: buang jalur dan ekstensi `.png`/`.zip`/
/// `.mcpack`, buang karakter kontrol, rapikan spasi, batasi panjang.
/// Nama kosong menjadi "Skin impor".
pub fn nama_tampil_bersih(nama: &str) -> String {
    let berkas = nama
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned();
    let mut dasar = berkas.as_str();
    for ekstensi in [".png", ".zip", ".mcpack", ".jpg", ".jpeg"] {
        if dasar.len() >= ekstensi.len()
            && dasar[dasar.len() - ekstensi.len()..].eq_ignore_ascii_case(ekstensi)
        {
            dasar = &dasar[..dasar.len() - ekstensi.len()];
            break;
        }
    }
    let bersih: String = dasar
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let rapi = bersih.split_whitespace().collect::<Vec<_>>().join(" ");
    let rapi = rapi.trim_matches(|c| c == '.' || c == '-' || c == '_');
    if rapi.is_empty() {
        return "Skin impor".to_owned();
    }
    rapi.chars().take(MAKS_PANJANG_NAMA).collect()
}

// --- Tata letak kotak UV skin modern ---
//
// Origin (pojok kiri-atas region) tiap kotak pada 64x64:
//   head (0,0)        hat (32,0)
//   torso (16,16)     jacket (16,32)
//   right arm (40,16) right sleeve (40,32)
//   right leg (0,16)  right pants (0,32)
//   left leg (16,48)  left pants (0,48)
//   left arm (32,48)  left sleeve (48,48)
// Legacy 64x32 hanya memuat head/hat/torso/right arm/right leg pada
// origin yang sama; sisanya dibuat saat konversi.
//
// Satu kotak lebar w, dalam d, tinggi h memakai region selebar
// 2*(w+d) dan setinggi d+h, dengan muka:
//   atas  : (u+d,     v)     ukuran w x d
//   bawah : (u+d+w,   v)     ukuran w x d
//   barat : (u,       v+d)   ukuran d x h
//   depan : (u+d,     v+d)   ukuran w x h
//   timur : (u+d+w,   v+d)   ukuran d x h
//   belakang: (u+2d+w, v+d)  ukuran w x h
// Kepala 8x8x8, badan 8x4x12, kaki 4x4x12, lengan classic 4x4x12,
// lengan slim 3x4x12.

#[derive(Clone, Copy)]
struct Kotak {
    u: u32,
    v: u32,
    w: u32,
    d: u32,
    h: u32,
}

const KEPALA: Kotak = Kotak {
    u: 0,
    v: 0,
    w: 8,
    d: 8,
    h: 8,
};
const BADAN: Kotak = Kotak {
    u: 16,
    v: 16,
    w: 8,
    d: 4,
    h: 12,
};
const LENGAN_KANAN: Kotak = Kotak {
    u: 40,
    v: 16,
    w: 4,
    d: 4,
    h: 12,
};
const KAKI_KANAN: Kotak = Kotak {
    u: 0,
    v: 16,
    w: 4,
    d: 4,
    h: 12,
};
const LENGAN_KIRI: Kotak = Kotak {
    u: 32,
    v: 48,
    w: 4,
    d: 4,
    h: 12,
};
const KAKI_KIRI: Kotak = Kotak {
    u: 16,
    v: 48,
    w: 4,
    d: 4,
    h: 12,
};

/// Kotak base (bukan overlay) untuk validasi alpha.
const KOTAK_BASE: [Kotak; 6] = [
    KEPALA,
    BADAN,
    LENGAN_KANAN,
    KAKI_KANAN,
    LENGAN_KIRI,
    KAKI_KIRI,
];

/// Persegi muka: (x, y, lebar, tinggi).
type Muka = (u32, u32, u32, u32);

fn muka_atas(k: Kotak) -> Muka {
    (k.u + k.d, k.v, k.w, k.d)
}
fn muka_bawah(k: Kotak) -> Muka {
    (k.u + k.d + k.w, k.v, k.w, k.d)
}
fn muka_barat(k: Kotak) -> Muka {
    (k.u, k.v + k.d, k.d, k.h)
}
fn muka_depan(k: Kotak) -> Muka {
    (k.u + k.d, k.v + k.d, k.w, k.h)
}
fn muka_timur(k: Kotak) -> Muka {
    (k.u + k.d + k.w, k.v + k.d, k.d, k.h)
}
fn muka_belakang(k: Kotak) -> Muka {
    (k.u + 2 * k.d + k.w, k.v + k.d, k.w, k.h)
}

fn semua_muka(k: Kotak) -> [Muka; 6] {
    [
        muka_atas(k),
        muka_bawah(k),
        muka_barat(k),
        muka_depan(k),
        muka_timur(k),
        muka_belakang(k),
    ]
}

fn indeks(x: u32, y: u32) -> usize {
    ((y * UKURAN_SKIN + x) * 4) as usize
}

/// Apakah piksel "terisi" (ada kanal apa pun bukan nol)? Dipakai
/// sebelum alpha base dipaksa 255: skin lama/editor tertentu
/// menyimpan RGB base dengan alpha 0, dan piksel seperti itu tetap
/// dihitung ada (Java mengabaikan alpha base).
fn piksel_terisi(rgba: &[u8], x: u32, y: u32) -> bool {
    let i = indeks(x, y);
    rgba.get(i..i + 4)
        .is_some_and(|p| p.iter().any(|kanal| *kanal != 0))
}

/// Paksa alpha semua muka lapisan base menjadi 255 (perilaku Java),
/// overlay tidak disentuh. Lengan dipaksa selebar classic (4 px)
/// apa pun modelnya, supaya toggle Slim->Klasik di UI tidak
/// meninggalkan lubang transparan di muka belakang lengan; renderer
/// slim memang tidak mengambil sampel kolom tak terpakai itu.
/// Panggil **setelah** [`tebak_model`], karena tebakan membaca
/// kolom tak terpakai lengan slim yang masih transparan/kosong.
fn paksa_alpha_base(rgba: &mut [u8]) {
    if rgba.len() != PANJANG_RGBA_SKIN {
        return;
    }
    for kotak in KOTAK_BASE {
        for (x, y, lebar, tinggi) in semua_muka(kotak) {
            for dy in 0..tinggi {
                for dx in 0..lebar {
                    rgba[indeks(x + dx, y + dy) + 3] = 255;
                }
            }
        }
    }
}

/// Salin satu muka dari `sumber` ke `tujuan` dengan flip horizontal
/// (kiri-kanan) di dalam muka itu sendiri.
fn salin_muka_cermin(sumber: &[u8], dari: Muka, tujuan: &mut [u8], ke: Muka) {
    let (sx, sy, lebar, tinggi) = dari;
    let (tx, ty, _, _) = ke;
    for dy in 0..tinggi {
        for dx in 0..lebar {
            let si = indeks(sx + dx, sy + dy);
            let ti = indeks(tx + (lebar - 1 - dx), ty + dy);
            tujuan[ti..ti + 4].copy_from_slice(&sumber[si..si + 4]);
        }
    }
}

/// Buat anggota tubuh kiri sebagai cermin sagital (kiri-kanan) dari
/// yang kanan, per muka — bukan flip seluruh region:
///
/// - depan tetap depan, belakang tetap belakang, atas/bawah tetap,
///   masing-masing di-flip horizontal;
/// - muka barat dan timur **bertukar tempat** (sisi luar lengan/
///   kaki kanan menjadi sisi luar yang kiri dan sebaliknya), dan
///   masing-masing juga di-flip horizontal.
///
/// Flip seluruh region 16x16 akan menukar depan<->belakang secara
/// keliru; cara per muka ini mempertahankan orientasi tiap muka.
fn cerminkan_anggota(sumber: &[u8], kanan: Kotak, tujuan: &mut [u8], kiri: Kotak) {
    salin_muka_cermin(sumber, muka_atas(kanan), tujuan, muka_atas(kiri));
    salin_muka_cermin(sumber, muka_bawah(kanan), tujuan, muka_bawah(kiri));
    salin_muka_cermin(sumber, muka_depan(kanan), tujuan, muka_depan(kiri));
    salin_muka_cermin(sumber, muka_belakang(kanan), tujuan, muka_belakang(kiri));
    // Barat <-> timur bertukar.
    salin_muka_cermin(sumber, muka_barat(kanan), tujuan, muka_timur(kiri));
    salin_muka_cermin(sumber, muka_timur(kanan), tujuan, muka_barat(kiri));
}

/// Tebak model dari piksel 64x64 ternormalisasi.
///
/// Konservatif: `Slim` hanya bila **semua** area yang tidak terpakai
/// lengan slim (kolom kanan region lengan kanan/sleeve dan lengan
/// kiri/sleeve, termasuk sisa baris atas/bawah kotak) sepenuhnya
/// kosong, **dan** muka depan kedua lengan base sebagian besar
/// terisi (jadi skin kosong/overlay saja tidak ditebak slim).
/// Piksel dihitung terisi bila ada kanal bukan nol, jadi skin
/// dengan alpha base 0 tetapi RGB ada tetap terbaca. Panggil pada
/// RGBA mentah **sebelum** normalisasi memaksa alpha base 255.
/// Selain
/// itu `Classic`. Skin slim yang area tak terpakainya diisi piksel
/// opak oleh editor akan ditebak Classic — karena itu UI tetap
/// memberi toggle Classic/Slim.
pub fn tebak_model(rgba: &[u8]) -> ModelSkin {
    if rgba.len() != PANJANG_RGBA_SKIN {
        return ModelSkin::Classic;
    }
    // Area tak terpakai bila lengan slim (w=3, d=4): region classic
    // selebar 16, template slim hanya memakai 14 kolom pertama;
    // pada baris atas/bawah (tinggi d=4) template slim hanya memakai
    // d + 2w = 10 kolom pertama.
    // (u, v) lengan kanan, sleeve kanan, lengan kiri, sleeve kiri.
    for (u, v) in [(40, 16), (40, 32), (32, 48), (48, 48)] {
        // Sisa baris atas/bawah kotak: kolom u+10 .. u+16, baris v..v+4.
        for y in v..v + 4 {
            for x in u + 10..u + 16 {
                if piksel_terisi(rgba, x, y) {
                    return ModelSkin::Classic;
                }
            }
        }
        // Kolom kanan baris sisi: kolom u+14 .. u+16, baris v+4..v+16.
        for y in v + 4..v + 16 {
            for x in u + 14..u + 16 {
                if piksel_terisi(rgba, x, y) {
                    return ModelSkin::Classic;
                }
            }
        }
    }
    // Muka depan lengan base (lebar slim 3) harus sebagian besar opak.
    for kotak in [LENGAN_KANAN, LENGAN_KIRI] {
        let (x, y, _, h) = muka_depan(kotak);
        let total = 3 * h;
        let opak = (0..h)
            .flat_map(|dy| (0..3).map(move |dx| (x + dx, y + dy)))
            .filter(|(px, py)| piksel_terisi(rgba, *px, *py))
            .count() as u32;
        if opak * 2 < total {
            return ModelSkin::Classic;
        }
    }
    ModelSkin::Slim
}

/// Validasi lapisan base pada RGBA 64x64 **sebelum** alpha base
/// dipaksa 255: base tidak boleh seluruhnya kosong (semua kanal
/// nol) dan muka depan kepala (wajah) harus punya piksel terisi.
/// Base dengan alpha 0 tetapi RGB ada diterima (lalu alpha-nya
/// dinormalisasi 255, perilaku Java). Overlay boleh transparan
/// penuh.
fn validasi_base(rgba: &[u8], nama: Option<&str>) -> Result<(), String> {
    let sebutan = nama.map(|n| format!(" \"{n}\"")).unwrap_or_default();
    let mut ada_opak = false;
    for kotak in KOTAK_BASE {
        for (x, y, lebar, tinggi) in semua_muka(kotak) {
            for dy in 0..tinggi {
                for dx in 0..lebar {
                    if piksel_terisi(rgba, x + dx, y + dy) {
                        ada_opak = true;
                    }
                }
            }
        }
    }
    if !ada_opak {
        return Err(format!(
            "Skin{sebutan} lapisan dasarnya seluruhnya kosong/transparan; \
             berkas itu bukan skin yang bisa dipakai."
        ));
    }
    let (x, y, lebar, tinggi) = muka_depan(KEPALA);
    let wajah_opak = (0..tinggi).any(|dy| (0..lebar).any(|dx| piksel_terisi(rgba, x + dx, y + dy)));
    if !wajah_opak {
        return Err(format!(
            "Skin{sebutan} muka depan kepalanya kosong/transparan; \
             periksa apakah berkasnya benar skin 64x64/64x32."
        ));
    }
    Ok(())
}

/// Normalisasi RGBA mentah menjadi 64x64 modern + tebakan model.
///
/// Ukuran yang diterima: 64x64, 64x32 (legacy), dan kelipatan bulat
/// HD-nya (lebar `64*k`, tinggi `64*k` atau `32*k`, `k` 1..=16).
/// HD di-downscale nearest-neighbour dengan sampel tengah blok.
/// Legacy dikonversi seperti dijelaskan di dokumentasi modul
/// (mirror per muka untuk lengan/kaki kiri, overlay badan/lengan/
/// kaki kosong, overlay kepala dipertahankan) dan selalu Classic.
/// Ukuran lain ditolak dengan pesan Bahasa Indonesia. Alpha
/// lapisan base hasil akhir dipaksa 255 (perilaku Java; skin base
/// transparan tidak berlubang di renderer), alpha overlay
/// dipertahankan. Base yang seluruhnya kosong ditolak.
pub fn normalisasi_rgba(
    lebar: u32,
    tinggi: u32,
    rgba: &[u8],
) -> Result<(Vec<u8>, ModelSkin), String> {
    if lebar == 0 || tinggi == 0 || !lebar.is_multiple_of(UKURAN_SKIN) {
        return Err(format!(
            "Ukuran skin {lebar}x{tinggi} tidak didukung. Pakai PNG skin \
             64x64 (modern), 64x32 (legacy), atau kelipatan HD-nya \
             seperti 128x128/128x64."
        ));
    }
    let faktor = lebar / UKURAN_SKIN;
    if faktor > 16 {
        return Err(format!(
            "Skin {lebar}x{tinggi} terlalu besar (maks 1024x1024). \
             Kecilkan dulu ke 64x64 atau 128x128."
        ));
    }
    let legacy = if tinggi == UKURAN_SKIN * faktor {
        false
    } else if tinggi == 32 * faktor {
        true
    } else {
        return Err(format!(
            "Ukuran skin {lebar}x{tinggi} tidak didukung. Pakai PNG skin \
             64x64 (modern), 64x32 (legacy), atau kelipatan HD-nya \
             seperti 128x128/128x64."
        ));
    };
    let diharapkan = (lebar as usize)
        .checked_mul(tinggi as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Ukuran skin tidak wajar.")?;
    if rgba.len() != diharapkan {
        return Err(format!(
            "Data piksel skin {lebar}x{tinggi} tidak lengkap \
             ({} byte, seharusnya {diharapkan} byte).",
            rgba.len()
        ));
    }
    // Downscale ke 64x(64|32) bila HD; sampel tengah tiap blok agar
    // tepi antar-texel tidak menggeser warna.
    let tinggi_dasar = if legacy { 32 } else { UKURAN_SKIN };
    let mut dasar = vec![0u8; (UKURAN_SKIN * tinggi_dasar * 4) as usize];
    for y in 0..tinggi_dasar {
        let sy = y * faktor + faktor / 2;
        for x in 0..UKURAN_SKIN {
            let sx = x * faktor + faktor / 2;
            let si = ((sy * lebar + sx) * 4) as usize;
            let di = ((y * UKURAN_SKIN + x) * 4) as usize;
            dasar[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    if !legacy {
        let model = tebak_model(&dasar);
        validasi_base(&dasar, None)?;
        paksa_alpha_base(&mut dasar);
        return Ok((dasar, model));
    }
    // Konversi legacy 64x32 -> modern 64x64.
    let mut hasil = vec![0u8; PANJANG_RGBA_SKIN];
    // Baris 0..32 apa adanya: kepala, overlay kepala (topi), badan,
    // lengan kanan, kaki kanan. Overlay badan/lengan/kaki modern
    // berada di baris 32..64 sehingga otomatis kosong transparan.
    let separuh = (UKURAN_SKIN * 32 * 4) as usize;
    hasil[..separuh].copy_from_slice(&dasar);
    // Lengan/kaki kiri = cermin per muka dari yang kanan. Sumber
    // dibaca dari `dasar` yang diperluas ke 64x64 agar indeks sama.
    let mut sumber = vec![0u8; PANJANG_RGBA_SKIN];
    sumber[..separuh].copy_from_slice(&dasar);
    cerminkan_anggota(&sumber, KAKI_KANAN, &mut hasil, KAKI_KIRI);
    cerminkan_anggota(&sumber, LENGAN_KANAN, &mut hasil, LENGAN_KIRI);
    validasi_base(&hasil, None)?;
    paksa_alpha_base(&mut hasil);
    Ok((hasil, ModelSkin::Classic))
}

/// Parse satu PNG skin dari bytes. `nama` adalah nama berkas/tampilan
/// asal (jalur akan dibuang). Model ditebak dari piksel; UI tetap
/// memberi toggle Classic/Slim.
pub fn parse_png_skin(bytes: &[u8], nama: &str) -> Result<SkinImpor, String> {
    let nama_bersih = nama_tampil_bersih(nama);
    if bytes.len() as u64 > MAKS_UKURAN_ENTRI as u64 {
        return Err(format!(
            "Berkas skin \"{nama_bersih}\" terlalu besar (maks 8 MB)."
        ));
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(format!(
            "Berkas \"{nama_bersih}\" bukan PNG. Skin harus berupa PNG \
             64x64, 64x32, atau kelipatan HD-nya."
        ));
    }
    let gambar = macroquad::prelude::Image::from_file_with_format(
        bytes,
        Some(macroquad::prelude::ImageFormat::Png),
    )
    .map_err(|e| format!("PNG skin \"{nama_bersih}\" tidak bisa didekode: {e}"))?;
    let (rgba, model) = normalisasi_rgba(gambar.width as u32, gambar.height as u32, &gambar.bytes)
        .map_err(|e| format!("{e} (berkas \"{nama_bersih}\")"))?;
    Ok(SkinImpor {
        nama: nama_bersih,
        model,
        lebar: UKURAN_SKIN,
        tinggi: UKURAN_SKIN,
        rgba,
    })
}

/// Urutkan skin menurut nama (tidak peka huruf besar/kecil) lalu buat
/// nama tampilan unik dengan akhiran " (2)", " (3)", ... dan batasi
/// jumlah ke [`MAKS_JUMLAH_SKIN`] pertama setelah urut.
fn urut_dan_dedupe(mut daftar: Vec<SkinImpor>) -> Vec<SkinImpor> {
    daftar.sort_by(|a, b| {
        a.nama
            .to_lowercase()
            .cmp(&b.nama.to_lowercase())
            .then_with(|| a.nama.cmp(&b.nama))
    });
    daftar.truncate(MAKS_JUMLAH_SKIN);
    let mut terpakai: HashMap<String, usize> = HashMap::new();
    for skin in &mut daftar {
        let kunci = skin.nama.to_lowercase();
        let hitung = terpakai.entry(kunci).or_insert(0);
        *hitung += 1;
        if *hitung > 1 {
            skin.nama = format!("{} ({})", skin.nama, hitung);
        }
    }
    daftar
}

// --- CRC-32 (IEEE) untuk verifikasi entri zip & cache ---
// (Pola yang sama dengan asset_lokal.rs; disalin agar modul mandiri.)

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

// --- Pembaca ZIP minimal (stored + deflate) ---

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
        .ok_or_else(|| "Berkas zip/mcpack terpotong.".to_owned())
}

fn u32le(data: &[u8], i: usize) -> Result<u32, String> {
    data.get(i..i + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "Berkas zip/mcpack terpotong.".to_owned())
}

fn parse_zip(data: &[u8]) -> Result<Vec<EntriZip>, String> {
    if data.len() > MAKS_UKURAN_PAKET {
        return Err("Paket skin terlalu besar (maks 64 MB).".to_owned());
    }
    if data.len() < 22 {
        return Err("Berkas bukan zip/mcpack yang valid.".to_owned());
    }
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
    let eocd = eocd.ok_or("Berkas bukan zip/mcpack yang valid (penutup zip tidak ditemukan).")?;
    let jumlah = u16le(data, eocd + 10)? as usize;
    let ukuran_cd = u32le(data, eocd + 12)? as usize;
    let offset_cd = u32le(data, eocd + 16)? as usize;
    if jumlah == 0xFFFF || ukuran_cd == 0xFFFF_FFFF || offset_cd == 0xFFFF_FFFF {
        return Err("Format ZIP64 tidak didukung importer skin ini.".to_owned());
    }
    if jumlah > MAKS_JUMLAH_ENTRI_ZIP {
        return Err(format!(
            "Paket skin berisi terlalu banyak berkas ({jumlah}, maks {MAKS_JUMLAH_ENTRI_ZIP})."
        ));
    }
    if offset_cd
        .checked_add(ukuran_cd)
        .is_none_or(|akhir| akhir > data.len())
    {
        return Err("Berkas zip/mcpack rusak (direktori zip di luar berkas).".to_owned());
    }
    let mut entri = Vec::new();
    let mut pos = offset_cd;
    for _ in 0..jumlah {
        if data.get(pos..pos + 4) != Some(b"PK\x01\x02".as_slice()) {
            return Err("Berkas zip/mcpack rusak (entri direktori tidak valid).".to_owned());
        }
        let panjang_nama = u16le(data, pos + 28)? as usize;
        let panjang_extra = u16le(data, pos + 30)? as usize;
        let panjang_komentar = u16le(data, pos + 32)? as usize;
        let nama_bytes = data
            .get(pos + 46..pos + 46 + panjang_nama)
            .ok_or("Berkas zip/mcpack terpotong.")?;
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
            "Berkas {} di dalam paket terlalu besar ({} byte, maks 8 MB).",
            entri.nama_jalur, entri.ukuran_asli
        ));
    }
    let pos = entri.offset_lokal as usize;
    if data.get(pos..pos + 4) != Some(b"PK\x03\x04".as_slice()) {
        return Err("Berkas zip/mcpack rusak (header lokal tidak valid).".to_owned());
    }
    let panjang_nama = u16le(data, pos + 26)? as usize;
    let panjang_extra = u16le(data, pos + 28)? as usize;
    let awal = pos + 30 + panjang_nama + panjang_extra;
    let akhir = awal
        .checked_add(entri.ukuran_kompres as usize)
        .filter(|a| *a <= data.len())
        .ok_or("Berkas zip/mcpack terpotong.")?;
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
            "CRC {} tidak cocok; paket mungkin rusak.",
            entri.nama_jalur
        ));
    }
    Ok(hasil)
}

/// Normalisasi jalur entri zip: pemisah `/`, tanpa awalan `./`.
/// `None` untuk jalur berbahaya (zip-slip `../`, absolut, huruf
/// drive) atau folder — entri seperti itu selalu diabaikan dan
/// tidak pernah ditulis ke disk.
fn jalur_aman(jalur: &str) -> Option<String> {
    let normal = jalur.replace('\\', "/");
    if normal.starts_with('/') || normal.ends_with('/') {
        return None;
    }
    let mut bagian = Vec::new();
    for komponen in normal.split('/') {
        match komponen {
            "" | "." => {}
            ".." => return None,
            lain => {
                // Huruf drive Windows seperti "C:" di komponen mana pun.
                if lain.len() == 2 && lain.ends_with(':') {
                    return None;
                }
                bagian.push(lain);
            }
        }
    }
    if bagian.is_empty() {
        None
    } else {
        Some(bagian.join("/"))
    }
}

// --- Parser JSON minimal (untuk skins.json / manifest.json) ---
//
// Sengaja kecil dan mandiri (tanpa crate baru): objek, array, string
// dengan escape termasuk \uXXXX, angka, bool, null. Kedalaman dan
// ukuran dibatasi; JSON rusak menghasilkan error, bukan panik.

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Angka(f64),
    Teks(String),
    Array(Vec<Json>),
    Objek(Vec<(String, Json)>),
}

impl Json {
    fn ambil(&self, kunci: &str) -> Option<&Json> {
        match self {
            Json::Objek(pasangan) => pasangan.iter().find(|(k, _)| k == kunci).map(|(_, v)| v),
            _ => None,
        }
    }
    fn teks(&self) -> Option<&str> {
        match self {
            Json::Teks(s) => Some(s),
            _ => None,
        }
    }
    fn array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }
}

struct PembacaJson<'a> {
    byte: &'a [u8],
    pos: usize,
}

impl<'a> PembacaJson<'a> {
    fn lewati_spasi(&mut self) {
        while self.pos < self.byte.len() && self.byte[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn intip(&mut self) -> Result<u8, String> {
        self.lewati_spasi();
        self.byte
            .get(self.pos)
            .copied()
            .ok_or_else(|| "JSON terpotong.".to_owned())
    }
    fn harapkan(&mut self, b: u8) -> Result<(), String> {
        if self.intip()? == b {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("JSON rusak di posisi {}.", self.pos))
        }
    }
    fn kata(&mut self, kata: &str, nilai: Json) -> Result<Json, String> {
        if self.byte[self.pos..].starts_with(kata.as_bytes()) {
            self.pos += kata.len();
            Ok(nilai)
        } else {
            Err(format!("JSON rusak di posisi {}.", self.pos))
        }
    }
    fn teks(&mut self) -> Result<String, String> {
        self.harapkan(b'"')?;
        let mut hasil = String::new();
        loop {
            let b = *self
                .byte
                .get(self.pos)
                .ok_or_else(|| "String JSON terpotong.".to_owned())?;
            self.pos += 1;
            match b {
                b'"' => return Ok(hasil),
                b'\\' => {
                    let esc = *self
                        .byte
                        .get(self.pos)
                        .ok_or_else(|| "Escape JSON terpotong.".to_owned())?;
                    self.pos += 1;
                    match esc {
                        b'"' => hasil.push('"'),
                        b'\\' => hasil.push('\\'),
                        b'/' => hasil.push('/'),
                        b'b' => hasil.push('\u{0008}'),
                        b'f' => hasil.push('\u{000C}'),
                        b'n' => hasil.push('\n'),
                        b'r' => hasil.push('\r'),
                        b't' => hasil.push('\t'),
                        b'u' => {
                            let kode = self.hex4()?;
                            if (0xD800..0xDC00).contains(&kode) {
                                // Pasangan surrogate.
                                if self.byte[self.pos..].starts_with(b"\\u") {
                                    self.pos += 2;
                                    let rendah = self.hex4()?;
                                    let gabung = 0x10000
                                        + ((kode - 0xD800) << 10)
                                        + rendah.saturating_sub(0xDC00);
                                    hasil.push(char::from_u32(gabung).unwrap_or('\u{FFFD}'));
                                } else {
                                    hasil.push('\u{FFFD}');
                                }
                            } else {
                                hasil.push(char::from_u32(kode).unwrap_or('\u{FFFD}'));
                            }
                        }
                        _ => return Err("Escape JSON tidak dikenal.".to_owned()),
                    }
                }
                _ => {
                    // Salin satu karakter UTF-8 utuh.
                    let awal = self.pos - 1;
                    let sisa = &self.byte[awal..];
                    let teks = std::str::from_utf8(sisa)
                        .map_err(|_| "JSON bukan UTF-8 yang valid.".to_owned())?;
                    let c = teks.chars().next().ok_or("JSON terpotong.")?;
                    hasil.push(c);
                    self.pos = awal + c.len_utf8();
                }
            }
            if hasil.len() > 64 * 1024 {
                return Err("String JSON terlalu panjang.".to_owned());
            }
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let potong = self
            .byte
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "Escape \\u JSON terpotong.".to_owned())?;
        let teks = std::str::from_utf8(potong).map_err(|_| "Escape \\u JSON rusak.")?;
        self.pos += 4;
        u32::from_str_radix(teks, 16).map_err(|_| "Escape \\u JSON rusak.".to_owned())
    }
    fn nilai(&mut self, kedalaman: usize) -> Result<Json, String> {
        if kedalaman > 32 {
            return Err("JSON terlalu bersarang.".to_owned());
        }
        match self.intip()? {
            b'{' => {
                self.pos += 1;
                let mut pasangan = Vec::new();
                if self.intip()? == b'}' {
                    self.pos += 1;
                    return Ok(Json::Objek(pasangan));
                }
                loop {
                    let kunci = self.teks()?;
                    self.harapkan(b':')?;
                    let nilai = self.nilai(kedalaman + 1)?;
                    pasangan.push((kunci, nilai));
                    match self.intip()? {
                        b',' => self.pos += 1,
                        b'}' => {
                            self.pos += 1;
                            return Ok(Json::Objek(pasangan));
                        }
                        _ => return Err(format!("JSON rusak di posisi {}.", self.pos)),
                    }
                    if pasangan.len() > 4096 {
                        return Err("Objek JSON terlalu besar.".to_owned());
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                let mut isi = Vec::new();
                if self.intip()? == b']' {
                    self.pos += 1;
                    return Ok(Json::Array(isi));
                }
                loop {
                    isi.push(self.nilai(kedalaman + 1)?);
                    match self.intip()? {
                        b',' => self.pos += 1,
                        b']' => {
                            self.pos += 1;
                            return Ok(Json::Array(isi));
                        }
                        _ => return Err(format!("JSON rusak di posisi {}.", self.pos)),
                    }
                    if isi.len() > 4096 {
                        return Err("Array JSON terlalu besar.".to_owned());
                    }
                }
            }
            b'"' => Ok(Json::Teks(self.teks()?)),
            b't' => self.kata("true", Json::Bool(true)),
            b'f' => self.kata("false", Json::Bool(false)),
            b'n' => self.kata("null", Json::Null),
            _ => {
                let awal = self.pos;
                while self.pos < self.byte.len()
                    && matches!(
                        self.byte[self.pos],
                        b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'
                    )
                {
                    self.pos += 1;
                }
                if awal == self.pos {
                    return Err(format!("JSON rusak di posisi {}.", self.pos));
                }
                let teks = std::str::from_utf8(&self.byte[awal..self.pos])
                    .map_err(|_| "Angka JSON rusak.")?;
                teks.parse::<f64>()
                    .map(Json::Angka)
                    .map_err(|_| "Angka JSON rusak.".to_owned())
            }
        }
    }
}

fn parse_json(data: &[u8]) -> Result<Json, String> {
    // Buang BOM UTF-8 bila ada (beberapa editor Bedrock menambahkannya).
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let mut pembaca = PembacaJson { byte: data, pos: 0 };
    let nilai = pembaca.nilai(0)?;
    pembaca.lewati_spasi();
    if pembaca.pos != data.len() {
        return Err("Ada isi berlebih setelah JSON.".to_owned());
    }
    Ok(nilai)
}

/// Nama tampilan dari `localization_name` Bedrock: pakai terjemahan
/// `texts/*.lang` bila ada, selain itu segmen terakhir kunci
/// (mis. `skin.paketku.pahlawan` -> "Pahlawan").
fn nama_dari_lokalisasi(kunci: &str, lang: &HashMap<String, String>) -> String {
    if let Some(nama) = lang.get(kunci) {
        let bersih = nama_tampil_bersih(nama);
        if bersih != "Skin impor" {
            return bersih;
        }
    }
    let segmen = kunci.rsplit('.').next().unwrap_or(kunci);
    let kata: Vec<String> = segmen
        .split(['_', '-'])
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut chars = s.chars();
            match chars.next() {
                Some(awal) => awal.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    nama_tampil_bersih(&kata.join(" "))
}

/// Parse berkas `.lang` Bedrock (`kunci=nilai`, komentar `#`/`##`).
fn parse_lang(data: &[u8], ke: &mut HashMap<String, String>) {
    let teks = String::from_utf8_lossy(data);
    for baris in teks.lines() {
        let baris = baris.trim();
        if baris.is_empty() || baris.starts_with('#') {
            continue;
        }
        if let Some((kunci, nilai)) = baris.split_once('=') {
            // Nilai .lang kadang diakhiri komentar tab + ##.
            let nilai = nilai.split('\t').next().unwrap_or(nilai).trim();
            if !nilai.is_empty() {
                ke.entry(kunci.trim().to_owned())
                    .or_insert_with(|| nilai.to_owned());
            }
        }
    }
}

/// Apakah nama berkas ini ikon/thumbnail paket (bukan skin)?
fn nama_ikon_paket(jalur: &str) -> bool {
    let berkas = jalur.rsplit('/').next().unwrap_or(jalur).to_lowercase();
    matches!(
        berkas.as_str(),
        "pack_icon.png" | "icon.png" | "thumbnail.png" | "pack.png"
    ) || jalur.starts_with("__MACOSX/")
        || berkas.starts_with("._")
}

/// Parse paket skin dari bytes: PNG tunggal, zip berisi PNG skin,
/// atau Bedrock `.mcpack`/zip dengan `skins.json`.
///
/// - `skins.json` (paling dangkal bila ada beberapa) menentukan
///   daftar skin: `texture` dicari relatif terhadap folder
///   `skins.json` (ekstensi `.png` ditambah bila belum ada),
///   `geometry` mengandung `slim`/`alex` berarti Slim, geometry
///   eksplisit lain (mis. `geometry.humanoid.custom`) berarti
///   Classic — keduanya mengalahkan tebakan piksel, `localization_name` menjadi nama tampilan
///   lewat `texts/*.lang` bila tersedia. `manifest.json` opsional
///   dibaca longgar (nama paket untuk skin tanpa nama); manifest
///   rusak tidak menggagalkan impor.
/// - Tanpa `skins.json`, semua PNG di root/subfolder yang valid
///   sebagai skin diimpor; PNG non-skin (ikon paket, ukuran lain)
///   dilewati bila ada skin valid lain.
/// - Jalur berbahaya (zip-slip/absolut) selalu diabaikan, CRC dan
///   metode stored/deflate diverifikasi, batas paket 64 MB, entri
///   8 MB, hasil maks [`MAKS_JUMLAH_SKIN`] skin (kelebihan dipotong
///   setelah diurutkan menurut nama). Nama tampilan dibuat unik.
/// - Bila sebagian skin dalam paket rusak tetapi ada yang berhasil,
///   yang berhasil dikembalikan; bila tidak ada satu pun, error
///   Bahasa Indonesia menjelaskan kegagalan pertama.
pub fn parse_paket_skin(bytes: &[u8], nama_sumber: &str) -> Result<Vec<SkinImpor>, String> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(vec![parse_png_skin(bytes, nama_sumber)?]);
    }
    let entri = parse_zip(bytes)?;
    // Indeks jalur aman (huruf kecil) -> entri; yang pertama menang.
    let mut indeks: HashMap<String, &EntriZip> = HashMap::new();
    let mut jalur_aman_daftar: Vec<(&EntriZip, String)> = Vec::new();
    for e in &entri {
        if let Some(jalur) = jalur_aman(&e.nama_jalur) {
            indeks.entry(jalur.to_lowercase()).or_insert(e);
            jalur_aman_daftar.push((e, jalur));
        }
    }

    // skins.json paling dangkal (root didahulukan).
    let mut kandidat_json: Vec<&String> = jalur_aman_daftar
        .iter()
        .map(|(_, jalur)| jalur)
        .filter(|jalur| {
            jalur
                .rsplit('/')
                .next()
                .is_some_and(|b| b.eq_ignore_ascii_case("skins.json"))
        })
        .collect();
    kandidat_json.sort_by_key(|jalur| jalur.matches('/').count());
    if let Some(jalur_json) = kandidat_json.first() {
        return parse_skinpack_bedrock(bytes, jalur_json, &jalur_aman_daftar, &indeks, nama_sumber);
    }

    // Zip PNG lepas.
    let mut hasil = Vec::new();
    let mut galat_pertama: Option<String> = None;
    let mut ada_png = false;
    for (e, jalur) in &jalur_aman_daftar {
        if !jalur.to_lowercase().ends_with(".png") || nama_ikon_paket(jalur) {
            continue;
        }
        ada_png = true;
        match ekstrak_entri(bytes, e).and_then(|png| parse_png_skin(&png, jalur)) {
            Ok(skin) => hasil.push(skin),
            Err(galat) => {
                if galat_pertama.is_none() {
                    galat_pertama = Some(galat);
                }
            }
        }
        if hasil.len() >= MAKS_JUMLAH_SKIN * 4 {
            break; // cukup untuk diurutkan/dipotong; hindari kerja berlebih
        }
    }
    if hasil.is_empty() {
        return Err(if !ada_png {
            format!(
                "Paket \"{}\" tidak berisi PNG skin atau skins.json. \
                 Pilih PNG skin 64x64/64x32, zip berisi PNG skin, \
                 atau .mcpack skin Bedrock.",
                nama_tampil_bersih(nama_sumber)
            )
        } else {
            galat_pertama.unwrap_or_else(|| "Tidak ada skin valid di paket.".to_owned())
        });
    }
    Ok(urut_dan_dedupe(hasil))
}

fn parse_skinpack_bedrock(
    bytes: &[u8],
    jalur_json: &str,
    jalur_aman_daftar: &[(&EntriZip, String)],
    indeks: &HashMap<String, &EntriZip>,
    nama_sumber: &str,
) -> Result<Vec<SkinImpor>, String> {
    let cari_entri = |jalur: &str| indeks.get(&jalur.to_lowercase()).copied();
    let folder = match jalur_json.rfind('/') {
        Some(i) => &jalur_json[..i + 1],
        None => "",
    };
    let entri_json =
        cari_entri(jalur_json).ok_or_else(|| "skins.json tidak ditemukan di paket.".to_owned())?;
    if entri_json.ukuran_asli > MAKS_UKURAN_JSON {
        return Err("skins.json di paket terlalu besar (maks 1 MB).".to_owned());
    }
    let json = parse_json(&ekstrak_entri(bytes, entri_json)?)
        .map_err(|e| format!("skins.json rusak: {e}"))?;
    let daftar = json
        .ambil("skins")
        .and_then(|s| s.array())
        .ok_or_else(|| "skins.json tidak punya daftar \"skins\".".to_owned())?;
    if daftar.is_empty() {
        return Err("skins.json daftar skinnya kosong.".to_owned());
    }

    // Nama paket dari manifest.json (opsional, longgar).
    let mut nama_paket: Option<String> = None;
    if let Some(entri_manifest) = cari_entri(&format!("{folder}manifest.json")) {
        if entri_manifest.ukuran_asli <= MAKS_UKURAN_JSON {
            if let Ok(manifest) = ekstrak_entri(bytes, entri_manifest).and_then(|b| parse_json(&b))
            {
                nama_paket = manifest
                    .ambil("header")
                    .and_then(|h| h.ambil("name"))
                    .and_then(|n| n.teks())
                    .map(|n| n.to_owned());
            }
        }
    }

    // Terjemahan nama: id_ID didahulukan, lalu en_US, lalu .lang lain.
    let mut berkas_lang: Vec<&String> = jalur_aman_daftar
        .iter()
        .map(|(_, jalur)| jalur)
        .filter(|jalur| {
            let rendah = jalur.to_lowercase();
            rendah.starts_with(&format!("{}texts/", folder.to_lowercase()))
                && rendah.ends_with(".lang")
        })
        .collect();
    berkas_lang.sort_by_key(|jalur| {
        let rendah = jalur.to_lowercase();
        if rendah.ends_with("id_id.lang") {
            0
        } else if rendah.ends_with("en_us.lang") {
            1
        } else {
            2
        }
    });
    let mut lang: HashMap<String, String> = HashMap::new();
    for jalur in berkas_lang {
        if let Some(entri) = cari_entri(jalur) {
            if entri.ukuran_asli <= MAKS_UKURAN_JSON {
                if let Ok(isi) = ekstrak_entri(bytes, entri) {
                    parse_lang(&isi, &mut lang);
                }
            }
        }
    }
    // Nama paket di manifest juga bisa berupa kunci lokalisasi.
    let nama_paket_tampil = nama_paket
        .as_deref()
        .map(|n| nama_dari_lokalisasi(n, &lang));

    let mut hasil = Vec::new();
    let mut galat_pertama: Option<String> = None;
    for item in daftar.iter().take(MAKS_JUMLAH_SKIN * 4) {
        let Some(tekstur) = item.ambil("texture").and_then(|t| t.teks()) else {
            if galat_pertama.is_none() {
                galat_pertama = Some("Ada skin di skins.json tanpa field \"texture\".".to_owned());
            }
            continue;
        };
        // Jalur tekstur relatif terhadap folder skins.json; jalur
        // berbahaya (../, absolut) ditolak.
        let gabung = format!("{folder}{tekstur}");
        let Some(jalur_tekstur) = jalur_aman(&gabung) else {
            if galat_pertama.is_none() {
                galat_pertama = Some(format!(
                    "Jalur tekstur \"{tekstur}\" di skins.json tidak aman/ditolak."
                ));
            }
            continue;
        };
        let entri_tekstur =
            cari_entri(&jalur_tekstur).or_else(|| cari_entri(&format!("{jalur_tekstur}.png")));
        let Some(entri_tekstur) = entri_tekstur else {
            if galat_pertama.is_none() {
                galat_pertama = Some(format!(
                    "Tekstur \"{tekstur}\" dari skins.json tidak ada di paket."
                ));
            }
            continue;
        };
        let nama = item
            .ambil("localization_name")
            .and_then(|n| n.teks())
            .map(|kunci| nama_dari_lokalisasi(kunci, &lang))
            .filter(|n| n != "Skin impor")
            .or_else(|| nama_paket_tampil.clone())
            .unwrap_or_else(|| nama_tampil_bersih(tekstur));
        match ekstrak_entri(bytes, entri_tekstur).and_then(|png| parse_png_skin(&png, &nama)) {
            Ok(mut skin) => {
                // Geometry eksplisit mengalahkan tebakan piksel.
                if let Some(geometry) = item.ambil("geometry").and_then(|g| g.teks()) {
                    let g = geometry.to_lowercase();
                    if g.contains("slim") || g.contains("alex") {
                        skin.model = ModelSkin::Slim;
                    } else {
                        // Geometry eksplisit non-slim (mis.
                        // geometry.humanoid.custom) = Classic.
                        skin.model = ModelSkin::Classic;
                    }
                }
                hasil.push(skin);
            }
            Err(galat) => {
                if galat_pertama.is_none() {
                    galat_pertama = Some(galat);
                }
            }
        }
    }
    if hasil.is_empty() {
        return Err(galat_pertama.unwrap_or_else(|| {
            format!(
                "Tidak ada skin valid di paket \"{}\".",
                nama_tampil_bersih(nama_sumber)
            )
        }));
    }
    Ok(urut_dan_dedupe(hasil))
}

// --- Cache lokal (hanya di perangkat pengguna) ---
//
// Format: magic "EWSKIN01" + u32 jumlah + per skin
// (u16 panjang nama + nama UTF-8 + u8 model + u32 panjang RGBA +
// RGBA 64x64) + CRC-32 atas semua byte sebelumnya. Koordinator
// menyimpan bytes ini hanya lokal (berkas di samping game /
// IndexedDB browser); cache tidak boleh ikut dibagikan bersama
// paket game, sama seperti cache asset_lokal.

const MAGIC_CACHE_SKIN: &[u8; 8] = b"EWSKIN01";

/// Serialisasi daftar skin (mis. skin terpilih saja, atau seluruh
/// hasil impor) ke bytes cache lokal. Error bila daftar kosong,
/// lebih dari [`MAKS_JUMLAH_SKIN`], atau ada `rgba` yang bukan
/// 64x64 ternormalisasi.
pub fn cache_skin_ke_bytes(daftar: &[SkinImpor]) -> Result<Vec<u8>, String> {
    if daftar.is_empty() {
        return Err("Tidak ada skin untuk disimpan ke cache lokal.".to_owned());
    }
    if daftar.len() > MAKS_JUMLAH_SKIN {
        return Err(format!(
            "Terlalu banyak skin untuk cache lokal ({}, maks {MAKS_JUMLAH_SKIN}).",
            daftar.len()
        ));
    }
    let mut buf = Vec::with_capacity(16 + daftar.len() * (PANJANG_RGBA_SKIN + 128));
    buf.extend_from_slice(MAGIC_CACHE_SKIN);
    buf.extend_from_slice(&(daftar.len() as u32).to_le_bytes());
    for skin in daftar {
        if skin.rgba.len() != PANJANG_RGBA_SKIN {
            return Err(format!(
                "Skin \"{}\" belum ternormalisasi 64x64, tidak bisa di-cache.",
                skin.nama
            ));
        }
        let nama = nama_tampil_bersih(&skin.nama);
        buf.extend_from_slice(&(nama.len() as u16).to_le_bytes());
        buf.extend_from_slice(nama.as_bytes());
        buf.push(match skin.model {
            ModelSkin::Classic => 0,
            ModelSkin::Slim => 1,
        });
        // Alpha base dinormalisasi 255 juga di cache; overlay utuh.
        let mut rgba = skin.rgba.clone();
        paksa_alpha_base(&mut rgba);
        buf.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
        buf.extend_from_slice(&rgba);
    }
    let crc = crc32(&buf);
    buf.extend_from_slice(&crc.to_le_bytes());
    Ok(buf)
}

/// Parse balik bytes cache lokal. Aman terhadap data rusak/
/// terpotong/diutak-atik: magic, CRC, batas jumlah/ukuran, dan
/// validasi base semuanya diperiksa; tidak pernah panik.
pub fn cache_skin_dari_bytes(data: &[u8]) -> Result<Vec<SkinImpor>, String> {
    let rusak = || "Cache skin lokal rusak; impor ulang skin dari berkasmu.".to_owned();
    if data.len() < 8 + 4 + 4 || &data[..8] != MAGIC_CACHE_SKIN {
        return Err(rusak());
    }
    if data.len() > 16 + MAKS_JUMLAH_SKIN * (PANJANG_RGBA_SKIN + 512) {
        return Err(rusak());
    }
    let (isi, crc_bytes) = data.split_at(data.len() - 4);
    if crc32(isi) != u32::from_le_bytes(crc_bytes.try_into().map_err(|_| rusak())?) {
        return Err(rusak());
    }
    let mut pos = 8usize;
    let jumlah = u32le(isi, pos).map_err(|_| rusak())? as usize;
    pos += 4;
    if jumlah == 0 || jumlah > MAKS_JUMLAH_SKIN {
        return Err(rusak());
    }
    let mut hasil = Vec::with_capacity(jumlah);
    for _ in 0..jumlah {
        let panjang_nama = u16le(isi, pos).map_err(|_| rusak())? as usize;
        pos += 2;
        if panjang_nama == 0 || panjang_nama > MAKS_PANJANG_NAMA * 4 {
            return Err(rusak());
        }
        let nama_bytes = isi.get(pos..pos + panjang_nama).ok_or_else(rusak)?;
        let nama = String::from_utf8(nama_bytes.to_vec()).map_err(|_| rusak())?;
        pos += panjang_nama;
        let model = match isi.get(pos).copied().ok_or_else(rusak)? {
            0 => ModelSkin::Classic,
            1 => ModelSkin::Slim,
            _ => return Err(rusak()),
        };
        pos += 1;
        let panjang_rgba = u32le(isi, pos).map_err(|_| rusak())? as usize;
        pos += 4;
        if panjang_rgba != PANJANG_RGBA_SKIN {
            return Err(rusak());
        }
        let mut rgba = isi.get(pos..pos + panjang_rgba).ok_or_else(rusak)?.to_vec();
        pos += panjang_rgba;
        validasi_base(&rgba, Some(&nama)).map_err(|_| rusak())?;
        // Cache lama/buatan tangan dengan alpha base 0 tetap tidak
        // berlubang; overlay dipertahankan.
        paksa_alpha_base(&mut rgba);
        hasil.push(SkinImpor {
            nama: nama_tampil_bersih(&nama),
            model,
            lebar: UKURAN_SKIN,
            tinggi: UKURAN_SKIN,
            rgba,
        });
    }
    if pos != isi.len() {
        return Err(rusak());
    }
    Ok(hasil)
}

// --- Native (EXE/desktop): jalur, folder, deteksi, dialog ---

#[cfg(not(target_arch = "wasm32"))]
fn nama_berkas(jalur: &Path) -> String {
    jalur
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "skin lokal".to_owned())
}

/// Impor skin dari jalur pilihan pengguna (native):
///
/// - berkas `.png` -> satu skin; `.zip`/`.mcpack` -> isi paket
///   (format dikenali dari isi berkas, bukan hanya ekstensi);
/// - folder -> semua PNG/zip/mcpack di dalamnya, rekursif maks
///   kedalaman 6 dan 2000 folder, melewati `saves`, `logs`,
///   `screenshots`, `crash-reports`, `.git`, `node_modules`,
///   `backups`, `debug`, dan symlink folder (anti putaran).
///
/// Hasil diurutkan, nama dibuat unik, maks [`MAKS_JUMLAH_SKIN`].
/// Berkas rusak di dalam folder dilewati bila ada skin valid lain;
/// bila tidak ada satu pun, error menjelaskan kegagalan pertama.
#[cfg(not(target_arch = "wasm32"))]
pub fn impor_skin_dari_jalur(jalur: &Path) -> Result<Vec<SkinImpor>, String> {
    if jalur.is_file() {
        let meta = std::fs::metadata(jalur)
            .map_err(|e| format!("Tidak bisa membaca {}: {e}", nama_berkas(jalur)))?;
        if meta.len() > MAKS_UKURAN_PAKET as u64 {
            return Err(format!(
                "Berkas {} terlalu besar (maks 64 MB).",
                nama_berkas(jalur)
            ));
        }
        let data = std::fs::read(jalur)
            .map_err(|e| format!("Tidak bisa membaca {}: {e}", nama_berkas(jalur)))?;
        return parse_paket_skin(&data, &nama_berkas(jalur));
    }
    if !jalur.is_dir() {
        return Err(format!(
            "Jalur {} tidak ditemukan. Pilih berkas PNG/zip/mcpack skin \
             atau folder berisi skin.",
            nama_berkas(jalur)
        ));
    }
    // Kumpulkan berkas kandidat dulu agar urutan deterministik.
    let mut berkas: Vec<PathBuf> = Vec::new();
    let mut antre: Vec<(PathBuf, usize)> = vec![(jalur.to_path_buf(), 0)];
    let mut dikunjungi = 0usize;
    while let Some((folder, kedalaman)) = antre.pop() {
        dikunjungi += 1;
        if dikunjungi > 2000 {
            break;
        }
        let Ok(isi) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entri in isi.flatten() {
            let path = entri.path();
            let nama = entri.file_name().to_string_lossy().to_lowercase();
            let tipe = entri.file_type().ok();
            let folder_asli = tipe.as_ref().is_some_and(|t| t.is_dir());
            if folder_asli {
                if kedalaman < 6
                    && !matches!(
                        nama.as_str(),
                        "saves"
                            | "logs"
                            | "screenshots"
                            | "crash-reports"
                            | ".git"
                            | "node_modules"
                            | "backups"
                            | "debug"
                    )
                {
                    antre.push((path, kedalaman + 1));
                }
            } else if path.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("png")
                    || e.eq_ignore_ascii_case("zip")
                    || e.eq_ignore_ascii_case("mcpack")
            }) && !nama_ikon_paket(&nama)
            {
                berkas.push(path);
            }
        }
    }
    berkas.sort();
    let mut hasil = Vec::new();
    let mut galat_pertama: Option<String> = None;
    for path in berkas {
        if hasil.len() >= MAKS_JUMLAH_SKIN * 4 {
            break;
        }
        let ukuran = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if ukuran > MAKS_UKURAN_PAKET as u64 {
            continue;
        }
        match std::fs::read(&path)
            .map_err(|e| format!("Tidak bisa membaca {}: {e}", nama_berkas(&path)))
            .and_then(|data| parse_paket_skin(&data, &nama_berkas(&path)))
        {
            Ok(mut daftar) => hasil.append(&mut daftar),
            Err(galat) => {
                if galat_pertama.is_none() {
                    galat_pertama = Some(galat);
                }
            }
        }
    }
    if hasil.is_empty() {
        return Err(galat_pertama.unwrap_or_else(|| {
            format!(
                "Di folder {} tidak ditemukan PNG skin 64x64/64x32, \
                 zip skin, atau .mcpack.",
                nama_berkas(jalur)
            )
        }));
    }
    Ok(urut_dan_dedupe(hasil))
}

/// Satu kandidat sumber skin lokal yang terdeteksi ada di perangkat.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct KandidatSkinLokal {
    /// Label ramah untuk UI, mis. "Folder skin Horizon".
    pub label: String,
    /// Jalur folder/berkasnya (untuk [`impor_skin_dari_jalur`]).
    pub jalur: PathBuf,
}

/// Kandidat jalur skin lokal yang umum, urut prioritas: env
/// `EW_SKIN_PATH`, berkas petunjuk `skin-lokal.txt` di samping game
/// (satu jalur per baris, `#` komentar — alternatif untuk UI yang
/// tidak punya dialog folder), folder `skins`/`skinpacks` di
/// samping game, lalu lokasi umum Horizon/`.minecraft`/Bedrock.
/// Hanya jalur; keberadaan diperiksa [`deteksi_skin_lokal`].
#[cfg(not(target_arch = "wasm32"))]
pub fn kandidat_skin_lokal(folder_app: &Path) -> Vec<PathBuf> {
    let mut hasil: Vec<PathBuf> = Vec::new();
    let mut tambah = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !hasil.contains(&p) {
            hasil.push(p);
        }
    };
    if let Ok(nilai) = std::env::var("EW_SKIN_PATH") {
        if !nilai.trim().is_empty() {
            tambah(PathBuf::from(nilai.trim()));
        }
    }
    if let Ok(isi) = std::fs::read_to_string(folder_app.join("skin-lokal.txt")) {
        for baris in isi.lines() {
            let baris = baris.trim().trim_matches('"');
            if !baris.is_empty() && !baris.starts_with('#') {
                tambah(PathBuf::from(baris));
            }
        }
    }
    tambah(folder_app.join("skins"));
    tambah(folder_app.join("skinpacks"));
    // Windows: %APPDATA% rumah .minecraft dan horizon.
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(basis) = std::env::var(var) {
            let basis = PathBuf::from(basis);
            tambah(basis.join("horizon").join("assets").join("skins"));
            tambah(basis.join("horizon").join("skins"));
            tambah(basis.join("horizon").join("skinpacks"));
            tambah(basis.join("horizon-launcher").join("skins"));
            tambah(basis.join(".minecraft").join("skins"));
            tambah(basis.join(".minecraft").join("skinpacks"));
        }
    }
    // Bedrock Windows (UWP): Packages/Microsoft.Minecraft*/.../skin_packs.
    if let Ok(lokal) = std::env::var("LOCALAPPDATA") {
        let packages = PathBuf::from(lokal).join("Packages");
        if let Ok(isi) = std::fs::read_dir(&packages) {
            for entri in isi.flatten() {
                let nama = entri.file_name().to_string_lossy().to_lowercase();
                if nama.starts_with("microsoft.minecraft") {
                    tambah(
                        entri
                            .path()
                            .join("LocalState")
                            .join("games")
                            .join("com.mojang")
                            .join("skin_packs"),
                    );
                }
            }
        }
    }
    if let Ok(profil) = std::env::var("USERPROFILE") {
        let profil = PathBuf::from(profil);
        let roaming = profil.join("AppData").join("Roaming");
        tambah(roaming.join("horizon").join("assets").join("skins"));
        tambah(roaming.join(".minecraft").join("skins"));
        tambah(
            profil
                .join("Documents")
                .join("games")
                .join("com.mojang")
                .join("skin_packs"),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        tambah(home.join(".minecraft").join("skins"));
        tambah(home.join(".minecraft").join("skinpacks"));
        tambah(
            home.join(".local")
                .join("share")
                .join("horizon")
                .join("assets")
                .join("skins"),
        );
        tambah(
            home.join(".local")
                .join("share")
                .join("horizon")
                .join("skins"),
        );
        tambah(
            home.join("Library")
                .join("Application Support")
                .join("minecraft")
                .join("skins"),
        );
        tambah(
            home.join("Library")
                .join("Application Support")
                .join("horizon")
                .join("skins"),
        );
        tambah(home.join("games").join("com.mojang").join("skin_packs"));
    }
    hasil
}

#[cfg(not(target_arch = "wasm32"))]
fn label_kandidat_skin(jalur: &Path) -> String {
    let normal = jalur.to_string_lossy().replace('\\', "/").to_lowercase();
    if normal.contains("skin_packs") || normal.contains("com.mojang") {
        "Skin pack Bedrock (com.mojang)".to_owned()
    } else if normal.contains("horizon") {
        "Folder skin Horizon".to_owned()
    } else if normal.contains(".minecraft") || normal.contains("/minecraft/") {
        "Folder skin .minecraft".to_owned()
    } else if normal.ends_with("/skinpacks") {
        "Folder skinpacks".to_owned()
    } else if normal.ends_with("/skins") {
        "Folder skins".to_owned()
    } else {
        nama_berkas(jalur)
    }
}

/// Kandidat skin lokal yang benar-benar ada di perangkat pengguna.
/// Hanya memeriksa keberadaan jalur dan memberi label — tidak
/// membaca/menyalin isi skin apa pun. UI menampilkan daftar ini,
/// pengguna memilih, lalu koordinator memanggil
/// [`impor_skin_dari_jalur`] pada jalur terpilih.
#[cfg(not(target_arch = "wasm32"))]
pub fn deteksi_skin_lokal(folder_app: &Path) -> Vec<KandidatSkinLokal> {
    kandidat_skin_lokal(folder_app)
        .into_iter()
        .filter(|p| p.exists())
        .map(|jalur| KandidatSkinLokal {
            label: label_kandidat_skin(&jalur),
            jalur,
        })
        .collect()
}

/// Jalur cache skin lokal di samping berkas simpanan game.
#[cfg(not(target_arch = "wasm32"))]
pub fn jalur_cache_skin(folder_app: &Path) -> PathBuf {
    folder_app.join("entrepreneur-world-skin-cache.bin")
}

/// Simpan cache skin lokal (gagal menulis tidak fatal).
#[cfg(not(target_arch = "wasm32"))]
pub fn simpan_cache_skin(folder_app: &Path, daftar: &[SkinImpor]) {
    if let Ok(bytes) = cache_skin_ke_bytes(daftar) {
        let _ = std::fs::write(jalur_cache_skin(folder_app), bytes);
    }
}

/// Muat cache skin lokal bila ada dan valid.
#[cfg(not(target_arch = "wasm32"))]
pub fn muat_cache_skin(folder_app: &Path) -> Result<Vec<SkinImpor>, String> {
    let data = std::fs::read(jalur_cache_skin(folder_app))
        .map_err(|_| "Belum ada cache skin lokal.".to_owned())?;
    cache_skin_dari_bytes(&data)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn hapus_cache_skin(folder_app: &Path) {
    let _ = std::fs::remove_file(jalur_cache_skin(folder_app));
}

/// Dialog pilih berkas skin native (PNG/zip/mcpack).
/// `Ok(None)` = pengguna membatalkan, `Err` = dialog tidak tersedia
/// di platform ini (UI menjelaskan alternatif `skin-lokal.txt` /
/// deteksi otomatis). Tidak pernah panik.
#[cfg(not(target_arch = "wasm32"))]
pub fn pilih_skin_dialog() -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        dialog_berkas_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        dialog_unix(false)
    }
}

/// Dialog pilih folder skin native (Windows `SHBrowseForFolderW`,
/// unix `zenity --directory` bila terpasang). Semantik hasil sama
/// dengan [`pilih_skin_dialog`].
#[cfg(not(target_arch = "wasm32"))]
pub fn pilih_folder_skin_dialog() -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        dialog_folder_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        dialog_unix(true)
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "windows")))]
fn dialog_unix(folder: bool) -> Result<Option<PathBuf>, String> {
    let mut perintah = std::process::Command::new("zenity");
    perintah.args([
        "--file-selection",
        if folder {
            "--title=Pilih folder berisi skin milikmu"
        } else {
            "--title=Pilih skin milikmu (PNG/zip/mcpack)"
        },
    ]);
    if folder {
        perintah.arg("--directory");
    } else {
        perintah.arg("--file-filter=Skin | *.png *.zip *.mcpack");
    }
    match perintah.output() {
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
             berkas/folder skin-mu di skin-lokal.txt di samping game, \
             lalu coba lagi."
                .to_owned(),
        ),
    }
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn lebar_windows(teks: &str) -> Vec<u16> {
    teks.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn dialog_berkas_windows() -> Result<Option<PathBuf>, String> {
    // GetOpenFileNameW (comdlg32) langsung via FFI agar EXE tetap
    // satu berkas tanpa dependensi dialog tambahan (pola sama
    // dengan asset_lokal.rs).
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
    let filter = lebar_windows(
        "Skin (PNG/zip/mcpack) (*.png;*.zip;*.mcpack)\0*.png;*.zip;*.mcpack\0\
         Semua berkas (*.*)\0*.*\0",
    );
    let judul = lebar_windows("Pilih skin milikmu (hanya dibaca lokal)");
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
    // SAFETY: struktur diinisialisasi penuh, buffer hidup selama
    // panggilan, filter/judul NUL-terminated UTF-16.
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

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn dialog_folder_windows() -> Result<Option<PathBuf>, String> {
    // SHBrowseForFolderW (shell32) + SHGetPathFromIDListW; PIDL
    // dibebaskan dengan CoTaskMemFree (ole32).
    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut std::ffi::c_void,
        pidl_root: *const std::ffi::c_void,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: *mut std::ffi::c_void,
        l_param: isize,
        i_image: i32,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
        fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, path: *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut std::ffi::c_void, coinit: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut std::ffi::c_void);
    }
    // COINIT_APARTMENTTHREADED; hasil S_FALSE (sudah terinisialisasi)
    // tetap harus diimbangi CoUninitialize, RPC_E_CHANGED_MODE tidak.
    // SAFETY: panggilan COM standar tanpa argumen kepemilikan.
    let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), 0x2) };
    let perlu_uninit = hr >= 0;
    let judul = lebar_windows("Pilih folder berisi skin milikmu (hanya dibaca lokal)");
    let mut nama_tampil = vec![0u16; 260];
    let mut bi = BrowseInfoW {
        hwnd_owner: std::ptr::null_mut(),
        pidl_root: std::ptr::null(),
        psz_display_name: nama_tampil.as_mut_ptr(),
        lpsz_title: judul.as_ptr(),
        // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
        ul_flags: 0x0000_0001 | 0x0000_0040,
        lpfn: std::ptr::null_mut(),
        l_param: 0,
        i_image: 0,
    };
    // SAFETY: struktur diinisialisasi penuh; buffer/judul hidup
    // selama panggilan.
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    let hasil = if pidl.is_null() {
        Ok(None) // dibatalkan pengguna
    } else {
        let mut buffer = vec![0u16; 32_768];
        // SAFETY: pidl valid dari SHBrowseForFolderW, buffer cukup
        // besar untuk jalur panjang; pidl dibebaskan setelahnya.
        let ok = unsafe { SHGetPathFromIDListW(pidl, buffer.as_mut_ptr()) };
        unsafe { CoTaskMemFree(pidl) };
        if ok == 0 {
            Err("Folder terpilih tidak bisa dibaca jalurnya.".to_owned())
        } else {
            let panjang = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
            let jalur = String::from_utf16_lossy(&buffer[..panjang]);
            Ok(if jalur.is_empty() {
                None
            } else {
                Some(PathBuf::from(jalur))
            })
        }
    };
    if perlu_uninit {
        // SAFETY: mengimbangi CoInitializeEx yang berhasil di atas.
        unsafe { CoUninitialize() };
    }
    hasil
}

#[cfg(test)]
mod uji {
    use super::*;
    use std::io::Write;

    /// PNG dummy orisinal buatan test (gradasi/penanda sendiri,
    /// BUKAN skin Mojang/pihak lain): RGBA 8-bit, zlib via flate2.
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
            mentah.push(0u8);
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
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(b"IHDR", &ihdr, &mut png);
        chunk(b"IDAT", &idat, &mut png);
        chunk(b"IEND", &[], &mut png);
        png
    }

    fn png_dari_rgba(lebar: u32, tinggi: u32, rgba: &[u8]) -> Vec<u8> {
        png_dummy(lebar, tinggi, |x, y| {
            let i = ((y * lebar + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        })
    }

    fn atur(rgba: &mut [u8], lebar: u32, x: u32, y: u32, warna: [u8; 4]) {
        let i = ((y * lebar + x) * 4) as usize;
        rgba[i..i + 4].copy_from_slice(&warna);
    }

    fn kosongkan(rgba: &mut [u8], x: u32, y: u32, lebar: u32, tinggi: u32) {
        for dy in 0..tinggi {
            for dx in 0..lebar {
                atur(rgba, UKURAN_SKIN, x + dx, y + dy, [0, 0, 0, 0]);
            }
        }
    }

    /// Skin classic fixture: gradasi opak di semua piksel.
    fn rgba_classic() -> Vec<u8> {
        let mut rgba = vec![0u8; PANJANG_RGBA_SKIN];
        for y in 0..UKURAN_SKIN {
            for x in 0..UKURAN_SKIN {
                atur(
                    &mut rgba,
                    UKURAN_SKIN,
                    x,
                    y,
                    [(x * 4) as u8, (y * 4) as u8, 128, 255],
                );
            }
        }
        rgba
    }

    /// Skin slim fixture: opak kecuali area tak terpakai lengan slim.
    fn rgba_slim() -> Vec<u8> {
        let mut rgba = rgba_classic();
        for (u, v) in [(40, 16), (40, 32), (32, 48), (48, 48)] {
            kosongkan(&mut rgba, u + 10, v, 6, 4);
            kosongkan(&mut rgba, u + 14, v + 4, 2, 12);
        }
        rgba
    }

    fn png_classic() -> Vec<u8> {
        png_dari_rgba(64, 64, &rgba_classic())
    }

    fn png_slim() -> Vec<u8> {
        png_dari_rgba(64, 64, &rgba_slim())
    }

    /// Zip fixture buatan sendiri (stored + deflate).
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
            lokal.extend_from_slice(&[0; 4]);
            lokal.extend_from_slice(&crc.to_le_bytes());
            lokal.extend_from_slice(&(kompres.len() as u32).to_le_bytes());
            lokal.extend_from_slice(&(isi.len() as u32).to_le_bytes());
            lokal.extend_from_slice(&(nama.len() as u16).to_le_bytes());
            lokal.extend_from_slice(&0u16.to_le_bytes());
            lokal.extend_from_slice(nama.as_bytes());
            lokal.extend_from_slice(&kompres);

            pusat.extend_from_slice(b"PK\x01\x02");
            pusat.extend_from_slice(&20u16.to_le_bytes());
            pusat.extend_from_slice(&20u16.to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes());
            pusat.extend_from_slice(&metode.to_le_bytes());
            pusat.extend_from_slice(&[0; 4]);
            pusat.extend_from_slice(&crc.to_le_bytes());
            pusat.extend_from_slice(&(kompres.len() as u32).to_le_bytes());
            pusat.extend_from_slice(&(isi.len() as u32).to_le_bytes());
            pusat.extend_from_slice(&(nama.len() as u16).to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes());
            pusat.extend_from_slice(&0u16.to_le_bytes());
            pusat.extend_from_slice(&0u32.to_le_bytes());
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
    fn png_classic_dan_slim() {
        let classic = parse_png_skin(&png_classic(), "folder/skin-ku.png").unwrap();
        assert_eq!(classic.nama, "skin-ku");
        assert_eq!(classic.model, ModelSkin::Classic);
        assert_eq!((classic.lebar, classic.tinggi), (64, 64));
        assert_eq!(classic.rgba.len(), PANJANG_RGBA_SKIN);
        assert_eq!(classic.piksel(8, 8), Some([32, 32, 128, 255]));
        assert_eq!(classic.model.label_pendek(), "Klasik");
        assert_eq!(classic.model.lawan(), ModelSkin::Slim);
        assert_eq!(classic.model.lebar_lengan(), 4);

        let slim = parse_png_skin(&png_slim(), "ramping.png").unwrap();
        assert_eq!(slim.model, ModelSkin::Slim);
        assert_eq!(slim.model.lebar_lengan(), 3);
        assert!(slim.model.label().contains("Slim"));
        // Tebakan langsung dari piksel mentah.
        assert_eq!(tebak_model(&rgba_slim()), ModelSkin::Slim);
        assert_eq!(tebak_model(&rgba_classic()), ModelSkin::Classic);
        assert_eq!(tebak_model(&[]), ModelSkin::Classic);
        // Toggle UI mengganti model tanpa mengubah piksel.
        let diganti = slim.clone().dengan_model(ModelSkin::Classic);
        assert_eq!(diganti.model, ModelSkin::Classic);
        assert_eq!(diganti.rgba, slim.rgba);
    }

    #[test]
    fn overlay_transparan_dan_alpha_base_nol_jadi_opak() {
        // Base: RGB ada tetapi alpha 0 di semua muka base.
        // Overlay: transparan penuh.
        let mut rgba = vec![0u8; PANJANG_RGBA_SKIN];
        for kotak in KOTAK_BASE {
            for (x, y, lebar, tinggi) in semua_muka(kotak) {
                for dy in 0..tinggi {
                    for dx in 0..lebar {
                        atur(&mut rgba, 64, x + dx, y + dy, [200, 100, 50, 0]);
                    }
                }
            }
        }
        let skin = parse_png_skin(&png_dari_rgba(64, 64, &rgba), "hantu.png").unwrap();
        // RGB base terisi di kolom lengan classic -> ditebak Classic.
        assert_eq!(skin.model, ModelSkin::Classic);
        // Alpha base dipaksa 255 (Java), RGB dipertahankan.
        assert_eq!(skin.piksel(8, 8), Some([200, 100, 50, 255])); // wajah
        assert_eq!(skin.piksel(55, 20).unwrap()[3], 255); // belakang lengan kanan
        assert_eq!(skin.piksel(20, 52).unwrap()[3], 255); // depan kaki kiri
                                                          // Overlay tetap transparan: topi, jacket, sleeve, pants.
        assert_eq!(skin.piksel(40, 8).unwrap()[3], 0);
        assert_eq!(skin.piksel(20, 36).unwrap()[3], 0);
        assert_eq!(skin.piksel(44, 36).unwrap()[3], 0);
        assert_eq!(skin.piksel(4, 36).unwrap()[3], 0);
        assert_eq!(skin.piksel(4, 52).unwrap()[3], 0);

        // Overlay setengah transparan dipertahankan apa adanya.
        let mut rgba2 = rgba_classic();
        kosongkan(&mut rgba2, 32, 0, 32, 16); // topi kosong
        atur(&mut rgba2, 64, 40, 8, [10, 20, 30, 128]);
        let skin2 = parse_png_skin(&png_dari_rgba(64, 64, &rgba2), "topi.png").unwrap();
        assert_eq!(skin2.piksel(40, 8), Some([10, 20, 30, 128]));
        assert_eq!(skin2.model, ModelSkin::Classic);

        // Cache: skin buatan tangan alpha base 0 -> muat jadi opak,
        // overlay tetap transparan.
        let manual = SkinImpor {
            nama: "Manual".to_owned(),
            model: ModelSkin::Classic,
            lebar: 64,
            tinggi: 64,
            rgba: rgba.clone(),
        };
        let bytes = cache_skin_ke_bytes(&[manual]).unwrap();
        let kembali = cache_skin_dari_bytes(&bytes).unwrap();
        assert_eq!(kembali[0].piksel(8, 8), Some([200, 100, 50, 255]));
        assert_eq!(kembali[0].piksel(40, 8).unwrap()[3], 0);
    }

    #[test]
    fn legacy_64x32_mirror_per_muka() {
        // Legacy opak polos + penanda unik per muka kaki kanan.
        let mut rgba = vec![0u8; 64 * 32 * 4];
        for y in 0..32 {
            for x in 0..64 {
                atur(&mut rgba, 64, x, y, [10, 20, 30, 255]);
            }
        }
        // Overlay kepala (topi) penanda setengah transparan.
        atur(&mut rgba, 64, 40, 8, [1, 2, 3, 128]);
        // Kaki kanan origin (0,16): barat (0,20), depan (4,20),
        // timur (8,20), belakang (12,20), atas (4,16).
        atur(&mut rgba, 64, 0, 20, [101, 0, 0, 255]); // barat kiri-atas
        atur(&mut rgba, 64, 4, 20, [102, 0, 0, 255]); // depan kiri-atas
        atur(&mut rgba, 64, 8, 20, [103, 0, 0, 255]); // timur kiri-atas
        atur(&mut rgba, 64, 12, 20, [104, 0, 0, 255]); // belakang kiri-atas
        atur(&mut rgba, 64, 4, 16, [105, 0, 0, 255]); // atas kiri-atas
                                                      // Lengan kanan origin (40,16): depan (44,20).
        atur(&mut rgba, 64, 44, 20, [106, 0, 0, 255]);

        let skin = parse_png_skin(&png_dari_rgba(64, 32, &rgba), "lama.png").unwrap();
        assert_eq!(skin.model, ModelSkin::Classic);
        assert_eq!((skin.lebar, skin.tinggi), (64, 64));
        // Topi dipertahankan termasuk alpha overlay.
        assert_eq!(skin.piksel(40, 8), Some([1, 2, 3, 128]));
        // Kaki kiri origin (16,48): barat x16..19, depan x20..23,
        // timur x24..27, belakang x28..31, atas y48..51.
        // Barat kiri = cermin timur kanan (103): lokal (0,0)->(3,0).
        assert_eq!(skin.piksel(19, 52).unwrap()[0], 103);
        // Timur kiri = cermin barat kanan (101).
        assert_eq!(skin.piksel(27, 52).unwrap()[0], 101);
        // Depan tetap depan, di-flip: 102 di (23,52).
        assert_eq!(skin.piksel(23, 52).unwrap()[0], 102);
        // Belakang tetap belakang, di-flip: 104 di (31,52).
        assert_eq!(skin.piksel(31, 52).unwrap()[0], 104);
        // Atas di-flip horizontal: 105 di (23,48).
        assert_eq!(skin.piksel(23, 48).unwrap()[0], 105);
        // Lengan kiri origin (32,48): depan x36..39, penanda 106
        // lokal (0,0) -> (3,0) = (39,52).
        assert_eq!(skin.piksel(39, 52).unwrap()[0], 106);
        // Overlay badan/lengan/kaki kosong transparan.
        assert_eq!(skin.piksel(20, 36).unwrap()[3], 0); // jacket
        assert_eq!(skin.piksel(44, 36).unwrap()[3], 0); // sleeve kanan
        assert_eq!(skin.piksel(4, 36).unwrap()[3], 0); // pants kanan
        assert_eq!(skin.piksel(4, 52).unwrap()[3], 0); // pants kiri
        assert_eq!(skin.piksel(52, 52).unwrap()[3], 0); // sleeve kiri
                                                        // Base hasil mirror alpha-nya opak.
        assert_eq!(skin.piksel(19, 52).unwrap()[3], 255);
    }

    #[test]
    fn hd_downscale_dan_ukuran_ditolak() {
        // HD 128x128: tiap texel classic jadi blok 2x2.
        let classic = rgba_classic();
        let hd = png_dummy(128, 128, |x, y| {
            let i = (((y / 2) * 64 + (x / 2)) * 4) as usize;
            [classic[i], classic[i + 1], classic[i + 2], classic[i + 3]]
        });
        let skin = parse_png_skin(&hd, "hd.png").unwrap();
        assert_eq!(skin.rgba, classic);
        assert_eq!(skin.model, ModelSkin::Classic);

        // HD legacy 128x64 -> modern 64x64.
        let hd_legacy = png_dummy(128, 64, |_, _| [60, 70, 80, 255]);
        let skin = parse_png_skin(&hd_legacy, "hd-lama.png").unwrap();
        assert_eq!((skin.lebar, skin.tinggi), (64, 64));
        assert_eq!(skin.piksel(20, 52), Some([60, 70, 80, 255])); // kaki kiri mirror
        assert_eq!(skin.piksel(20, 36).unwrap()[3], 0); // jacket kosong

        for (lebar, tinggi) in [(32, 32), (64, 48), (96, 96), (64, 128), (16, 16)] {
            let png = png_dummy(lebar, tinggi, |_, _| [1, 2, 3, 255]);
            let galat = parse_png_skin(&png, "salah.png").unwrap_err();
            assert!(
                galat.contains("tidak didukung"),
                "{lebar}x{tinggi}: {galat}"
            );
        }
        let galat = parse_png_skin(b"bukan png sama sekali", "x.png").unwrap_err();
        assert!(galat.contains("bukan PNG"), "{galat}");
        // Base seluruhnya kosong ditolak.
        let kosong = png_dummy(64, 64, |_, _| [0, 0, 0, 0]);
        let galat = parse_png_skin(&kosong, "kosong.png").unwrap_err();
        assert!(galat.contains("kosong"), "{galat}");
        // Badan terisi tetapi wajah kosong ditolak.
        let mut tanpa_wajah = rgba_classic();
        kosongkan(&mut tanpa_wajah, 8, 8, 8, 8);
        let galat = parse_png_skin(&png_dari_rgba(64, 64, &tanpa_wajah), "x.png").unwrap_err();
        assert!(galat.contains("kepala"), "{galat}");
        // normalisasi_rgba langsung: panjang data salah.
        assert!(normalisasi_rgba(64, 64, &[0u8; 10]).is_err());
    }

    #[test]
    fn zip_multi_skin_dedupe_dan_zip_slip() {
        let zip = buat_zip(&[
            ("b/skin.png", png_classic(), true),
            ("a/skin.png", png_classic(), false),
            ("pahlawan.png", png_slim(), true),
            // Ikon paket & PNG non-skin dilewati.
            (
                "pack_icon.png",
                png_dummy(256, 256, |_, _| [9, 9, 9, 255]),
                false,
            ),
            (
                "gambar/lain.png",
                png_dummy(16, 16, |_, _| [9, 9, 9, 255]),
                false,
            ),
            // Zip-slip harus diabaikan walau isinya skin valid.
            ("../jahat.png", png_classic(), false),
            ("/absolut.png", png_classic(), false),
            ("readme.txt", b"halo".to_vec(), false),
        ]);
        let hasil = parse_paket_skin(&zip, "paket.zip").unwrap();
        let nama: Vec<&str> = hasil.iter().map(|s| s.nama.as_str()).collect();
        assert_eq!(nama, ["pahlawan", "skin", "skin (2)"]);
        assert_eq!(hasil[0].model, ModelSkin::Slim);
        assert_eq!(hasil[1].model, ModelSkin::Classic);

        // PNG tunggal lewat parse_paket_skin juga bisa.
        let satu = parse_paket_skin(&png_slim(), "satu.png").unwrap();
        assert_eq!(satu.len(), 1);
        assert_eq!(satu[0].model, ModelSkin::Slim);

        // Batas jumlah: 70 skin -> 64 pertama setelah urut nama.
        let banyak: Vec<(String, Vec<u8>, bool)> = (0..70)
            .map(|i| (format!("skin{i:02}.png"), png_classic(), true))
            .collect();
        let entri: Vec<(&str, Vec<u8>, bool)> = banyak
            .iter()
            .map(|(n, isi, d)| (n.as_str(), isi.clone(), *d))
            .collect();
        let hasil = parse_paket_skin(&buat_zip(&entri), "banyak.zip").unwrap();
        assert_eq!(hasil.len(), MAKS_JUMLAH_SKIN);
        assert_eq!(hasil[0].nama, "skin00");
    }

    #[test]
    fn mcpack_skins_json_classic_slim_dan_lang() {
        let skins_json = br#"{
            "serialize_name": "paket_fixture",
            "localization_name": "skin.paket_fixture.nama",
            "skins": [
                {
                    "localization_name": "skin.paket_fixture.pahlawan",
                    "geometry": "geometry.humanoid.customSlim",
                    "texture": "textures/pahlawan.png",
                    "type": "free"
                },
                {
                    "localization_name": "skin.paket_fixture.klasik",
                    "geometry": "geometry.humanoid.custom",
                    "texture": "textures/klasik",
                    "type": "free"
                }
            ]
        }"#
        .to_vec();
        let manifest = br#"{
            "format_version": 1,
            "header": {"name": "skin.paket_fixture.nama",
                       "uuid": "00000000-0000-0000-0000-000000000000",
                       "version": [1, 0, 0]},
            "modules": [{"type": "skin_pack",
                         "uuid": "11111111-1111-1111-1111-111111111111",
                         "version": [1, 0, 0]}]
        }"#
        .to_vec();
        // skins.json di subfolder: texture/lang relatif terhadapnya.
        // Piksel sengaja berlawanan dengan geometry untuk membuktikan
        // geometry eksplisit menang atas tebakan piksel.
        let mcpack = buat_zip(&[
            ("paket/skins.json", skins_json, true),
            ("paket/manifest.json", manifest, false),
            (
                "paket/texts/en_US.lang",
                b"skin.paket_fixture.nama=Paket Fixture\n\
                  skin.paket_fixture.pahlawan=Pahlawan Keren\n"
                    .to_vec(),
                false,
            ),
            ("paket/textures/pahlawan.png", png_classic(), true),
            ("paket/textures/klasik.png", png_slim(), true),
            (
                "paket/pack_icon.png",
                png_dummy(256, 256, |_, _| [0, 0, 0, 255]),
                false,
            ),
        ]);
        let hasil = parse_paket_skin(&mcpack, "fixture.mcpack").unwrap();
        assert_eq!(hasil.len(), 2);
        // Urut nama: "Klasik" (dari kunci lokalisasi) lalu lang.
        assert_eq!(hasil[0].nama, "Klasik");
        assert_eq!(hasil[0].model, ModelSkin::Classic);
        assert_eq!(hasil[1].nama, "Pahlawan Keren");
        assert_eq!(hasil[1].model, ModelSkin::Slim);

        // Geometry alex -> slim; tanpa geometry -> tebakan piksel.
        let skins_json2 = br#"{"skins":[
            {"localization_name":"skin.x.alex","geometry":"geometry.humanoid.alex",
             "texture":"a.png"},
            {"localization_name":"skin.x.tebak","texture":"b.png"}
        ]}"#
        .to_vec();
        let mcpack2 = buat_zip(&[
            ("skins.json", skins_json2, false),
            ("a.png", png_classic(), false),
            ("b.png", png_slim(), false),
        ]);
        let hasil = parse_paket_skin(&mcpack2, "x.mcpack").unwrap();
        assert_eq!(hasil[0].nama, "Alex");
        assert_eq!(hasil[0].model, ModelSkin::Slim);
        assert_eq!(hasil[1].nama, "Tebak");
        assert_eq!(hasil[1].model, ModelSkin::Slim);
    }

    #[test]
    fn galat_paket_jelas() {
        assert!(parse_paket_skin(b"bukan zip", "x.zip").is_err());
        assert!(parse_paket_skin(&[], "x.zip").is_err());
        let kosong = buat_zip(&[("readme.txt", b"halo".to_vec(), false)]);
        let galat = parse_paket_skin(&kosong, "x.zip").unwrap_err();
        assert!(galat.contains("tidak berisi"), "{galat}");
        // Zip terpotong.
        let zip = buat_zip(&[("skin.png", png_classic(), true)]);
        assert!(parse_paket_skin(&zip[..zip.len() / 2], "x.zip").is_err());
        // CRC rusak: balik satu byte data PNG stored.
        let mut rusak = buat_zip(&[("skin.png", png_classic(), false)]);
        let posisi = rusak
            .windows(8)
            .position(|w| w == b"\x89PNG\r\n\x1a\n")
            .unwrap();
        rusak[posisi + 40] ^= 0xFF;
        let galat = parse_paket_skin(&rusak, "x.zip").unwrap_err();
        assert!(galat.contains("CRC"), "{galat}");
        // skins.json rusak / texture hilang / jalur berbahaya.
        let json_rusak = buat_zip(&[("skins.json", b"{bukan json".to_vec(), false)]);
        let galat = parse_paket_skin(&json_rusak, "x.mcpack").unwrap_err();
        assert!(galat.contains("skins.json rusak"), "{galat}");
        let hilang = buat_zip(&[(
            "skins.json",
            br#"{"skins":[{"localization_name":"skin.x.a","texture":"tidak-ada.png"}]}"#.to_vec(),
            false,
        )]);
        let galat = parse_paket_skin(&hilang, "x.mcpack").unwrap_err();
        assert!(galat.contains("tidak ada di paket"), "{galat}");
        let berbahaya = buat_zip(&[
            (
                "skins.json",
                br#"{"skins":[{"localization_name":"skin.x.a","texture":"../a.png"}]}"#.to_vec(),
                false,
            ),
            ("a.png", png_classic(), false),
        ]);
        assert!(parse_paket_skin(&berbahaya, "x.mcpack").is_err());
    }

    #[test]
    fn cache_roundtrip_rusak_dan_batas() {
        let daftar = vec![
            parse_png_skin(&png_classic(), "satu.png").unwrap(),
            parse_png_skin(&png_slim(), "dua.png").unwrap(),
        ];
        let bytes = cache_skin_ke_bytes(&daftar).unwrap();
        let kembali = cache_skin_dari_bytes(&bytes).unwrap();
        assert_eq!(kembali, daftar);

        let mut rusak = bytes.clone();
        rusak[30] ^= 0xFF;
        assert!(cache_skin_dari_bytes(&rusak).is_err());
        assert!(cache_skin_dari_bytes(b"pendek").is_err());
        assert!(cache_skin_dari_bytes(&bytes[..bytes.len() - 10]).is_err());
        assert!(cache_skin_ke_bytes(&[]).is_err());
        let kebanyakan = vec![daftar[0].clone(); MAKS_JUMLAH_SKIN + 1];
        assert!(cache_skin_ke_bytes(&kebanyakan).is_err());
        let belum_normal = SkinImpor {
            nama: "X".to_owned(),
            model: ModelSkin::Classic,
            lebar: 64,
            tinggi: 64,
            rgba: vec![0u8; 16],
        };
        assert!(cache_skin_ke_bytes(&[belum_normal]).is_err());
    }

    #[test]
    fn nama_tampil_bersih_aman() {
        assert_eq!(nama_tampil_bersih("C:\\skin\\Pahlawan.PNG"), "Pahlawan");
        assert_eq!(nama_tampil_bersih("../../etc/passwd"), "passwd");
        assert_eq!(nama_tampil_bersih(""), "Skin impor");
        assert_eq!(nama_tampil_bersih(".png"), "Skin impor");
        assert_eq!(nama_tampil_bersih("  spasi   ganda .zip "), "spasi ganda");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn impor_folder_deteksi_dan_cache_native() {
        let dasar = std::env::temp_dir().join(format!(
            "ew-skin-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let skins = dasar.join("koleksi/sub");
        std::fs::create_dir_all(&skins).unwrap();
        std::fs::create_dir_all(dasar.join("koleksi/saves/dunia")).unwrap();
        std::fs::write(dasar.join("koleksi/utama.png"), png_classic()).unwrap();
        std::fs::write(skins.join("ramping.png"), png_slim()).unwrap();
        // Di saves/ harus dilewati; berkas rusak dilewati.
        std::fs::write(dasar.join("koleksi/saves/dunia/abaikan.png"), png_classic()).unwrap();
        std::fs::write(dasar.join("koleksi/rusak.png"), b"bukan png").unwrap();
        let mcpack = buat_zip(&[
            (
                "skins.json",
                br#"{"skins":[{"localization_name":"skin.x.dari_paket",
                    "geometry":"geometry.humanoid.customSlim",
                    "texture":"p.png"}]}"#
                    .to_vec(),
                true,
            ),
            ("p.png", png_classic(), true),
        ]);
        std::fs::write(dasar.join("koleksi/paket.mcpack"), &mcpack).unwrap();

        let hasil = impor_skin_dari_jalur(&dasar.join("koleksi")).unwrap();
        let nama: Vec<&str> = hasil.iter().map(|s| s.nama.as_str()).collect();
        assert_eq!(nama, ["Dari Paket", "ramping", "utama"]);
        assert_eq!(hasil[0].model, ModelSkin::Slim);
        // Berkas tunggal.
        let satu = impor_skin_dari_jalur(&dasar.join("koleksi/utama.png")).unwrap();
        assert_eq!(satu.len(), 1);
        assert!(impor_skin_dari_jalur(&dasar.join("tidak-ada")).is_err());

        // Deteksi: skin-lokal.txt + folder skins di samping app.
        let app = dasar.join("app");
        std::fs::create_dir_all(app.join("skins")).unwrap();
        std::fs::write(
            app.join("skin-lokal.txt"),
            format!("# komentar\n{}\n", dasar.join("koleksi").display()),
        )
        .unwrap();
        let terdeteksi = deteksi_skin_lokal(&app);
        assert!(
            terdeteksi.iter().any(|k| k.jalur == dasar.join("koleksi")),
            "{terdeteksi:?}"
        );
        assert!(
            terdeteksi.iter().any(|k| k.label == "Folder skins"),
            "{terdeteksi:?}"
        );

        // Cache native simpan/muat/hapus.
        simpan_cache_skin(&app, &hasil);
        assert_eq!(muat_cache_skin(&app).unwrap(), hasil);
        hapus_cache_skin(&app);
        assert!(muat_cache_skin(&app).is_err());

        let _ = std::fs::remove_dir_all(&dasar);
    }
}
