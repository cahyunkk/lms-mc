//! Engine voxel Entrepreneur World (Milestone 5).
//!
//! Arsitektur ini diport/adaptasi dari Horizon
//! (`https://github.com/tr4m0ryp/Minecraft-rust.git`, lisensi MIT untuk
//! karya aslinya; lihat `THIRD_PARTY_NOTICES.md` di root proyek):
//! - dunia disimpan sebagai blok dalam section/chunk 16x16
//!   (bandingkan `crates/horizon-client-render/src/chunk.rs` dan
//!   `mesher.rs` Horizon: section meshing dengan neighbour culling);
//! - mesh dibangun sekali per chunk, hanya muka yang terlihat yang
//!   dikeluarkan (face culling), dipisah bucket opak dan translusen
//!   (bandingkan `SectionMesh { solid, translucent, .. }` Horizon);
//! - pencahayaan per muka memakai faktor kardinal yang sama dengan
//!   `mesher/lighting.rs` Horizon (atas 1.0, bawah 0.5, utara/selatan
//!   0.8, barat/timur 0.6) ditambah ambient occlusion per vertex dari
//!   blok tetangga sudut (teknik smooth lighting/AO Horizon);
//! - tekstur memakai satu atlas sprite 16x16 (bandingkan atlas/array
//!   layer Horizon), tetapi seluruh pikselnya digambar prosedural di
//!   sini: tidak ada aset, tekstur, data, atau kode Mojang, dan tidak
//!   ada launcher/autentikasi Horizon yang dipakai.
//!
//! Horizon adalah client native wgpu yang sangat besar dan bergantung
//! pada aset dari salinan Minecraft pemain, sehingga crate-nya tidak
//! bisa ditempel langsung ke browser. Yang diport adalah arsitektur
//! dan teknik engine voxelnya ke target WebAssembly macroquad,
//! dengan dunia, tekstur, bangunan, dan gameplay orisinal
//! Entrepreneur World (simulasi usaha Samarinda).

use macroquad::prelude::*;
use std::collections::HashMap;

/// Ukuran section/chunk horizontal (blok), seperti section Horizon.
pub const CHUNK: i32 = 16;

/// Milestone 12: dunia diperluas 256x256 -> 512x512 (x/z -256..255),
/// tinggi 48 (y -8..39). Kota lama + misi tetap di koordinat semula
/// di tengah; distrik luar (desa, kampus, industri, pelabuhan,
/// satelit, sawah/kebun jauh, taman danau) menyebar di cincin luar
/// dan disambung jalan arteri + jalan cincin. Grid blok 512x48x512
/// = 12,6 juta blok (enum 1 byte); hanya chunk dekat pemain yang
/// dimesh (streaming), jadi biaya render tidak ikut membengkak.
pub const UKURAN_DUNIA: i32 = 512;
pub const BATAS_DUNIA: i32 = 256;
/// Batas area main yang dipagari (koordinator: clamp pemain ke sini).
pub const BATAS_AREA_MAIN: f32 = 247.0;
pub const TINGGI_DUNIA: i32 = 48;
pub const ASAL_Y_DUNIA: i32 = -8;
/// Total chunk grid dunia plaza (32x32 chunk).
pub const CHUNK_TOTAL_DUNIA: usize = 1024;
/// Batas cache mesh chunk (streaming): chunk jauh dievict agar
/// memori stabil walau pemain/fast travel berkeliling dunia 512.
pub const MAKS_CACHE_CHUNK: usize = 224;
/// Chunk baru yang dimesh per panggilan `gambar` (prioritas terdekat).
/// Dua per frame mengurangi pop-in saat sprint/fast travel tanpa
/// hitch besar (satu chunk kota ~beberapa ribu muka).
pub const MAKS_MESH_PER_FRAME: usize = 2;
/// Titik spawn plaza (pusat lama, tidak berubah).
pub const TITIK_SPAWN: Vec3 = Vec3::new(11.5, 0.0, 12.4);

/// Milestone 13 — parameter air/pemain disamakan dengan Minecraft
/// Java sejauh engine ini mampu (bukan sekadar mirip):
/// - permukaan air sumber setinggi 14/16 blok = 0,875 dari dasar
///   blok air teratas (Minecraft: fluid height level penuh);
/// - alpha akhir air ~0,80 (alpha tile bawaan/impor ~0,85 dikali
///   alpha vertex 240/255; shader tidak lagi mengosilasi alpha);
/// - AABB pemain 0,6 x 1,8 blok, mata 1,62 di atas kaki
///   (dimensi pemain Minecraft).
///
/// Selisih yang masih ada didokumentasikan di `tambah_blok` dan
/// shader: tidak ada level aliran (semua air dianggap sumber),
/// frame `water_still` lokal diputar 0,15 dtk/frame (tanpa frame
/// lokal, shader gerak halus bawaan yang bekerja), dan muka
/// translusen dalam satu chunk tidak diurut per muka.
pub const TINGGI_PERMUKAAN_AIR: f32 = 0.875;
/// Alpha vertex air (240/255); dikali alpha tile ~218/255 hasil
/// akhirnya ~0,80 seperti air Minecraft.
pub const ALPHA_VERTEX_AIR: u8 = 240;
/// Lebar AABB pemain (0,6 blok) dinyatakan sebagai radius.
pub const RADIUS_PEMAIN: f32 = 0.3;
/// Tinggi AABB pemain (1,8 blok).
pub const TINGGI_PEMAIN: f32 = 1.8;
/// Tinggi mata pemain di atas kaki (1,62 blok).
pub const TINGGI_MATA_PEMAIN: f32 = 1.62;

/// Satu distrik/kawasan dunia untuk minimap, fast travel, dan HUD.
/// `pusat` adalah titik tiba yang aman di jalan/pad rata (y=0 untuk
/// distrik datar; untuk gunung/hutan y hanya penanda, pakai
/// `tinggi_permukaan` saat menempatkan pemain).
#[derive(Clone, Copy, Debug)]
pub struct Distrik {
    pub nama: &'static str,
    pub pusat: Vec3,
    pub warna: [u8; 3],
    pub radius: f32,
}

/// Daftar distrik Milestone 11C. Urutan: distrik datar (pad y=0)
/// dulu, kawasan alam (hutan/gunung) terakhir.
pub const DISTRIK: &[Distrik] = &[
    Distrik {
        nama: "Plaza Pusat",
        pusat: Vec3::new(0.0, 0.0, 5.0),
        warna: [232, 184, 75],
        radius: 24.0,
    },
    Distrik {
        nama: "Galeri & Kios",
        pusat: Vec3::new(4.0, 0.0, 5.0),
        warna: [150, 96, 200],
        radius: 14.0,
    },
    Distrik {
        nama: "Pasar Besar",
        pusat: Vec3::new(-56.0, 0.0, 5.0),
        warna: [214, 84, 60],
        radius: 22.0,
    },
    Distrik {
        nama: "Bank & Koperasi",
        pusat: Vec3::new(48.0, 0.0, -36.0),
        warna: [64, 160, 120],
        radius: 18.0,
    },
    Distrik {
        nama: "Gudang & Logistik",
        pusat: Vec3::new(72.0, 0.0, 40.0),
        warna: [150, 116, 72],
        radius: 20.0,
    },
    Distrik {
        nama: "Sentra Kuliner",
        pusat: Vec3::new(-52.0, 0.0, 40.0),
        warna: [238, 140, 52],
        radius: 20.0,
    },
    Distrik {
        nama: "Studio Kreatif",
        pusat: Vec3::new(64.0, 0.0, -64.0),
        warna: [80, 170, 210],
        radius: 18.0,
    },
    Distrik {
        nama: "Permukiman Barat",
        pusat: Vec3::new(-64.0, 0.0, -64.0),
        warna: [120, 190, 96],
        radius: 22.0,
    },
    Distrik {
        nama: "Ruko Timur",
        pusat: Vec3::new(88.0, 0.0, 5.0),
        warna: [210, 110, 150],
        radius: 16.0,
    },
    Distrik {
        nama: "Taman Kota",
        pusat: Vec3::new(-32.0, 0.0, -64.0),
        warna: [86, 176, 84],
        radius: 16.0,
    },
    Distrik {
        nama: "Dermaga Mahakam",
        pusat: Vec3::new(0.0, 0.0, 68.0),
        warna: [62, 140, 200],
        radius: 20.0,
    },
    Distrik {
        nama: "Kampung Tepi Mahakam",
        pusat: Vec3::new(0.0, 0.0, 106.0),
        warna: [196, 150, 92],
        radius: 18.0,
    },
    Distrik {
        nama: "Pertanian",
        pusat: Vec3::new(-64.0, 0.0, 106.0),
        warna: [140, 200, 70],
        radius: 24.0,
    },
    Distrik {
        nama: "Perkebunan Timur",
        pusat: Vec3::new(64.0, 0.0, 106.0),
        warna: [70, 170, 90],
        radius: 24.0,
    },
    Distrik {
        nama: "Hutan Pinus Barat",
        pusat: Vec3::new(-96.0, 0.0, 5.0),
        warna: [44, 120, 60],
        radius: 22.0,
    },
    Distrik {
        nama: "Gunung Utara",
        pusat: Vec3::new(0.0, 18.0, -112.0),
        warna: [170, 180, 195],
        radius: 24.0,
    },
    Distrik {
        nama: "Gunung Barat",
        pusat: Vec3::new(-112.0, 14.0, -64.0),
        warna: [150, 160, 175],
        radius: 22.0,
    },
    Distrik {
        nama: "Gunung Timur",
        pusat: Vec3::new(112.0, 12.0, -48.0),
        warna: [160, 170, 185],
        radius: 22.0,
    },
    // --- Milestone 12: distrik cincin luar dunia 512x512 ---
    Distrik {
        nama: "Desa Tenun Barat",
        pusat: Vec3::new(-176.0, 0.0, -176.0),
        warna: [196, 120, 170],
        radius: 28.0,
    },
    Distrik {
        nama: "Kampus & Perpustakaan",
        pusat: Vec3::new(0.0, 0.0, -192.0),
        warna: [90, 150, 230],
        radius: 28.0,
    },
    Distrik {
        nama: "Kawasan Industri Timur",
        pusat: Vec3::new(176.0, 0.0, -176.0),
        warna: [170, 130, 90],
        radius: 28.0,
    },
    Distrik {
        nama: "Taman Danau Barat",
        pusat: Vec3::new(-176.0, 0.0, -64.0),
        warna: [70, 190, 160],
        radius: 26.0,
    },
    Distrik {
        nama: "Bukit & Kebun Timur",
        pusat: Vec3::new(192.0, 0.0, -64.0),
        warna: [120, 200, 110],
        radius: 26.0,
    },
    Distrik {
        nama: "Pelabuhan Barat",
        pusat: Vec3::new(-192.0, 0.0, 48.0),
        warna: [60, 130, 210],
        radius: 26.0,
    },
    Distrik {
        nama: "Pasar Grosir Timur",
        pusat: Vec3::new(192.0, 0.0, 48.0),
        warna: [230, 110, 70],
        radius: 26.0,
    },
    Distrik {
        nama: "Sawah Barat Daya",
        pusat: Vec3::new(-176.0, 0.0, 176.0),
        warna: [150, 210, 80],
        radius: 28.0,
    },
    Distrik {
        nama: "Kota Satelit Selatan",
        pusat: Vec3::new(0.0, 0.0, 192.0),
        warna: [240, 190, 90],
        radius: 28.0,
    },
    Distrik {
        nama: "Kebun Rempah Tenggara",
        pusat: Vec3::new(176.0, 0.0, 176.0),
        warna: [80, 180, 100],
        radius: 28.0,
    },
];
pub const JUMLAH_DISTRIK: usize = DISTRIK.len();
/// Indeks `DISTRIK` pertama yang berada di luar kota (dipanggil
/// `distrik_luar`); 18 entri sebelumnya = distrik dalam kota.
pub const DISTRIK_LUAR_AWAL: usize = 18;

/// Pad rata distrik (x0, z0, x1, z1, jenis permukaan):
/// 0 rumput, 1 paving kota, 2 kerikil/logistik. Di dalam pad tanah
/// rata y=0; transisi ke bukit dihaluskan di luar tepi pad.
const PAD_DISTRIK: &[(i32, i32, i32, i32, u8)] = &[
    (-24, -24, 24, 20, 0),   // plaza pusat lama
    (-76, -24, -36, 18, 1),  // pasar besar
    (36, -52, 68, -20, 1),   // bank & koperasi
    (56, 28, 92, 56, 2),     // gudang & logistik
    (-72, 32, -32, 60, 1),   // sentra kuliner
    (40, -88, 76, -54, 1),   // studio kreatif
    (-84, -76, -44, -36, 0), // permukiman barat
    (74, -24, 100, 12, 1),   // ruko timur
    (-40, -82, -12, -50, 0), // taman kota
    (-24, 58, 24, 74, 1),    // dermaga utara
    (-28, 96, 28, 120, 0),   // kampung tepi sungai
    (-92, 98, -36, 120, 0),  // pertanian
    (40, 98, 92, 120, 0),    // perkebunan timur
    // Pad distrik cincin luar Milestone 12.
    (-204, -198, -148, -154, 0), // desa tenun barat
    (-28, -214, 28, -170, 1),    // kampus & perpustakaan
    (148, -198, 204, -154, 2),   // kawasan industri timur
    (-220, -86, -164, -42, 0),   // taman danau barat
    (164, -86, 220, -42, 0),     // bukit & kebun timur
    (-220, 26, -164, 70, 2),     // pelabuhan barat
    (164, 26, 220, 70, 1),       // pasar grosir timur
    (-204, 154, -148, 198, 0),   // sawah barat daya
    (-28, 170, 28, 214, 1),      // kota satelit selatan
    (148, 154, 204, 198, 0),     // kebun rempah tenggara
];

/// Ruas jalan utama/cabang (x0, z0, x1, z1), lebar 3 blok + trotoar
/// cobble 1 blok di tiap sisi. Menghubungkan semua distrik datar;
/// ruas terputus di sungai besar disambung jembatan.
pub const RUAS_JALAN: &[(i32, i32, i32, i32)] = &[
    (-1, -100, 1, -25),   // poros utara (gunung -> tepi plaza)
    (-1, 21, 1, 72),      // poros selatan (jembatan kanal -> dermaga)
    (-1, 94, 1, 118),     // poros selatan kampung sungai
    (-100, 4, -25, 6),    // timur-barat tengah barat (hutan-pasar)
    (25, 4, 100, 6),      // timur-barat tengah timur (plaza-ruko)
    (-64, -65, 64, -63),  // timur-barat utara (permukiman-taman-studio)
    (-64, -37, 64, -35),  // timur-barat bank/permukiman selatan
    (-64, 39, 88, 41),    // timur-barat selatan (kuliner-gudang)
    (-64, 67, 64, 69),    // jalan tepi sungai utara (dermaga)
    (-88, 105, 88, 107),  // timur-barat selatan sungai
    (-65, -72, -63, 72),  // poros barat utara
    (-65, 94, -63, 112),  // poros barat selatan (pertanian)
    (63, -80, 65, 72),    // poros timur utara
    (63, 94, 65, 112),    // poros timur selatan (perkebunan)
    (87, -16, 89, 48),    // cabang ruko-gudang
    (-33, -82, -31, -36), // cabang taman kota
    (-33, 18, -31, 68),   // cabang kuliner-dermaga (jembatan kanal)
    (31, 18, 33, 68),     // cabang timur kanal-dermaga
    (-97, -24, -95, 64),  // jalan hutan pinus barat
    // --- Milestone 12: jalan arteri + cincin dunia 512 ---
    (-2, -236, 2, -25),      // arteri utara (kampus -> tepi plaza)
    (-2, 21, 2, 236),        // arteri selatan (jembatan kanal -> satelit)
    (-236, 3, -25, 7),       // arteri barat (pelabuhan -> tepi plaza)
    (25, 3, 236, 7),         // arteri timur (plaza -> grosir)
    (-178, -192, -174, 192), // jalan cincin barat (desa-sawah)
    (174, -192, 178, 192),   // jalan cincin timur (industri-rempah)
    (-192, -178, 192, -174), // jalan cincin utara
    (-192, 174, 192, 178),   // jalan cincin selatan
    (-236, -65, 236, -63),   // perpanjangan jalan utara (danau-bukit)
    (-236, 39, 236, 41),     // perpanjangan jalan selatan kota
    (-65, -236, -63, 236),   // poros barat diperpanjang
    (63, -236, 65, 236),     // poros timur diperpanjang
    (-236, 105, 236, 107),   // jalan selatan sungai diperpanjang
    (-192, -37, 192, -35),   // jalan bank diperpanjang
    (87, 94, 89, 176),       // cabang ruko ke cincin selatan
    (-89, 94, -87, 176),     // cabang barat ke cincin selatan
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Block {
    Air = 0,
    Grass,
    Dirt,
    Stone,
    Sand,
    Log,
    Leaves,
    Planks,
    Glass,
    Brick,
    Roof,
    Path,
    Water,
    Cobble,
    WhiteWall,
    PurpleWall,
    TealWall,
    Gold,
    Lamp,
    CarpetRed,
    CarpetPurple,
    CarpetTeal,
    Bookshelf,
    Screen,
    Plant,
    FlowerRed,
    FlowerYellow,
    Snow,
    Gravel,
    // Milestone 9: blok dekorasi/fasad orisinal (tile 31-63).
    TrimWood,
    StoneBrick,
    Crate,
    Barrel,
    Sign,
    /// Daun pintu terbuka: berengsel di tepi kolom dan menekuk ke
    /// dalam bangunan, jadi jalur pintu benar-benar kosong.
    Door,
    /// Daun pintu tertutup: menutup bukaan setebal daunnya (3/16
    /// blok) dan menghalangi pemain sampai dibuka dengan F.
    DoorClosed,
    AwningRed,
    AwningTeal,
    AwningPurple,
    Fence,
    Bush,
    FlowerPurple,
    Rock,
    LeavesFlower,
    LeavesDark,
    RoofTeal,
    RoofSlate,
    Terracotta,
    CreamWall,
    Hay,
    /// Tangga papan: slab bawah penuh + anak tangga atas setengah
    /// blok di sisi arah naik (Utara=-z, Selatan=+z, Timur=+x,
    /// Barat=-x). Base model stairs Minecraft.
    TanggaPapanUtara,
    TanggaPapanSelatan,
    TanggaPapanTimur,
    TanggaPapanBarat,
}

impl Block {
    /// Daun (cutout): di Minecraft mode *fast graphics* daun adalah
    /// blok opak untuk culling (muka internal antar daun tidak
    /// digambar), dan lubang teksturnya dipotong alpha-test
    /// (discard < 0,5), bukan diblend translusen. Milestone 13
    /// memilih perilaku fast itu: daun masuk bucket opak/cutout,
    /// bukan bucket translusen, agar tidak tertelan air/kaca dan
    /// tidak terlihat pucat berbintik karena blending berlapis.
    /// Selisih dari Minecraft *fancy graphics*: muka internal antar
    /// daun tidak digambar (sengaja, demi performa/kejelasan).
    fn daun(self) -> bool {
        matches!(
            self,
            Block::Leaves | Block::LeavesFlower | Block::LeavesDark
        )
    }
    /// Blok opak menyembunyikan muka tetangganya (neighbour culling).
    /// Daun ikut opak di sini (fast graphics, lihat `daun`).
    fn opaque(self) -> bool {
        // Hanya kubus penuh opak yang boleh menyembunyikan muka
        // tetangga. Daun memakai perilaku fancy Minecraft (muka
        // internal antar daun digambar, jadi lubang alpha tidak
        // tembus ke langit), sedangkan pagar/pintu/papan tanda/
        // awning slab bukan kubus penuh.
        !matches!(
            self,
            Block::Air
                | Block::Glass
                | Block::Water
                | Block::Plant
                | Block::FlowerRed
                | Block::FlowerYellow
                | Block::FlowerPurple
                | Block::Bush
                | Block::Fence
                | Block::Sign
                | Block::AwningRed
                | Block::AwningTeal
                | Block::AwningPurple
                | Block::Leaves
                | Block::LeavesFlower
                | Block::LeavesDark
                | Block::Door
                | Block::DoorClosed
                | Block::Path
                | Block::CarpetRed
                | Block::CarpetPurple
                | Block::CarpetTeal
                // Atap = base model stairs Minecraft (anak tangga),
                // bukan kubus penuh; muka tetangga di takiknya harus
                // tetap digambar agar tidak tembus pandang.
                | Block::Roof
                | Block::RoofTeal
                | Block::RoofSlate
                | Block::TanggaPapanUtara
                | Block::TanggaPapanSelatan
                | Block::TanggaPapanTimur
                | Block::TanggaPapanBarat
        )
    }
    /// Penghalang AO: daun tetap menggelapkan sudut seperti kanopi,
    /// walaupun muka internalnya digambar (fancy graphics).
    fn menghalangi_ao(self) -> bool {
        self.opaque() || self.daun() || self.keluarga_atap()
    }
    /// Blok padat untuk collision pemain (air/tanaman bisa dilewati).
    pub fn solid(self) -> bool {
        !matches!(
            self,
            Block::Air
                | Block::Water
                | Block::Plant
                | Block::FlowerRed
                | Block::FlowerYellow
                | Block::FlowerPurple
                | Block::Bush
                // Papan tanda Minecraft tidak punya collision.
                | Block::Sign
                // Daun pintu terbuka: terlihat di fasad tapi tidak
                // menutup jalur, sama seperti pintu terbuka Minecraft.
                | Block::Door
        )
    }
    /// Salah satu daun pintu (terbuka atau tertutup). Dipakai meshing
    /// untuk memilih panel tipis, bukan kubus penuh.
    pub fn keluarga_tangga(self) -> bool {
        matches!(
            self,
            Block::TanggaPapanUtara
                | Block::TanggaPapanSelatan
                | Block::TanggaPapanTimur
                | Block::TanggaPapanBarat
        )
    }
    fn keluarga_atap(self) -> bool {
        matches!(self, Block::Roof | Block::RoofTeal | Block::RoofSlate)
    }
    fn karpet(self) -> bool {
        matches!(
            self,
            Block::CarpetRed | Block::CarpetPurple | Block::CarpetTeal
        )
    }
    /// Material buatan bangunan (bukan tanah/pohon/dekorasi alami).
    /// Dipakai audit `koridor_terpotong`: benda ini di dalam sel jalan
    /// berarti bangunan terpotong koridor — bukan sekadar "jalan
    /// dibersihkan dari tanaman".
    fn material_bangunan(self) -> bool {
        use Block::*;
        matches!(
            self,
            WhiteWall
                | PurpleWall
                | TealWall
                | CreamWall
                | Terracotta
                | Brick
                | StoneBrick
                | TrimWood
                | Planks
                | Log
                | Glass
                | Roof
                | RoofTeal
                | RoofSlate
                | AwningRed
                | AwningTeal
                | AwningPurple
                | Gold
                | Lamp
                | Screen
                | Bookshelf
                | Crate
                | Barrel
                | Sign
                | Door
                | DoorClosed
                | Fence
                | Hay
        )
    }
    /// Tinggi kotak model dari dasar sel untuk blok bukan kubus
    /// penuh yang permukaannya bisa dipijak: path Minecraft 15/16,
    /// karpet 1/16. `None` = kubus penuh (atau bukan permukaan).
    fn tinggi_model(self) -> Option<f32> {
        match self {
            Block::Path => Some(15.0 / 16.0),
            b if b.karpet() => Some(1.0 / 16.0),
            _ => None,
        }
    }
    fn daun_pintu(self) -> bool {
        matches!(self, Block::Door | Block::DoorClosed)
    }
    /// Blok yang benar-benar diblend translusen (bucket tembus/air).
    /// Daun/tanaman/pagar bukan translusen: mereka cutout
    /// (alpha-test discard di shader, bucket opak).
    fn translucent(self) -> bool {
        matches!(self, Block::Water | Block::Glass)
    }
    fn cross(self) -> bool {
        matches!(
            self,
            Block::Plant
                | Block::FlowerRed
                | Block::FlowerYellow
                | Block::FlowerPurple
                | Block::Bush
        )
    }
    /// Indeks tile atlas untuk muka (atas, bawah, samping).
    fn tiles(self) -> (usize, usize, usize) {
        use Block::*;
        match self {
            Grass => (0, 2, 1),
            Dirt => (2, 2, 2),
            Stone => (3, 3, 3),
            Sand => (4, 4, 4),
            Log => (6, 6, 5),
            Leaves => (7, 7, 7),
            Planks => (8, 8, 8),
            Glass => (9, 9, 9),
            Brick => (10, 10, 10),
            Roof => (11, 11, 11),
            Path => (12, 2, 2),
            Water => (13, 13, 13),
            Cobble => (14, 14, 14),
            WhiteWall => (15, 15, 15),
            PurpleWall => (16, 16, 16),
            TealWall => (17, 17, 17),
            Gold => (18, 18, 18),
            Lamp => (19, 19, 19),
            CarpetRed => (20, 20, 20),
            CarpetPurple => (21, 21, 21),
            CarpetTeal => (22, 22, 22),
            Bookshelf => (8, 8, 23),
            Screen => (24, 24, 24),
            Plant => (25, 25, 25),
            FlowerRed => (26, 26, 26),
            FlowerYellow => (27, 27, 27),
            Snow => (28, 2, 29),
            Gravel => (30, 30, 30),
            TrimWood => (31, 31, 31),
            StoneBrick => (39, 39, 39),
            Crate => (40, 40, 40),
            Barrel => (42, 42, 41),
            Sign => (43, 43, 43),
            Door => (44, 44, 44),
            DoorClosed => (44, 44, 44),
            AwningRed => (45, 45, 45),
            AwningTeal => (46, 46, 46),
            AwningPurple => (47, 47, 47),
            Fence => (48, 48, 48),
            Bush => (49, 49, 49),
            FlowerPurple => (50, 50, 50),
            Rock => (51, 51, 51),
            LeavesFlower => (52, 52, 52),
            LeavesDark => (35, 35, 35),
            RoofTeal => (53, 53, 53),
            RoofSlate => (54, 54, 54),
            Terracotta => (55, 55, 55),
            CreamWall => (56, 56, 56),
            Hay => (58, 58, 57),
            TanggaPapanUtara | TanggaPapanSelatan | TanggaPapanTimur | TanggaPapanBarat => {
                (8, 8, 8)
            }
            Air => (0, 0, 0),
        }
    }
}

/// Buffer mesh mentah satu chunk: (vertex opak/cutout, indeksnya,
/// vertex tembus kaca, indeksnya, vertex air, indeksnya).
/// Milestone 13: air dipisah ke bucket sendiri dan digambar paling
/// akhir (setelah opak/cutout daun dan setelah kaca), meniru urutan
/// layer Minecraft (solid -> cutout -> translucent) sejauh satu
/// material macroquad mampu. Di dalam satu chunk muka air tidak
/// diurut per muka (Minecraft pun mengurut translusen per section
/// secara kasar); antar chunk diurut jauh -> dekat di `gambar`.
// Indeks buffer chunk WAJIB u32 sebelum dipecah: satu chunk kota
// bisa melewati 65.535 vertex, dan cast u16 di mesher membuat indeks
// membungkus (terrain bolong/garbled). `pecah_mesh` baru menurunkan
// indeks ke u16 lokal submesh <=8.000 vertex.
type BufferChunk = (
    Vec<Vertex>,
    Vec<u32>,
    Vec<Vertex>,
    Vec<u32>,
    Vec<Vertex>,
    Vec<u32>,
);

/// Mesh satu chunk dalam cache streaming. Submesh dipecah di bawah
/// batas drawcall macroquad (10.000 vertex) agar tidak ada geometri
/// yang terpotong/clamping.
struct ChunkMesh {
    pusat: Vec2,
    /// Opak + cutout (daun, tanaman silang, pagar).
    opak: Vec<Mesh>,
    /// Translusen selain air (kaca).
    tembus: Vec<Mesh>,
    /// Air saja, digambar terakhir.
    air: Vec<Mesh>,
    muka: usize,
}

/// Arah hadap daun pintu (sisi muka depan, tempat penghadap berdiri).
/// Setara blokstate `facing` Minecraft: north/south/east/west.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArahPintu {
    Utara,
    Selatan,
    Timur,
    Barat,
}

/// Sisi engsel daun pintu (setara `hinge` left/right Minecraft),
/// dihitung dari sudut pandang penghadap yang menatap muka depan
/// pintu: Kiri = tepi kiri penghadap, Kanan = tepi kanannya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngselPintu {
    Kiri,
    Kanan,
}

/// Blokstate pintu yang tidak muat di enum `Block`: arah hadap +
/// engsel. Status buka/tutup tetap dari varian blok (Door/DoorClosed),
/// sama seperti open=true/false dipisah dari facing/hinge di Minecraft.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatePintu {
    pub hadap: ArahPintu,
    pub engsel: EngselPintu,
}

impl Default for StatePintu {
    /// Default: menghadap selatan (fasad bangunan kota) + engsel kiri,
    /// dipakai untuk daun yang ditaruh manual (uji) tanpa pendaftaran.
    fn default() -> Self {
        Self {
            hadap: ArahPintu::Selatan,
            engsel: EngselPintu::Kiri,
        }
    }
}

/// Dunia voxel: grid blok + cache mesh chunk (streaming/lazy meshing
/// Milestone 11C: chunk hanya dimesh saat dekat pemain/fast travel,
/// bukan 256 chunk sekaligus di awal).
pub struct VoxelWorld {
    lebar: i32,
    tinggi: i32,
    dalam: i32,
    asal: IVec3,
    blok: Vec<Block>,
    chunks: HashMap<(i32, i32), ChunkMesh>,
    atlas: Option<Texture2D>,
    /// Material shader voxel (fog jarak + air animasi + goyangan daun).
    /// `None` bila shader gagal dimuat: gambar jatuh ke material bawaan.
    material: Option<Material>,
    /// Material bucket translusen (kaca/air): sama seperti material
    /// opak tetapi depth_write mati, agar muka translusen tidak
    /// menelan muka translusen lain di belakangnya.
    material_tembus: Option<Material>,
    /// Posisi blok lampu per chunk (spatial hash) untuk glow terbakar
    /// saat meshing: hanya bucket chunk sendiri + tetangga yang dicek,
    /// bukan semua lampu dunia untuk tiap muka.
    lampu_per_chunk: HashMap<(i32, i32), Vec<IVec3>>,
    /// Y blok tertinggi per chunk: meshing tidak memindai langit kosong.
    puncak_chunk: HashMap<(i32, i32), i32>,
    lampu_siap: bool,
    chunk_total: usize,
    /// Bangunan/lapak/gedung yang dibangun generasi dunia.
    pub jumlah_bangunan: usize,
    /// Bangunan berpintu daun 1x2 yang bisa dimasuki (M12).
    pub jumlah_pintu: usize,
    /// Bangunan berinterior berfungsi (lantai/meja/rak/lampu, M12).
    pub jumlah_interior: usize,
    /// Posisi bukaan pintu (x kolom pintu, z fasad) semua bangunan,
    /// untuk membersihkan jalur masuk + uji + ikon peta.
    pintu_bangunan: Vec<(i32, i32)>,
    /// Blokstate pintu (facing + hinge) per sel daun. Sel tanpa entri
    /// memakai `StatePintu::default()` (Selatan + Kiri).
    pintu_state: HashMap<(i32, i32, i32), StatePintu>,
    /// Teks papan tanda per sel (maksimum 2 baris, huruf besar).
    /// Diisi saat generasi dunia: nama distrik, gudang, kampus,
    /// penunjuk plaza. Papan tanpa entri tetap polos.
    teks_tanda: HashMap<(i32, i32, i32), [String; 2]>,
    /// Audit "jalan bersih": blok material bangunan (dinding/pintu/
    /// peti dsb., bukan tanah/pohon) yang terpotong koridor jalan
    /// saat `bersihkan_koridor_jalan`. Kosong = tidak ada bangunan
    /// yang termakan jalan. Diisi otomatis, diuji di test kota.
    koridor_terpotong: Vec<(i32, i32, i32, Block)>,
    /// Sel dek/rel/tangga jembatan yang disengaja di koridor jalan.
    sel_jembatan: std::collections::HashSet<(i32, i32, i32)>,
    /// Jumlah muka pada chunk yang saat ini termesh di cache.
    pub jumlah_muka: usize,
    /// Chunk yang saat ini termesh di cache (bukan total grid;
    /// lihat `jumlah_chunk_total`).
    pub jumlah_chunk: usize,
}

fn hash2(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h
}

fn noise2(x: f32, z: f32, seed: u32) -> f32 {
    let (x0, z0) = (x.floor() as i32, z.floor() as i32);
    let (fx, fz) = (x - x0 as f32, z - z0 as f32);
    let halus = |t: f32| t * t * (3.0 - 2.0 * t);
    let nilai = |ix: i32, iz: i32| (hash2(ix, iz, seed) % 10000) as f32 / 10000.0;
    let (a, b) = (nilai(x0, z0), nilai(x0 + 1, z0));
    let (c, d) = (nilai(x0, z0 + 1), nilai(x0 + 1, z0 + 1));
    let atas = a + (b - a) * halus(fx);
    let bawah = c + (d - c) * halus(fx);
    atas + (bawah - atas) * halus(fz)
}

/// Pusat kanal kota lama (sungai z~24 Milestone lama, kini kanal
/// di antara plaza dan distrik selatan; jembatan lama tetap dipakai).
pub fn pusat_kanal(x: i32) -> f32 {
    kanal_z(x)
}

/// Pusat sungai besar untuk garis sungai di peta besar/minimap.
pub fn pusat_sungai(x: i32) -> f32 {
    sungai_besar_z(x)
}

fn kanal_z(x: i32) -> f32 {
    24.0 + (x as f32 * 0.14).sin() * 3.0
}

/// X tangga keluar kanal kota (lebar 2 blok: x dan x+1), tiap
/// 8 blok dan dekat Galeri & Kios (x=12) serta jembatan utama.
/// Pagar tepi kanal wajib memberi celah di kolom-kolom ini agar
/// pemain yang jatuh ke kanal tidak terkurung.
const TANGGA_KANAL_X: &[i32] = &[-36, -28, -20, -12, -4, 4, 12, 20, 28, 36];

/// Pusat sungai besar Mahakam selatan, berkelok z~76..92.
fn sungai_besar_z(x: i32) -> f32 {
    let fx = x as f32;
    84.0 + (fx * 0.045).sin() * 5.0 + (fx * 0.013).sin() * 3.0
}

fn di_rect(x: i32, z: i32, r: (i32, i32, i32, i32)) -> bool {
    x >= r.0 && z >= r.1 && x <= r.2 && z <= r.3
}

/// Jenis permukaan pad di (x,z), bila di dalam pad distrik.
fn pad_di(x: i32, z: i32) -> Option<u8> {
    PAD_DISTRIK
        .iter()
        .find(|&&(x0, z0, x1, z1, _)| di_rect(x, z, (x0, z0, x1, z1)))
        .map(|&(_, _, _, _, jenis)| jenis)
}

/// Jarak (blok) ke pad distrik terdekat; 0 bila di dalam pad.
fn jarak_ke_pad(x: i32, z: i32) -> f32 {
    let mut terbaik = f32::MAX;
    for &(x0, z0, x1, z1, _) in PAD_DISTRIK {
        let dx = (x0 - x).max(x - x1).max(0) as f32;
        let dz = (z0 - z).max(z - z1).max(0) as f32;
        terbaik = terbaik.min((dx * dx + dz * dz).sqrt());
    }
    terbaik
}

fn di_jalan(x: i32, z: i32) -> bool {
    // Inti plaza (-24..24, -24..20) adalah kawasan pejalan kaki:
    // arteri berhenti di tepi plaza, tidak lagi menembus air mancur,
    // arena, Galeri, dan Kios (keluhan v0.13.2 "banyak blok di jalan").
    RUAS_JALAN.iter().any(|&r| di_rect(x, z, r))
}

/// Trotoar cobble 1 blok mengelilingi ruas jalan baru.
fn di_trotoar(x: i32, z: i32) -> bool {
    !di_jalan(x, z)
        && RUAS_JALAN
            .iter()
            .any(|&(x0, z0, x1, z1)| di_rect(x, z, (x0 - 1, z0 - 1, x1 + 1, z1 + 1)))
}

/// Apakah (x,z) inti perairan (kanal/sungai/kolam) yang tidak boleh
/// diratakan pad/jalan: jembatan yang menyambungkannya.
fn inti_air(x: i32, z: i32) -> bool {
    let (fx, fz) = (x as f32, z as f32);
    (x.abs() <= 44 && (fz - kanal_z(x)).abs() < 3.6)
        || (fz - sungai_besar_z(x)).abs() < 7.0
        || ((fx + 23.0).powi(2) + (fz - 13.0).powi(2)).sqrt() < 4.5
        || ((fx + 32.0).powi(2) + (fz + 74.0).powi(2)).sqrt() < 5.0
        || ((fx + 192.0).powi(2) + (fz + 64.0).powi(2)).sqrt() < 9.0
}

/// Tinggi permukaan tanah (y permukaan; blok tanah teratas di y-1)
/// sebelum bangunan/pohon ditempatkan. Deterministik.
///
/// Milestone 11C: pad distrik + jalan rata y=0, meadow/hutan
/// bergelombang rendah, gunung terasering di utara/barat/timur
/// (naik bertahap <1 blok per blok agar bisa didaki step-assist),
/// kanal kota z~24, sungai besar selatan z~84, kolam plaza + taman.
fn tinggi_tanah(x: i32, z: i32) -> i32 {
    let (fx, fz) = (x as f32, z as f32);
    // Jalur cepat: pad distrik/jalan/trotoar rata y=0 (kecuali inti
    // air). Menghindari noise+gaussian untuk sebagian besar kota dan
    // jalan arteri dunia 512, generasi jauh lebih cepat.
    if !inti_air(x, z) && (pad_di(x, z).is_some() || di_jalan(x, z) || di_trotoar(x, z)) {
        return 0;
    }
    // Meadow bergelombang rendah.
    let bukit = noise2(fx / 11.0, fz / 11.0, 101) * 3.2 + noise2(fx / 4.5, fz / 4.5, 202) * 1.4;
    let mut h = (bukit - 1.7).round().max(0.0);
    // Punggungan gunung kota lama (utara/barat/timur) sebagai ridge
    // gaussian: tinggi di sekitar +-122 lalu MENURUN lagi ke dataran
    // distrik luar, bukan tembok gunung sampai tepi dunia 512.
    let ridge = |jarak: f32, lebar: f32, tinggi: f32| {
        tinggi * (-(jarak * jarak) / (2.0 * lebar * lebar)).exp()
    };
    h += ridge(fz + 122.0, 26.0, 17.0); // utara
    h += ridge(fx + 122.0, 26.0, 16.0); // barat
    h += ridge(fx - 122.0, 26.0, 15.0); // timur
                                        // Koridor jalan arteri menembus punggungan sebagai celah landai,
                                        // bukan tebing vertikal di tepi jalan.
    let koridor = [
        (fx.abs(), fz < -84.0),              // arteri U-S lewat gunung utara
        ((fz - 5.0).abs(), fx.abs() > 84.0), // arteri B-T lewat gunung B/T
        ((fx + 176.0).abs(), fz < -84.0),    // cincin barat
        ((fx - 176.0).abs(), fz < -84.0),    // cincin timur
        ((fx + 64.0).abs(), fz < -84.0),
        ((fx - 64.0).abs(), fz < -84.0),
    ];
    for (jarak, aktif) in koridor {
        if aktif && jarak < 20.0 {
            let t = ((jarak - 2.0) / 18.0).clamp(0.0, 1.0);
            h *= t * t * (3.0 - 2.0 * t);
        }
    }
    // Puncak-puncak jelas (gaussian) kota lama + cincin luar.
    for (px, pz, sigma, tinggi) in [
        (-56.0f32, -112.0f32, 17.0f32, 15.0f32),
        (24.0, -116.0, 15.0, 14.0),
        (-112.0, -72.0, 16.0, 13.0),
        (114.0, -40.0, 15.0, 12.0),
        (-114.0, 64.0, 14.0, 8.0),
        (114.0, 64.0, 14.0, 8.0),
        (-228.0, -228.0, 22.0, 18.0),
        (228.0, -220.0, 22.0, 17.0),
        (-232.0, -120.0, 20.0, 13.0),
        (232.0, -120.0, 20.0, 13.0),
        (-228.0, 228.0, 22.0, 15.0),
        (228.0, 228.0, 22.0, 15.0),
        (-96.0, -228.0, 20.0, 12.0),
        (96.0, -228.0, 20.0, 12.0),
        (-96.0, 232.0, 20.0, 10.0),
        (96.0, 232.0, 20.0, 10.0),
    ] {
        let d2 = (fx - px).powi(2) + (fz - pz).powi(2);
        h += tinggi * (-d2 / (2.0 * sigma * sigma)).exp();
    }
    // Transisi halus 8 blok di luar tepi pad distrik.
    let d_pad = jarak_ke_pad(x, z);
    if d_pad < 8.0 {
        let t = d_pad / 8.0;
        h *= t * t * (3.0 - 2.0 * t);
    }
    let mut h = h.round() as i32;
    // Kanal kota lama z~24 (|x|<=44, ujungnya mendangkal).
    let d_kanal = (fz - kanal_z(x)).abs();
    if x.abs() <= 44 {
        if d_kanal < 3.2 {
            h = h.min(-2);
        } else if d_kanal < 4.6 {
            h = h.min(-1);
        }
    } else if x.abs() < 52 && d_kanal < 2.5 {
        h = h.min(-1);
    }
    // Sungai besar selatan: dalam di tengah, pantai pasir bertahap.
    let d_sungai = (fz - sungai_besar_z(x)).abs();
    if d_sungai < 5.0 {
        h = h.min(-4);
    } else if d_sungai < 7.0 {
        h = h.min(-3);
    } else if d_sungai < 8.5 {
        h = h.min(-1);
    } else if d_sungai < 10.5 {
        h = h.min(1);
    }
    // Kolam plaza + taman kota + danau barat Milestone 12.
    for (px, pz, r) in [
        (-23.0f32, 13.0f32, 4.5f32),
        (-32.0, -74.0, 5.0),
        (-192.0, -64.0, 9.0),
    ] {
        let d = ((fx - px).powi(2) + (fz - pz).powi(2)).sqrt();
        if d < r {
            h = h.min(-2);
        } else if d < r + 1.5 {
            h = h.min(-1);
        }
    }
    h.min(34)
}

impl VoxelWorld {
    fn kosong(lebar: i32, tinggi: i32, dalam: i32, asal: IVec3) -> Self {
        Self::kosong_dengan_atlas(lebar, tinggi, dalam, asal, true)
    }

    fn kosong_dengan_atlas(lebar: i32, tinggi: i32, dalam: i32, asal: IVec3, atlas: bool) -> Self {
        let cx = (asal.x + lebar - 1).div_euclid(CHUNK) - asal.x.div_euclid(CHUNK) + 1;
        let cz = (asal.z + dalam - 1).div_euclid(CHUNK) - asal.z.div_euclid(CHUNK) + 1;
        VoxelWorld {
            lebar,
            tinggi,
            dalam,
            asal,
            blok: vec![Block::Air; (lebar * tinggi * dalam) as usize],
            chunks: HashMap::new(),
            atlas: if atlas { Some(buat_atlas()) } else { None },
            material: if atlas {
                buat_material_voxel(true)
            } else {
                None
            },
            material_tembus: if atlas {
                buat_material_voxel(false)
            } else {
                None
            },
            lampu_per_chunk: HashMap::new(),
            puncak_chunk: HashMap::new(),
            lampu_siap: false,
            chunk_total: (cx * cz) as usize,
            jumlah_bangunan: 0,
            jumlah_pintu: 0,
            jumlah_interior: 0,
            pintu_bangunan: Vec::new(),
            pintu_state: HashMap::new(),
            teks_tanda: HashMap::new(),
            koridor_terpotong: Vec::new(),
            sel_jembatan: std::collections::HashSet::new(),
            jumlah_muka: 0,
            jumlah_chunk: 0,
        }
    }

    /// Total chunk grid dunia ini (plaza 256, ruangan kecil 4).
    #[cfg(test)]
    pub fn jumlah_chunk_total(&self) -> usize {
        self.chunk_total
    }

    /// Chunk yang saat ini termesh di cache streaming.
    pub fn jumlah_chunk_termesh(&self) -> usize {
        self.chunks.len()
    }

    /// Jumlah distrik dunia (lihat `DISTRIK`).
    pub fn jumlah_distrik() -> usize {
        JUMLAH_DISTRIK
    }

    /// Ukuran grid blok dunia ini (lebar, tinggi, dalam).
    pub fn ukuran(&self) -> (i32, i32, i32) {
        (self.lebar, self.tinggi, self.dalam)
    }

    fn indeks(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let (lx, ly, lz) = (x - self.asal.x, y - self.asal.y, z - self.asal.z);
        if lx < 0 || ly < 0 || lz < 0 || lx >= self.lebar || ly >= self.tinggi || lz >= self.dalam {
            return None;
        }
        Some(((ly * self.dalam + lz) * self.lebar + lx) as usize)
    }

    #[inline]
    pub fn blok_di(&self, x: i32, y: i32, z: i32) -> Block {
        self.indeks(x, y, z).map_or(Block::Air, |i| self.blok[i])
    }

    fn taruh(&mut self, x: i32, y: i32, z: i32, blok: Block) {
        if let Some(i) = self.indeks(x, y, z) {
            self.blok[i] = blok;
            if !blok.daun_pintu() {
                // Menimpa daun pintu dengan blok lain: entri state
                // facing/hinge ikut dibuang supaya tidak menumpuk.
                self.pintu_state.remove(&(x, y, z));
            }
        }
    }

    fn isi_kotak(&mut self, dari: IVec3, sampai: IVec3, blok: Block) {
        for y in dari.y..=sampai.y {
            for z in dari.z..=sampai.z {
                for x in dari.x..=sampai.x {
                    self.taruh(x, y, z, blok);
                }
            }
        }
    }

    /// Tinggi permukaan padat tertinggi di (x,z) pada/below `y_maks`
    /// (untuk spawn, NPC, dan bayangan). Mengembalikan y permukaan.
    pub fn tinggi_permukaan(&self, x: f32, z: f32) -> f32 {
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        for y in (self.asal.y..self.asal.y + self.tinggi).rev() {
            let blok = self.blok_di(bx, y, bz);
            if blok == Block::Fence {
                return y as f32 + 1.5;
            }
            if let Some(tinggi) = blok.tinggi_model() {
                return y as f32 + tinggi;
            }
            if blok.solid() {
                return (y + 1) as f32;
            }
        }
        0.0
    }

    /// Kotak daun pintu di posisi (x,y,z) dalam koordinat dunia.
    /// Dipakai bersama oleh meshing dan collision supaya bentuk yang
    /// dilihat sama dengan yang menahan pemain.
    ///
    /// Mengikuti parameter pintu Minecraft (ketebalan 3/16):
    /// - Tertutup: panel menempel di sisi sel sesuai `facing`, muka
    ///   depannya rata dengan bidang dinding (seperti daun terpasang).
    /// - Terbuka: panel berputar 90° ke tepi `hinge` dan membentang
    ///   penuh sepanjang kedalaman sel, menempel ke ambang sisi engsel.
    fn kotak_daun_pintu(&self, x: i32, y: i32, z: i32, terbuka: bool) -> [[f32; 2]; 3] {
        const TEBAL: f32 = 3.0 / 16.0; // ketebalan daun pintu Minecraft
        let (x0, x1) = (x as f32, x as f32 + 1.0);
        let (y0, y1) = (y as f32, y as f32 + 1.0);
        let (z0, z1) = (z as f32, z as f32 + 1.0);
        let state = self.state_pintu(x, y, z);
        if terbuka {
            // Strip terbuka: sisi strip = tepi engsel penghadap.
            // Selatan+Kiri & Utara+Kanan -> tepi barat; pasangannya
            // tepi timur. Timur/Barat memakai tepi utara/selatan.
            match (state.hadap, state.engsel) {
                (ArahPintu::Selatan, EngselPintu::Kiri)
                | (ArahPintu::Utara, EngselPintu::Kanan) => [[x0, x0 + TEBAL], [y0, y1], [z0, z1]],
                (ArahPintu::Selatan, EngselPintu::Kanan)
                | (ArahPintu::Utara, EngselPintu::Kiri) => [[x1 - TEBAL, x1], [y0, y1], [z0, z1]],
                (ArahPintu::Timur, EngselPintu::Kanan) | (ArahPintu::Barat, EngselPintu::Kiri) => {
                    [[x0, x1], [y0, y1], [z0, z0 + TEBAL]]
                }
                (ArahPintu::Timur, EngselPintu::Kiri) | (ArahPintu::Barat, EngselPintu::Kanan) => {
                    [[x0, x1], [y0, y1], [z1 - TEBAL, z1]]
                }
            }
        } else {
            // Tertutup: panel rata dengan muka dinding pada sisi facing.
            match state.hadap {
                ArahPintu::Selatan => [[x0, x1], [y0, y1], [z1 - TEBAL, z1]],
                ArahPintu::Utara => [[x0, x1], [y0, y1], [z0, z0 + TEBAL]],
                ArahPintu::Timur => [[x1 - TEBAL, x1], [y0, y1], [z0, z1]],
                ArahPintu::Barat => [[x0, x0 + TEBAL], [y0, y1], [z0, z1]],
            }
        }
    }

    /// Daftarkan/ubah blokstate pintu (facing + hinge) di sel daun.
    /// Hanya berlaku bila selnya memang berisi daun pintu.
    pub fn set_state_pintu(&mut self, x: i32, y: i32, z: i32, state: StatePintu) {
        if self.blok_di(x, y, z).daun_pintu() {
            self.pintu_state.insert((x, y, z), state);
        }
    }

    /// Blokstate pintu di sel daun; default Selatan + engsel Kiri
    /// bila tidak terdaftar (daun yang ditaruh manual di uji).
    fn state_pintu(&self, x: i32, y: i32, z: i32) -> StatePintu {
        self.pintu_state
            .get(&(x, y, z))
            .copied()
            .unwrap_or_default()
    }

    /// Apakah AABB pemain menembus daun pintu (tertutup/terbuka) di
    /// (x,y,z). Pintu terbuka Minecraft tetap punya collision shape.
    /// Pintu Minecraft tipis: pemain hanya tertahan di panelnya,
    /// bukan di seluruh kubus, jadi bisa berdiri di ambang pintu.
    fn menabrak_daun_pintu(
        &self,
        x: i32,
        y: i32,
        z: i32,
        kaki: Vec3,
        radius: f32,
        tinggi: f32,
    ) -> bool {
        const EPS: f32 = 0.0001;
        let kotak = self.kotak_daun_pintu(x, y, z, self.blok_di(x, y, z) == Block::Door);
        let [[px0, px1], [py0, py1], [pz0, pz1]] = kotak;
        let (ax0, ax1) = (kaki.x - radius, kaki.x + radius);
        let (ay0, ay1) = (kaki.y, kaki.y + tinggi);
        let (az0, az1) = (kaki.z - radius, kaki.z + radius);
        ax0 < px1 - EPS
            && ax1 > px0 + EPS
            && ay0 < py1 - EPS
            && ay1 > py0 + EPS
            && az0 < pz1 - EPS
            && az1 > pz0 + EPS
    }

    fn aabb_menembus_kotak(kaki: Vec3, radius: f32, tinggi: f32, kotak: [[f32; 2]; 3]) -> bool {
        const EPS: f32 = 0.0001;
        let [[px0, px1], [py0, py1], [pz0, pz1]] = kotak;
        kaki.x - radius < px1 - EPS
            && kaki.x + radius > px0 + EPS
            && kaki.y < py1 - EPS
            && kaki.y + tinggi > py0 + EPS
            && kaki.z - radius < pz1 - EPS
            && kaki.z + radius > pz0 + EPS
    }

    /// Collision pagar Minecraft: tiang + lengan koneksi, tinggi
    /// efektif 1,5 blok (tidak bisa dilompati begitu saja), bukan
    /// kubus penuh 1x1x1.
    /// Kotak base model stairs Minecraft untuk blok atap di tepi
    /// cincin atap: slab bawah penuh 0..8/16 + anak tangga atas
    /// 8..16/16 di sisi dalam (menjauhi tepi luar). Sudut luar =
    /// tangga sudut: anak tangga atas hanya kuadran dalam. Blok
    /// atap interior/ridge (semua tetangga atap) tetap kubus penuh.
    /// `None` bila bukan tepi atap.
    fn kotak_tangga_atap(&self, x: i32, y: i32, z: i32) -> Option<Vec<[[f32; 2]; 3]>> {
        let blok = self.blok_di(x, y, z);
        if !blok.keluarga_atap() {
            return None;
        }
        // Arah keluar: tetangga selevel bukan atap dan bukan trim
        // lisplang sudut; sisi dalam harus atap (cincin bertingkat)
        // atau blok di atas sisi dalam adalah atap lapis berikut.
        let mut keluar: Vec<(i32, i32)> = Vec::new();
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let tetangga = self.blok_di(x + dx, y, z + dz);
            let dalam = self.blok_di(x - dx, y, z - dz);
            let dalam_atas = self.blok_di(x - dx, y + 1, z - dz);
            if !tetangga.keluarga_atap()
                && tetangga != Block::TrimWood
                && (dalam.keluarga_atap() || dalam_atas.keluarga_atap())
            {
                keluar.push((dx, dz));
            }
        }
        if keluar.is_empty() || keluar.len() > 2 {
            return None;
        }
        let (fx, fy, fz) = (x as f32, y as f32, z as f32);
        let mut kotak = vec![[[fx, fx + 1.0], [fy, fy + 0.5], [fz, fz + 1.0]]];
        // Rentang anak tangga atas: setengah/kuadran sisi dalam.
        let (mut x0, mut x1, mut z0, mut z1) = (fx, fx + 1.0, fz, fz + 1.0);
        for (dx, dz) in &keluar {
            if *dx > 0 {
                x1 = fx + 0.5;
            } else if *dx < 0 {
                x0 = fx + 0.5;
            }
            if *dz > 0 {
                z1 = fz + 0.5;
            } else if *dz < 0 {
                z0 = fz + 0.5;
            }
        }
        kotak.push([[x0, x1], [fy + 0.5, fy + 1.0], [z0, z1]]);
        Some(kotak)
    }

    /// Kotak collision/model tangga: slab bawah 0..8/16 penuh +
    /// anak tangga atas 8..16/16 di setengah sisi arah naik.
    fn kotak_tangga(&self, x: i32, y: i32, z: i32) -> Vec<[[f32; 2]; 3]> {
        let (fx, fy, fz) = (x as f32, y as f32, z as f32);
        let atas = match self.blok_di(x, y, z) {
            Block::TanggaPapanUtara => [[fx, fx + 1.0], [fy + 0.5, fy + 1.0], [fz, fz + 0.5]],
            Block::TanggaPapanSelatan => {
                [[fx, fx + 1.0], [fy + 0.5, fy + 1.0], [fz + 0.5, fz + 1.0]]
            }
            Block::TanggaPapanTimur => [[fx + 0.5, fx + 1.0], [fy + 0.5, fy + 1.0], [fz, fz + 1.0]],
            _ => [[fx, fx + 0.5], [fy + 0.5, fy + 1.0], [fz, fz + 1.0]],
        };
        vec![[[fx, fx + 1.0], [fy, fy + 0.5], [fz, fz + 1.0]], atas]
    }

    fn menabrak_pagar(&self, x: i32, y: i32, z: i32, kaki: Vec3, radius: f32, tinggi: f32) -> bool {
        let (fx, fy, fz) = (x as f32, y as f32, z as f32);
        let mut kotak = vec![[
            [fx + 6.0 / 16.0, fx + 10.0 / 16.0],
            [fy, fy + 1.5],
            [fz + 6.0 / 16.0, fz + 10.0 / 16.0],
        ]];
        for (dx, dz) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            if !self.pagar_terhubung(x + dx, y, z + dz) {
                continue;
            }
            let lengan = if dx == 0 {
                let (z0, z1) = if dz < 0 {
                    (fz, fz + 6.0 / 16.0)
                } else {
                    (fz + 10.0 / 16.0, fz + 1.0)
                };
                [
                    [fx + 6.0 / 16.0, fx + 10.0 / 16.0],
                    [fy, fy + 1.5],
                    [z0, z1],
                ]
            } else {
                let (x0, x1) = if dx < 0 {
                    (fx, fx + 6.0 / 16.0)
                } else {
                    (fx + 10.0 / 16.0, fx + 1.0)
                };
                [
                    [x0, x1],
                    [fy, fy + 1.5],
                    [fz + 6.0 / 16.0, fz + 10.0 / 16.0],
                ]
            };
            kotak.push(lengan);
        }
        kotak
            .iter()
            .any(|k| Self::aabb_menembus_kotak(kaki, radius, tinggi, *k))
    }

    /// Apakah AABB pemain (kaki di `kaki`, radius, tinggi) menabrak blok padat.
    ///
    /// Milestone 12: batas AABB eksklusif (epsilon 1e-4). Sebelumnya
    /// blok yang hanya MENYENTUH tepi AABB (tepi tepat di batas blok)
    /// ikut dihitung menabrak, sehingga karakter nyangkut/jitter saat
    /// meluncur di dinding, di celah 1 blok, dan di kusen pintu.
    pub fn menabrak(&self, kaki: Vec3, radius: f32, tinggi: f32) -> bool {
        const EPS: f32 = 0.0001;
        let x0 = (kaki.x - radius + EPS).floor() as i32;
        let x1 = (kaki.x + radius - EPS).floor() as i32;
        // Pagar setinggi 1,5 bisa menahan pemain yang kakinya sudah
        // di sel di atas blok pagar, jadi sel bawah ikut diperiksa.
        let y0 = (kaki.y + EPS).floor() as i32 - 1;
        let y1 = (kaki.y + tinggi - EPS).floor() as i32;
        // Panel pintu selalu di dalam sel daunnya (tertutup rata
        // sisi facing, terbuka strip di tepi hinge), jadi cukup sel
        // yang disinggahi AABB yang diperiksa.
        let z_asli0 = (kaki.z - radius + EPS).floor() as i32;
        let z_asli1 = (kaki.z + radius - EPS).floor() as i32;
        let z0 = z_asli0;
        let z1 = z_asli1;
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let blok = self.blok_di(x, y, z);
                    if blok.daun_pintu() {
                        if self.menabrak_daun_pintu(x, y, z, kaki, radius, tinggi) {
                            return true;
                        }
                    } else if blok == Block::Fence {
                        if self.menabrak_pagar(x, y, z, kaki, radius, tinggi) {
                            return true;
                        }
                    } else if matches!(
                        blok,
                        Block::AwningRed | Block::AwningTeal | Block::AwningPurple
                    ) {
                        let kotak = [
                            [x as f32, x as f32 + 1.0],
                            [y as f32 + 0.5, y as f32 + 1.0],
                            [z as f32, z as f32 + 1.0],
                        ];
                        if Self::aabb_menembus_kotak(kaki, radius, tinggi, kotak) {
                            return true;
                        }
                    } else if blok.keluarga_tangga() {
                        if self
                            .kotak_tangga(x, y, z)
                            .iter()
                            .any(|k| Self::aabb_menembus_kotak(kaki, radius, tinggi, *k))
                        {
                            return true;
                        }
                    } else if blok.keluarga_atap() {
                        if let Some(kotak) = self.kotak_tangga_atap(x, y, z) {
                            if kotak
                                .iter()
                                .any(|k| Self::aabb_menembus_kotak(kaki, radius, tinggi, *k))
                            {
                                return true;
                            }
                        } else if y >= (kaki.y + EPS).floor() as i32
                            && (z_asli0..=z_asli1).contains(&z)
                        {
                            return true;
                        }
                    } else if let Some(tinggi_model) = blok.tinggi_model() {
                        let kotak = [
                            [x as f32, x as f32 + 1.0],
                            [y as f32, y as f32 + tinggi_model],
                            [z as f32, z as f32 + 1.0],
                        ];
                        if Self::aabb_menembus_kotak(kaki, radius, tinggi, kotak) {
                            return true;
                        }
                    } else if blok.solid()
                        && y >= (kaki.y + EPS).floor() as i32
                        && (z_asli0..=z_asli1).contains(&z)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Permukaan padat tertinggi di (x,z) yang tidak melebihi `y_maks`
    /// (mendarat di lantai/atap yang benar, bukan permukaan tertinggi
    /// dunia seperti kanopi pohon atau atap di atas kepala).
    pub fn permukaan_bawah(&self, x: f32, z: f32, y_maks: f32) -> f32 {
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        let atas = (y_maks.floor() as i32).min(self.asal.y + self.tinggi - 1);
        for y in (self.asal.y..=atas).rev() {
            let blok = self.blok_di(bx, y, bz);
            if blok == Block::Fence && y as f32 + 1.5 <= y_maks + 0.01 {
                return y as f32 + 1.5;
            }
            if blok.keluarga_tangga() {
                let di_atas = match blok {
                    Block::TanggaPapanUtara => z.fract() < 0.5,
                    Block::TanggaPapanSelatan => z.fract() >= 0.5,
                    Block::TanggaPapanTimur => x.fract() >= 0.5,
                    _ => x.fract() < 0.5,
                };
                let permukaan = y as f32 + if di_atas { 1.0 } else { 0.5 };
                if permukaan <= y_maks + 0.01 {
                    return permukaan;
                }
                continue;
            }
            if let Some(tinggi) = blok.tinggi_model() {
                if y as f32 + tinggi <= y_maks + 0.01 {
                    return y as f32 + tinggi;
                }
                continue;
            }
            if blok.solid() {
                return (y + 1) as f32;
            }
        }
        self.asal.y as f32
    }

    /// Tempelkan kaki tepat di permukaan blok padat di bawahnya setelah
    /// gerak vertikal terhenti. Bila jatuh cepat membuat kaki sudah
    /// masuk KE DALAM blok (mis. kaki 0,1 sementara permukaan blok 1,0),
    /// kaki diangkat ke permukaan - bukan dibiarkan tertanam, karena
    /// pemain yang tertanam tidak bisa bergerak sama sekali ("glitch di
    /// ujung blok"). `kaki` dikembalikan apa adanya bila hasil tempel
    /// justru menabrak (mis. langit-langit sangat rendah).
    pub fn tempelkan_permukaan(&self, kaki: Vec3, radius: f32, tinggi: f32) -> Vec3 {
        let permukaan = self.permukaan_bawah(kaki.x, kaki.z, kaki.y + 0.01);
        let calon = vec3(kaki.x, permukaan, kaki.z);
        if self.menabrak(calon, radius, tinggi) {
            kaki
        } else {
            calon
        }
    }

    /// Posisi bebas terdekat dari `kaki` (depenetration/unstuck aman):
    /// coba naik bertahap lalu cincin menyebar. `None` bila semua
    /// kandidat dalam radius 3 blok tetap menabrak.
    pub fn posisi_bebas_terdekat(&self, kaki: Vec3, radius: f32, tinggi: f32) -> Option<Vec3> {
        if !self.menabrak(kaki, radius, tinggi) {
            return Some(kaki);
        }
        for dy in [0.51f32, 1.02, 1.53, 2.04] {
            // Snap ke permukaan agar hasil unstuck tidak melayang.
            let terangkat = kaki + vec3(0.0, dy, 0.0);
            let permukaan = self.permukaan_bawah(terangkat.x, terangkat.z, terangkat.y + 0.01);
            let calon = vec3(terangkat.x, permukaan.max(kaki.y), terangkat.z);
            if !self.menabrak(calon, radius, tinggi) {
                return Some(calon);
            }
        }
        for ring in 1..=6 {
            let jarak = ring as f32 * 0.5;
            for sudut in 0..16 {
                let a = sudut as f32 * std::f32::consts::TAU / 16.0;
                for dy in [0.0f32, 1.02] {
                    let calon = vec3(
                        kaki.x + a.cos() * jarak,
                        kaki.y + dy,
                        kaki.z + a.sin() * jarak,
                    );
                    if !self.menabrak(calon, radius, tinggi) {
                        // Turunkan ke permukaan di bawahnya bila ada.
                        let y = self.permukaan_bawah(calon.x, calon.z, calon.y + 0.01);
                        let turun = vec3(calon.x, y, calon.z);
                        return Some(if self.menabrak(turun, radius, tinggi) {
                            calon
                        } else {
                            turun
                        });
                    }
                }
            }
        }
        None
    }

    // --- Milestone 13: air + spawn aman ---

    /// Apakah titik ini berada di dalam air (di bawah permukaan air
    /// bloknya). Permukaan blok air teratas setinggi
    /// `TINGGI_PERMUKAAN_AIR` (0,875) dari dasar blok, sama seperti
    /// mesh-nya; blok air yang tertutup air di atasnya penuh 1,0.
    /// Titik tepat di permukaan (y == permukaan) dianggap tidak di
    /// air, seperti mata yang baru muncul di permukaan Minecraft.
    pub fn titik_di_air(&self, titik: Vec3) -> bool {
        let (bx, by, bz) = (
            titik.x.floor() as i32,
            titik.y.floor() as i32,
            titik.z.floor() as i32,
        );
        if self.blok_di(bx, by, bz) != Block::Water {
            return false;
        }
        let permukaan = if self.blok_di(bx, by + 1, bz) == Block::Water {
            by as f32 + 1.0
        } else {
            by as f32 + TINGGI_PERMUKAAN_AIR
        };
        titik.y < permukaan
    }

    /// Bagian tubuh mana yang di air, untuk pemain/NPC dengan kaki
    /// di `kaki` dan tinggi AABB `tinggi` (pemain 1,8):
    /// mengembalikan `(badan_di_air, mata_di_air)`.
    /// - `badan_di_air`: titik 0,1 di atas kaki atau titik tengah
    ///   badan di air (cukup untuk mulai berenang/melambat);
    /// - `mata_di_air`: mata di `kaki.y + 1,62` untuk tinggi 1,8
    ///   (diskalakan 0,9 * tinggi untuk tinggi lain) di air
    ///   (untuk overlay/fog bawah air + napas).
    pub fn bagian_di_air(&self, kaki: Vec3, tinggi: f32) -> (bool, bool) {
        let badan = self.titik_di_air(kaki + vec3(0.0, 0.1, 0.0))
            || self.titik_di_air(kaki + vec3(0.0, tinggi * 0.5, 0.0));
        let mata_y = if (tinggi - TINGGI_PEMAIN).abs() < 0.01 {
            TINGGI_MATA_PEMAIN
        } else {
            tinggi * 0.9
        };
        let mata = self.titik_di_air(kaki + vec3(0.0, mata_y, 0.0));
        (badan, mata)
    }

    /// Apakah posisi kaki ini aman untuk spawn/posisi tersimpan:
    /// di dalam dunia, berdiri di permukaan padat kering (permukaan
    /// tepat di bawah kaki), AABB pemain 0,6x1,8 tidak menabrak,
    /// dan badan/mata tidak di air. Ini validasi posisi diam
    /// (spawn, fast travel, muat simpanan), bukan posisi gerak per
    /// frame: posisi melompat/berenang yang sah akan ditolak.
    pub fn posisi_aman(&self, kaki: Vec3) -> bool {
        if !kaki.x.is_finite() || !kaki.y.is_finite() || !kaki.z.is_finite() {
            return false;
        }
        let (min_x, min_z) = (self.asal.x as f32 + 0.5, self.asal.z as f32 + 0.5);
        let (maks_x, maks_z) = (
            (self.asal.x + self.lebar) as f32 - 0.5,
            (self.asal.z + self.dalam) as f32 - 0.5,
        );
        if kaki.x < min_x
            || kaki.x > maks_x
            || kaki.z < min_z
            || kaki.z > maks_z
            || kaki.y < self.asal.y as f32
            || kaki.y > (self.asal.y + self.tinggi) as f32 - TINGGI_PEMAIN
        {
            return false;
        }
        if self.menabrak(kaki, RADIUS_PEMAIN, TINGGI_PEMAIN) {
            return false;
        }
        let (badan, mata) = self.bagian_di_air(kaki, TINGGI_PEMAIN);
        if badan || mata {
            return false;
        }
        // Berdiri di permukaan padat kering: blok di bawah kaki
        // padat (bukan air) dan permukaannya tidak jauh di bawah.
        let bawah = self.blok_di(
            kaki.x.floor() as i32,
            (kaki.y - 0.01).floor() as i32,
            kaki.z.floor() as i32,
        );
        if !bawah.solid() {
            return false;
        }
        let permukaan = self.permukaan_bawah(kaki.x, kaki.z, kaki.y + 0.01);
        (kaki.y - permukaan).abs() <= 0.51
    }

    /// Integrasi vertikal lompat/jatuh (velocity Verlet): tinggi
    /// lompat tidak menyusut di FPS rendah. Cara lama (gravitasi
    /// dikurangkan sebelum bergerak) membuat apex hanya ~0,90 blok
    /// pada dt 0,05 dan ~0,98 pada 30 FPS sehingga pemain tidak bisa
    /// naik 1 blok, padahal parameter Minecraft-nya (v0 8,4,
    /// gravitasi 32) memberi apex 1,10 blok. Mengembalikan
    /// (delta_y, kecepatan_y_baru).
    pub fn langkah_lompat(kecepatan_y: f32, dt: f32, gravitasi: f32) -> (f32, f32) {
        let delta_y = kecepatan_y * dt - 0.5 * gravitasi * dt * dt;
        let baru = (kecepatan_y - gravitasi * dt).max(-39.2);
        (delta_y, baru)
    }

    /// Satu kandidat spawn di kolom (bx, bz): permukaan padat kering
    /// terbaik menurut aturan `titik_spawn_aman`, atau `None`.
    /// `ketat`: tolak permukaan di bawah atap/kanopi/awning lapak
    /// (ada blok padat dalam 6 blok di atas kepala) dan permukaan
    /// berupa daun/pagar/atap/awning.
    fn kandidat_spawn(&self, bx: i32, bz: i32, target: Vec3, ketat: bool) -> Option<Vec3> {
        let mut terbaik: Option<Vec3> = None;
        for y in self.asal.y..self.asal.y + self.tinggi {
            let penopang = self.blok_di(bx, y, bz);
            if !penopang.solid() {
                continue;
            }
            let kaki = vec3(bx as f32 + 0.5, (y + 1) as f32, bz as f32 + 0.5);
            // Target datar (distrik kota, y<=2,5): permukaan tidak
            // boleh melonjak >2,5 di atas target (atap/kanopi/lapak
            // bukan tempat tiba) dan tidak di lubang dalam.
            // Target gunung (y>2,5): izinkan permukaan lereng di
            // sekitar ketinggian target.
            let selisih = kaki.y - target.y;
            let tinggi_ok = if target.y <= 2.5 {
                (-0.51..=2.5).contains(&selisih)
            } else {
                (-7.0..=7.0).contains(&selisih)
            };
            if !tinggi_ok {
                continue;
            }
            if ketat
                && (penopang.daun()
                    || matches!(
                        penopang,
                        Block::Fence
                            | Block::Roof
                            | Block::RoofTeal
                            | Block::RoofSlate
                            | Block::AwningRed
                            | Block::AwningTeal
                            | Block::AwningPurple
                    ))
            {
                continue;
            }
            if !self.posisi_aman(kaki) {
                continue;
            }
            if ketat {
                // Langit terbuka di atas kepala: tidak di bawah
                // atap/kanopi daun/awning lapak.
                let tertutup = (2..=6).any(|dy| self.blok_di(bx, y + 1 + dy, bz).solid());
                if tertutup {
                    continue;
                }
            }
            if terbaik.is_none_or(|t: Vec3| (kaki.y - target.y).abs() < (t.y - target.y).abs()) {
                terbaik = Some(kaki);
            }
        }
        terbaik
    }

    /// Titik spawn/tiba aman terdekat dari `target`: tanah kering,
    /// bukan air di kaki/badan/mata, AABB pemain 0,6x1,8 bebas,
    /// permukaan padat, ruang kepala cukup, dan (selama masih ada
    /// pilihan) tidak di atas/di bawah atap, kanopi, atau awning
    /// lapak. Pencarian cincin/grid deterministik (offset diurut
    /// jarak, lalu dx, lalu dz) sampai `radius_cari`; bila belum
    /// ketemu radius diperluas sampai 48 blok sebelum jatuh ke
    /// `TITIK_SPAWN` yang divalidasi dengan pencarian yang sama.
    /// Semua pusat `DISTRIK` menghasilkan titik aman kering.
    pub fn titik_spawn_aman(&self, target: Vec3, radius_cari: f32) -> Vec3 {
        if !target.x.is_finite() || !target.y.is_finite() || !target.z.is_finite() {
            return self.titik_spawn_aman(TITIK_SPAWN, 16.0);
        }
        let target = vec3(
            target.x.clamp(
                self.asal.x as f32 + 1.0,
                (self.asal.x + self.lebar) as f32 - 1.0,
            ),
            target
                .y
                .clamp(self.asal.y as f32, (self.asal.y + self.tinggi) as f32),
            target.z.clamp(
                self.asal.z as f32 + 1.0,
                (self.asal.z + self.dalam) as f32 - 1.0,
            ),
        );
        for radius in [radius_cari.max(1.0), radius_cari.max(24.0), 48.0] {
            for ketat in [true, false] {
                let r = radius.ceil() as i32;
                let mut offset: Vec<(i32, i32)> = Vec::new();
                for dz in -r..=r {
                    for dx in -r..=r {
                        if (dx * dx + dz * dz) as f32 <= radius * radius + 0.5 {
                            offset.push((dx, dz));
                        }
                    }
                }
                offset.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dx, dz));
                let (tx, tz) = (target.x.floor() as i32, target.z.floor() as i32);
                for (dx, dz) in offset {
                    if let Some(kaki) = self.kandidat_spawn(tx + dx, tz + dz, target, ketat) {
                        return kaki;
                    }
                }
            }
        }
        // Fallback terakhir: plaza spawn yang divalidasi; pencarian
        // di sekitarnya sendiri tidak boleh rekursi tanpa henti,
        // jadi hanya terima kandidat langsung di sana.
        if target.distance(TITIK_SPAWN) > 1.0 {
            let (tx, tz) = (TITIK_SPAWN.x.floor() as i32, TITIK_SPAWN.z.floor() as i32);
            for ketat in [true, false] {
                for r in 0..=8i32 {
                    for dz in -r..=r {
                        for dx in -r..=r {
                            if dx.abs().max(dz.abs()) != r {
                                continue;
                            }
                            if let Some(kaki) =
                                self.kandidat_spawn(tx + dx, tz + dz, TITIK_SPAWN, ketat)
                            {
                                return kaki;
                            }
                        }
                    }
                }
            }
        }
        TITIK_SPAWN
    }

    /// Gerak horizontal dengan collision per sumbu (sliding dinding),
    /// step-assist naik 1 blok, dan corner-assist geser menyamping
    /// kecil agar tidak nyangkut di kusen/sudut/celah sempit.
    /// Dipakai pemain, NPC pejalan, dan uji simulasi jalur.
    pub fn gerak_dengan_collision(
        &self,
        mut posisi: Vec3,
        delta: Vec3,
        radius: f32,
        tinggi: f32,
        di_tanah: bool,
    ) -> Vec3 {
        for sumbu in 0..2 {
            let langkah = if sumbu == 0 {
                vec3(delta.x, 0.0, 0.0)
            } else {
                vec3(0.0, 0.0, delta.z)
            };
            if langkah.length_squared() == 0.0 {
                continue;
            }
            let calon = posisi + langkah;
            if !self.menabrak(calon, radius, tinggi) {
                posisi = calon;
                continue;
            }
            // Step-assist: naik tepat di atas blok 1 tingkat. Kaki
            // ditempelkan ke permukaan blok (bukan melayang 1,02),
            // supaya menyentuh ujung blok tidak memantul ke atas
            // lalu jatuh lagi (glitch di ujung blok).
            if di_tanah {
                if let Some(atas) = self.atas_rintangan(calon, radius, tinggi, posisi.y + 1.10) {
                    let naik = vec3(calon.x, atas, calon.z);
                    if !self.menabrak(naik, radius, tinggi) {
                        posisi = naik;
                        continue;
                    }
                }
            }
            // Corner-assist: geser tegak lurus +-0,18 lalu coba lagi;
            // membantu masuk pintu/celah tanpa harus presisi piksel.
            let tegak = if sumbu == 0 {
                vec3(0.0, 0.0, 1.0)
            } else {
                vec3(1.0, 0.0, 0.0)
            };
            for geser in [0.18f32, -0.18, 0.34, -0.34] {
                let calon2 = posisi + tegak * geser + langkah;
                if !self.menabrak(posisi + tegak * geser, radius, tinggi)
                    && !self.menabrak(calon2, radius, tinggi)
                {
                    posisi = calon2;
                    break;
                }
                if di_tanah {
                    if let Some(atas2) =
                        self.atas_rintangan(calon2, radius, tinggi, posisi.y + 1.10)
                    {
                        let naik2 = vec3(calon2.x, atas2, calon2.z);
                        if !self.menabrak(naik2, radius, tinggi) {
                            posisi = naik2;
                            break;
                        }
                    }
                }
            }
        }
        posisi
    }

    /// Tinggi puncak rintangan padat di dalam AABB `posisi` yang
    /// puncaknya di antara kaki dan `y_maks` (untuk step-assist).
    /// `None` bila tidak ada rintangan yang bisa dinaiki satu tingkat.
    /// Dipakai agar kaki ditempelkan tepat di atas blok (bukan
    /// melayang 1,02 blok lalu jatuh lagi = glitch ujung blok).
    fn atas_rintangan(&self, posisi: Vec3, radius: f32, tinggi: f32, y_maks: f32) -> Option<f32> {
        const EPS: f32 = 0.0001;
        let x0 = (posisi.x - radius + EPS).floor() as i32;
        let x1 = (posisi.x + radius - EPS).floor() as i32;
        let z0 = (posisi.z - radius + EPS).floor() as i32;
        let z1 = (posisi.z + radius - EPS).floor() as i32;
        let y0 = posisi.y.floor() as i32;
        let y1 = (y_maks.floor() as i32).min(y0 + 1);
        let mut atas: Option<f32> = None;
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let blok = self.blok_di(x, y, z);
                    if blok.solid() {
                        // Puncak model tipis (path 15/16, karpet
                        // 1/16) agar step-assist menempel tepat di
                        // permukaannya, bukan melayang 1 blok.
                        let puncak = y as f32 + blok.tinggi_model().unwrap_or(1.0);
                        if puncak > posisi.y + EPS && puncak <= y_maks + EPS {
                            atas = Some(atas.map_or(puncak, |a: f32| a.max(puncak)));
                        }
                    }
                }
            }
        }
        let _ = tinggi;
        atas
    }

    /// Gerak vertikal dengan sub-langkah maksimal 0,2 blok. Tanpa ini
    /// jatuh cepat (hingga 39,2 blok/dtk × dt 0,05 = 1,96 blok per
    /// frame) bisa melompati blok di ujung tepi: sampel tunggal
    /// `menabrak` di titik akhir tidak melihat blok yang dilewati,
    /// sehingga pemain menembus lantai/tepi (glitch ujung blok).
    /// Mengembalikan posisi baru dan `true` bila terhenti blok padat.
    pub fn gerak_vertikal(
        &self,
        posisi: Vec3,
        delta_y: f32,
        radius: f32,
        tinggi: f32,
    ) -> (Vec3, bool) {
        if delta_y == 0.0 {
            return (posisi, self.menabrak(posisi, radius, tinggi));
        }
        let langkah = (delta_y.abs() / 0.2).ceil().clamp(1.0, 64.0);
        let per = delta_y / langkah;
        let mut pos = posisi;
        for _ in 0..langkah as usize {
            let calon = pos + vec3(0.0, per, 0.0);
            if self.menabrak(calon, radius, tinggi) {
                return (pos, true);
            }
            pos = calon;
        }
        (pos, false)
    }

    /// Daftar bukaan pintu bangunan (x kolom pintu, z fasad).
    pub fn daftar_pintu(&self) -> &[(i32, i32)] {
        &self.pintu_bangunan
    }

    /// Daun pintu di (x,y,z)? Pintu selalu 1 kolom x 2 tinggi (standar
    /// Minecraft); dari blok mana pun di kolom itu, dasar kolom
    /// pintunya bisa ditemukan dengan menelusuri ke bawah sampai
    /// ketemu blok bukan-pintu.
    fn kolom_pintu(&self, x: i32, y: i32, z: i32) -> Option<(i32, i32, i32)> {
        if !self.blok_di(x, y, z).daun_pintu() {
            return None;
        }
        let mut y_dasar = y;
        while y_dasar > self.asal.y && self.blok_di(x, y_dasar - 1, z).daun_pintu() {
            y_dasar -= 1;
        }
        Some((x, y_dasar, z))
    }

    /// Pintu terdekat dari posisi mata pemain, dipakai prompt F.
    /// Jarak dihitung sebagai jarak titik-ke-kotak kolom pintu
    /// (x..x+1, y dasar..+2, z..z+1), bukan ke satu titik tengah daun:
    /// pintu di teras/undakan jadi tetap terjangkau walau pemain
    /// berdiri sedikit di bawah/atasnya, sama seperti reach Minecraft.
    /// Hasilnya kolom pintu (x, y dasar, z).
    pub fn pintu_terdekat(&self, posisi: Vec3, jangkauan: f32) -> Option<(i32, i32, i32)> {
        let (px, py, pz) = (
            posisi.x.floor() as i32,
            posisi.y.floor() as i32,
            posisi.z.floor() as i32,
        );
        // Pemindaian blok harus selebar JANGKAUAN, bukan tetap ±2 sel:
        // sebelumnya pintu berjarak 2,5-2,8 blok (masih terjangkau)
        // tidak pernah ketemu karena selnya di luar loop.
        let r = (jangkauan.ceil() as i32 + 1).clamp(1, 8);
        let mut terbaik: Option<(f32, (i32, i32, i32))> = None;
        for dz in -r..=r {
            for dx in -r..=r {
                let (x, z) = (px + dx, pz + dz);
                // Cari daun pintu di kolom ini (x, z) pada rentang tinggi
                // mata pemain +-3 blok.
                let daun = (py - 3..=py + 3).find(|&y| self.blok_di(x, y, z).daun_pintu());
                let Some(y) = daun else { continue };
                let Some((kx, y_dasar, kz)) = self.kolom_pintu(x, y, z) else {
                    continue;
                };
                let (bx0, bx1) = (kx as f32, kx as f32 + 1.0);
                let (by0, by1) = (y_dasar as f32, y_dasar as f32 + 2.0);
                let (bz0, bz1) = (kz as f32, kz as f32 + 1.0);
                let dx_ = (bx0 - posisi.x).max(0.0).max(posisi.x - bx1);
                let dy_ = (by0 - posisi.y).max(0.0).max(posisi.y - by1);
                let dz_ = (bz0 - posisi.z).max(0.0).max(posisi.z - bz1);
                let d = (dx_ * dx_ + dy_ * dy_ + dz_ * dz_).sqrt();
                if d <= jangkauan
                    && match terbaik {
                        None => true,
                        Some((bd, _)) => d < bd,
                    }
                {
                    terbaik = Some((d, (kx, y_dasar, kz)));
                }
            }
        }
        terbaik.map(|(_, k)| k)
    }

    /// Buka/tutup pintu di kolom (x,y,z). Mengembalikan status baru:
    /// `true` bila sekarang terbuka.
    ///
    /// Daun pintu 1 kolom x 2 tinggi (standar Minecraft): kedua sel
    /// daun diubah bersama, lalu mesh chunk yang berisi daun dibangun
    /// ulang supaya perubahan langsung terlihat tanpa menunggu
    /// streaming. Blokstate facing/hinge tidak berubah saat toggle.
    pub fn toggel_pintu(&mut self, x: i32, y: i32, z: i32) -> bool {
        let Some((kx, y_dasar, kz)) = self.kolom_pintu(x, y, z) else {
            return false;
        };
        let terbuka_sekarang = self.blok_di(kx, y_dasar, kz) == Block::Door;
        let baru = if terbuka_sekarang {
            Block::DoorClosed
        } else {
            Block::Door
        };
        for ty in y_dasar..y_dasar + 2 {
            self.taruh(kx, ty, kz, baru);
        }
        // Panel pintu (tertutup/terbuka) selalu berada di dalam sel
        // daunnya sendiri, jadi cukup chunk sel pintu yang dimesh ulang.
        self.mesh_chunk_paksa((kx.div_euclid(CHUNK), kz.div_euclid(CHUNK)), true);
        !terbuka_sekarang
    }

    /// Apakah pintu di kolom (x,y,z) sedang terbuka.
    pub fn pintu_terbuka(&self, x: i32, y: i32, z: i32) -> bool {
        self.kolom_pintu(x, y, z)
            .is_some_and(|(kx, ky, kz)| self.blok_di(kx, ky, kz) == Block::Door)
    }

    // --- Generasi dunia plaza ---

    pub fn plaza() -> Self {
        Self::plaza_dengan_atlas(true)
    }

    /// Dunia plaza tanpa atlas GPU untuk uji simulasi headless.
    #[cfg(test)]
    pub fn plaza_uji() -> Self {
        Self::plaza_dengan_atlas(false)
    }

    fn plaza_dengan_atlas(atlas: bool) -> Self {
        // Milestone 11C: 256x256, y -8..39. Hanya chunk sekitar spawn
        // yang dimesh sinkron (screenshot awal tidak bolong); sisanya
        // streaming saat pemain mendekat/fast travel.
        let mut w = Self::kosong_dengan_atlas(
            UKURAN_DUNIA,
            TINGGI_DUNIA,
            UKURAN_DUNIA,
            ivec3(-BATAS_DUNIA, ASAL_Y_DUNIA, -BATAS_DUNIA),
            atlas,
        );
        w.bangkitkan_terrain();
        w.bangkitkan_bangunan();
        w.bangkitkan_vegetasi();
        w.bersihkan_koridor_jalan();
        w.bersihkan_jalur_pintu();
        w.pasang_daun_pintu();
        w.siapkan_area(TITIK_SPAWN, 44.0);
        w
    }

    fn bangkitkan_terrain(&mut self) {
        for z in -BATAS_DUNIA..BATAS_DUNIA {
            for x in -BATAS_DUNIA..BATAS_DUNIA {
                let h = tinggi_tanah(x, z);
                let (fx, fz) = (x as f32, z as f32);
                // Milestone 13: material dasar perairan dibedakan.
                // Kanal kota berdinding/dasar batu (stonebrick/cobble/
                // gravel), bukan hamparan pasir raksasa; sungai alam
                // dasarnya campuran gravel/dirt/sand dan pasir hanya
                // di pantai tepi dangkal; kolam campuran gravel/dirt.
                let d_kanal = (fz - kanal_z(x)).abs();
                let d_sungai = (fz - sungai_besar_z(x)).abs();
                let di_kanal = x.abs() <= 48 && d_kanal < 5.0;
                let di_sungai = d_sungai < 9.5;
                let di_kolam = ((fx + 23.0).powi(2) + (fz - 13.0).powi(2)).sqrt() < 6.5
                    || ((fx + 32.0).powi(2) + (fz + 74.0).powi(2)).sqrt() < 7.0
                    || ((fx + 192.0).powi(2) + (fz + 64.0).powi(2)).sqrt() < 11.0;
                let acak_dasar = hash2(x, z, 913) % 100;
                for y in ASAL_Y_DUNIA..h {
                    let blok = if y == h - 1 {
                        if di_jalan(x, z) && h == 0 {
                            Block::Path
                        } else if di_trotoar(x, z) && h == 0 {
                            Block::Cobble
                        } else if di_kanal && h < 0 {
                            // Dasar + dinding ledge kanal kota.
                            match acak_dasar {
                                0..=54 => Block::StoneBrick,
                                55..=84 => Block::Cobble,
                                _ => Block::Gravel,
                            }
                        } else if di_kanal && h == 0 && d_kanal < 4.6 {
                            // Tepi atas kanal: bibir stonebrick.
                            Block::StoneBrick
                        } else if di_sungai && h <= -3 {
                            // Dasar sungai alam.
                            match acak_dasar {
                                0..=49 => Block::Gravel,
                                50..=74 => Block::Dirt,
                                _ => Block::Sand,
                            }
                        } else if di_sungai && h < 0 {
                            // Tepi dangkal sungai: pasir + gravel.
                            if acak_dasar < 55 {
                                Block::Sand
                            } else {
                                Block::Gravel
                            }
                        } else if di_sungai && h == 0 && d_sungai < 8.5 {
                            // Pantai pasir hanya selapis tepi dangkal.
                            Block::Sand
                        } else if di_kolam && h < 0 {
                            match acak_dasar {
                                0..=44 => Block::Gravel,
                                45..=79 => Block::Dirt,
                                _ => Block::Sand,
                            }
                        } else if di_kolam && h == 0 {
                            if acak_dasar < 40 {
                                Block::Sand
                            } else {
                                Block::Grass
                            }
                        } else if h >= 18 {
                            Block::Snow
                        } else if h >= 8 {
                            if hash2(x, z, 31).is_multiple_of(5) {
                                Block::Gravel
                            } else {
                                Block::Stone
                            }
                        } else if h == 0 {
                            // Permukaan pad distrik: paving/kerikil kota,
                            // rumput untuk plaza/permukiman/taman/tani.
                            match pad_di(x, z) {
                                Some(1) => {
                                    if hash2(x, z, 61).is_multiple_of(6) {
                                        Block::Path
                                    } else {
                                        Block::Cobble
                                    }
                                }
                                Some(2) => {
                                    if hash2(x, z, 62).is_multiple_of(4) {
                                        Block::Cobble
                                    } else {
                                        Block::Gravel
                                    }
                                }
                                _ => Block::Grass,
                            }
                        } else {
                            Block::Grass
                        }
                    } else if y >= h - 4 {
                        // Bawah permukaan: dinding kanal batu, tepi
                        // sungai/kolam tanah-kerikil; bukan pasir tebal.
                        if di_kanal {
                            Block::Cobble
                        } else if di_sungai || di_kolam {
                            if acak_dasar < 35 {
                                Block::Gravel
                            } else {
                                Block::Dirt
                            }
                        } else {
                            Block::Dirt
                        }
                    } else {
                        Block::Stone
                    };
                    self.taruh(x, y, z, blok);
                }
                // Air mengisi cekungan kanal/sungai/kolam sampai
                // permukaan y=-1 (blok air teratas y=-2).
                if h < -1 {
                    for y in h..=-2 {
                        self.taruh(x, y, z, Block::Water);
                    }
                }
            }
        }
        // Jembatan kayu lama di atas kanal pada jalan utama (tetap).
        for z in 20..=28 {
            for x in -2..=2 {
                self.taruh(x, 0, z, Block::Planks);
            }
            let rel = if z == 20 || z == 28 {
                Block::Log
            } else {
                Block::Fence
            };
            self.taruh(-2, 1, z, rel);
            self.taruh(2, 1, z, rel);
            for x in -2..=2 {
                self.sel_jembatan.insert((x, 0, z));
            }
            self.sel_jembatan.insert((-2, 1, z));
            self.sel_jembatan.insert((2, 1, z));
        }
        for x in -1..=1 {
            self.taruh(x, 0, 19, Block::TanggaPapanSelatan);
            self.taruh(x, 0, 29, Block::TanggaPapanUtara);
        }
        // Jembatan pejalan kanal barat/timur + tiga jembatan sungai
        // besar (barat x=-64, utama x=0, timur x=64).
        self.jembatan(-32, 19, 29, 1);
        self.jembatan(32, 19, 29, 1);
        self.jembatan(-64, 70, 96, 2);
        self.jembatan(0, 72, 96, 2);
        self.jembatan(64, 74, 98, 2);
        // Jembatan sungai besar cincin luar (jalan cincin + cabang).
        self.jembatan(-176, 70, 98, 2);
        self.jembatan(176, 70, 98, 2);
        self.jembatan(88, 72, 98, 2);
        self.jembatan(-88, 72, 98, 2);
        // Jembatan kecil kolam taman kota (jalan cabang taman).
        self.jembatan(-32, -80, -68, 1);
        // Milestone 13: tangga/ledge stonebrick keluar kanal di
        // kedua tepi tiap 8 blok (termasuk dekat Galeri x=12):
        // anak tangga di tepi air (atas y=-1, menggantikan air),
        // ledge dinding, lalu landing bibir kanal (atas y=0).
        // Pemain di air bisa naik tangga -> ledge -> tepi dengan
        // step-assist 1 blok, tidak terkurung pagar/dinding.
        for &sx in TANGGA_KANAL_X {
            for x in [sx, sx + 1] {
                let zc = kanal_z(x).round() as i32;
                for arah in [-1i32, 1] {
                    // Anak tangga tepi air + ledge: atas y=-1.
                    self.taruh(x, -2, zc + arah * 3, Block::StoneBrick);
                    self.taruh(x, -2, zc + arah * 4, Block::StoneBrick);
                    // Landing bibir kanal: atas y=0, dan pastikan
                    // ruang di atas tangga bebas (bukan dekorasi).
                    self.taruh(x, -1, zc + arah * 5, Block::StoneBrick);
                    for dz in [3, 4, 5] {
                        for y in -1..=1 {
                            if self.blok_di(x, y, zc + arah * dz) == Block::Water {
                                self.taruh(x, y, zc + arah * dz, Block::Air);
                            }
                        }
                    }
                    self.taruh(x, 0, zc + arah * 5, Block::Air);
                    self.taruh(x, 1, zc + arah * 5, Block::Air);
                }
            }
        }
        // Jalan setapak mendaki gunung utara (switchback sederhana
        // mengikuti permukaan, dari ujung poros utara z=-100).
        for z in -116..=-100 {
            let cx = ((z + 100) as f32 * 0.35).sin() * 6.0;
            for dx in -1..=1 {
                let x = cx.round() as i32 + dx;
                let h = tinggi_tanah(x, z);
                if h > 0 {
                    self.taruh(x, h - 1, z, Block::Path);
                }
            }
        }
        // Air mancur plaza: bak batu, air, pilar, pancuran.
        for z in -4..=0 {
            for x in -2..=2 {
                let tepi = x == -2 || x == 2 || z == -4 || z == 0;
                self.taruh(
                    x,
                    0,
                    z,
                    if tepi {
                        Block::StoneBrick
                    } else {
                        Block::Water
                    },
                );
            }
        }
        self.taruh(0, 1, -2, Block::TrimWood);
        self.taruh(0, 2, -2, Block::Water);
        self.taruh(0, 3, -2, Block::Lamp);
    }

    /// Jembatan papan: dek y=0 selebar 2*setengah+1, rel pagar,
    /// pilar kayu ke dasar air, tiang lampu di ujung & tengah.
    fn jembatan(&mut self, x_pusat: i32, z0: i32, z1: i32, setengah: i32) {
        // Tangga akses di kedua ujung dek (dek y0, tanah y-1):
        // naik setengah blok lalu ke dek, bukan lompat paksa.
        let (za, zb) = (z0.min(z1), z0.max(z1));
        for x in x_pusat - setengah + 1..=x_pusat + setengah - 1 {
            if self.blok_di(x, 0, za - 1) == Block::Air {
                self.taruh(x, 0, za - 1, Block::TanggaPapanSelatan);
            }
            if self.blok_di(x, 0, zb + 1) == Block::Air {
                self.taruh(x, 0, zb + 1, Block::TanggaPapanUtara);
            }
        }
        for z in z0.min(z1)..=z0.max(z1) {
            for x in x_pusat - setengah..=x_pusat + setengah {
                self.taruh(x, 0, z, Block::Planks);
                self.sel_jembatan.insert((x, 0, z));
            }
            for x in [x_pusat - setengah, x_pusat + setengah] {
                let tiang_lampu = z == z0 || z == z1 || (z - z0) % 12 == 6;
                if tiang_lampu {
                    self.taruh(x, 1, z, Block::Log);
                    self.taruh(x, 2, z, Block::Lamp);
                    self.sel_jembatan.insert((x, 1, z));
                    self.sel_jembatan.insert((x, 2, z));
                } else {
                    self.taruh(x, 1, z, Block::Fence);
                    self.sel_jembatan.insert((x, 1, z));
                }
                if (z - z0) % 6 == 0 {
                    self.isi_kotak(ivec3(x, -4, z), ivec3(x, -1, z), Block::Log);
                }
            }
        }
    }

    /// Bangunan hollow dari blok: dinding, jendela kaca, pintu,
    /// tiang sudut kayu, lantai papan, atap bertingkat menjorok.
    #[allow(clippy::too_many_arguments)]
    fn bangunan(
        &mut self,
        x0: i32,
        z0: i32,
        x1: i32,
        z1: i32,
        dinding: Block,
        atap: Block,
        pintu_x: i32,
        tanda: Block,
    ) {
        self.bangunan_tinggi(x0, z0, x1, z1, 4, dinding, atap, pintu_x, tanda);
    }

    /// Varian bertingkat untuk bank/studio/gudang distrik baru.
    /// `tinggi_dinding` 4 = persis bangunan lama.
    #[allow(clippy::too_many_arguments)]
    fn bangunan_tinggi(
        &mut self,
        x0: i32,
        z0: i32,
        x1: i32,
        z1: i32,
        tinggi_dinding: i32,
        dinding: Block,
        atap: Block,
        pintu_x: i32,
        tanda: Block,
    ) {
        self.jumlah_bangunan += 1;
        self.jumlah_pintu += 1;
        self.jumlah_interior += 1;
        // Bukaan pintu 1 blok lebar x 2 tinggi (standar Minecraft),
        // dijepit agar selalu di dalam fasad. Milestone 12: pintu
        // 1 blok + daun pintu padat di jalur membuat karakter
        // nyangkut dan bangunan terasa tidak berpintu.
        let pintu_x = pintu_x.clamp(x0 + 1, (x1 - 2).max(x0 + 1));
        self.pintu_bangunan.push((pintu_x, z1));
        // Fondasi bata batu penuh sampai bawah datum + lantai papan.
        // Mencegah bangunan terlihat melayang dari sisi miring/tepi.
        self.isi_kotak(ivec3(x0, -5, z0), ivec3(x1, -2, z1), Block::StoneBrick);
        self.isi_kotak(ivec3(x0, -1, z0), ivec3(x1, -1, z1), Block::Planks);
        // Apron jalan mengelilingi bangunan, menyatu dengan tanah plaza.
        for x in x0 - 1..=x1 + 1 {
            for z in [z0 - 1, z1 + 1] {
                if self.blok_di(x, -1, z) != Block::Water {
                    self.taruh(x, -1, z, Block::Path);
                }
            }
        }
        for z in z0..=z1 {
            for x in [x0 - 1, x1 + 1] {
                if self.blok_di(x, -1, z) != Block::Water {
                    self.taruh(x, -1, z, Block::Path);
                }
            }
        }
        // Fasad berlapis (Milestone 9): alas bata batu, dinding utama
        // dengan jendela dua tingkat berbingkai, pita trim kayu gelap
        // di bawah atap, tiang sudut kayu. Tidak lagi kotak polos.
        for y in 0..tinggi_dinding {
            for x in x0..=x1 {
                for z in [z0, z1] {
                    let sudut = x == x0 || x == x1;
                    let kolom_jendela = (x - x0) % 3 == 1 && !sudut;
                    let jendela =
                        (y % 3 == 1 || y % 3 == 2) && y < tinggi_dinding - 1 && kolom_jendela;
                    let pintu = z == z1 && x == pintu_x && y < 2;
                    // Kusen kayu simetris mengapit daun 1 blok.
                    let kusen_pintu = z == z1 && (x == pintu_x - 1 || x == pintu_x + 1) && y < 3;
                    let blok = if pintu {
                        Block::Air
                    } else if sudut || kusen_pintu {
                        Block::Log
                    } else if y == 0 {
                        Block::StoneBrick
                    } else if y == tinggi_dinding - 1 {
                        Block::TrimWood
                    } else if jendela {
                        Block::Glass
                    } else {
                        dinding
                    };
                    self.taruh(x, y, z, blok);
                    // Daun jendela (shutter) + planter bunga di fasad depan.
                    if z == z1 && jendela && y == 2 && (x < pintu_x - 1 || x > pintu_x + 1) {
                        self.taruh(x - 1, y, z + 1, Block::TrimWood);
                        self.taruh(x + 1, y, z + 1, Block::TrimWood);
                    }
                    if z == z1 && kolom_jendela && y == 0 && (x < pintu_x - 2 || x > pintu_x + 3) {
                        self.taruh(x, 0, z + 1, Block::Crate);
                        self.taruh(x, 1, z + 1, Block::Bush);
                    }
                }
            }
            for z in z0..=z1 {
                for x in [x0, x1] {
                    let sudut = z == z0 || z == z1;
                    let jendela = (y % 3 == 1 || y % 3 == 2)
                        && y < tinggi_dinding - 1
                        && !sudut
                        && (z - z0) % 3 == 1;
                    let blok = if sudut {
                        Block::Log
                    } else if y == 0 {
                        Block::StoneBrick
                    } else if y == tinggi_dinding - 1 {
                        Block::TrimWood
                    } else if jendela {
                        Block::Glass
                    } else {
                        dinding
                    };
                    self.taruh(x, y, z, blok);
                }
            }
        }
        // Daun pintu 1 blok lebar x 2 tinggi (standar Minecraft) tepat
        // di bidang fasad, jadi dari luar bangunan terbaca punya pintu
        // (Milestone 13 perbaikan: sebelumnya daun pintu tersembunyi
        // satu blok di dalam fasad). Blok Door tidak solid (`solid()`),
        // jadi pemain tetap bisa masuk; kusen Log-nya bingkai kedua
        // sisi. Pintu lahir TERTUTUP (seperti rumah sungguhan) dan
        // dibuka/ditutup dengan F; daunnya panel tipis, bukan tembok.
        // Blokstate: hadap selatan (muka ke luar) + engsel kiri/kanan
        // bergantian paritas kolom, seperti hinge Minecraft.
        for y in 0..2 {
            self.taruh(pintu_x, y, z1, Block::DoorClosed);
            self.set_state_pintu(
                pintu_x,
                y,
                z1,
                StatePintu {
                    hadap: ArahPintu::Selatan,
                    engsel: if pintu_x % 2 == 0 {
                        EngselPintu::Kiri
                    } else {
                        EngselPintu::Kanan
                    },
                },
            );
        }
        self.interior_bangunan(x0, z0, x1, z1, tinggi_dinding, dinding, pintu_x);
        let awning = match dinding {
            Block::TealWall => Block::AwningTeal,
            Block::PurpleWall => Block::AwningPurple,
            _ => Block::AwningRed,
        };
        for dx in -1..=1 {
            self.taruh(pintu_x + dx, 3, z1 + 1, awning);
        }
        self.taruh(pintu_x, 4, z1 + 1, tanda);
        self.taruh(pintu_x - 2, 3, z1 + 1, Block::Lamp);
        self.taruh(pintu_x + 2, 3, z1 + 1, Block::Lamp);
        // Keset/jalur masuk karpet + paving bebas dekorasi di depan.
        let karpet = match dinding {
            Block::TealWall => Block::CarpetTeal,
            Block::PurpleWall => Block::CarpetPurple,
            _ => Block::CarpetRed,
        };
        for dx in pintu_x - 1..=pintu_x + 1 {
            // Keset karpet = lapisan 1/16 di atas path (y=0), bukan
            // menggantikan blok lantai (akan jadi lubang 15/16).
            // Lebar 3 menjaga simetri terhadap daun 1 blok.
            self.taruh(dx, -1, z1 + 1, Block::Path);
            self.taruh(dx, 0, z1 + 1, karpet);
            self.taruh(dx, -1, z1 + 2, Block::Path);
        }
        // Atap bertingkat (hipped) menjorok satu blok, lisplang trim.
        let mut lapis = 0;
        loop {
            let (ax0, az0) = (x0 - 1 + lapis, z0 - 1 + lapis);
            let (ax1, az1) = (x1 + 1 - lapis, z1 + 1 - lapis);
            if ax0 > ax1 || az0 > az1 {
                break;
            }
            let y = tinggi_dinding + lapis;
            for x in ax0..=ax1 {
                for z in az0..=az1 {
                    let tepi = x == ax0 || x == ax1 || z == az0 || z == az1;
                    if tepi || lapis >= 2 {
                        let blok = if lapis == 0
                            && tepi
                            && (x == ax0 || x == ax1)
                            && (z == az0 || z == az1)
                        {
                            Block::TrimWood // sudut lisplang
                        } else {
                            atap
                        };
                        self.taruh(x, y, z, blok);
                    }
                }
            }
            lapis += 1;
            if lapis > 4 {
                break;
            }
        }
        // Cerobong bata berpenutup bata batu.
        self.isi_kotak(
            ivec3(x1 - 1, tinggi_dinding, z0 + 1),
            ivec3(x1 - 1, tinggi_dinding + 3, z0 + 1),
            Block::Brick,
        );
        self.taruh(x1 - 1, tinggi_dinding + 4, z0 + 1, Block::StoneBrick);
    }

    /// Interior berfungsi untuk semua bangunan berpintu: karpet jalur
    /// tengah (selalu bebas), counter belakang, rak buku sisi, meja +
    /// kursi peti, tanaman sudut, lampu gantung. Perabot hanya di
    /// tepi ruangan agar lorong pintu->counter tidak pernah terblokir.
    #[allow(clippy::too_many_arguments)]
    fn interior_bangunan(
        &mut self,
        x0: i32,
        z0: i32,
        x1: i32,
        z1: i32,
        tinggi_dinding: i32,
        dinding: Block,
        pintu_x: i32,
    ) {
        let karpet = match dinding {
            Block::TealWall => Block::CarpetTeal,
            Block::PurpleWall => Block::CarpetPurple,
            _ => Block::CarpetRed,
        };
        let (ix0, ix1, iz0, iz1) = (x0 + 1, x1 - 1, z0 + 1, z1 - 1);
        if ix1 < ix0 || iz1 < iz0 {
            return;
        }
        // Lantai interior terakota/papan; karpet jalur tengah
        // adalah lapisan 1/16 di atasnya (y=0), seperti Minecraft.
        for x in ix0..=ix1 {
            for z in iz0..=iz1 {
                let blok = if (x + z) % 2 == 0 {
                    Block::Terracotta
                } else {
                    Block::Planks
                };
                self.taruh(x, -1, z, blok);
                if x == pintu_x {
                    self.taruh(x, 0, z, karpet);
                }
            }
        }
        // Counter belakang + barang pajangan di atasnya.
        let pajangan = [
            Block::Gold,
            Block::Bookshelf,
            Block::Screen,
            Block::Crate,
            Block::Lamp,
        ];
        for (i, x) in (ix0..=ix1).enumerate() {
            self.taruh(x, 0, iz0, Block::Planks);
            self.taruh(x, 1, iz0, pajangan[i % pajangan.len()]);
        }
        // Rak buku/etalase dinding sisi (bangunan cukup lebar).
        if ix1 - ix0 >= 5 {
            for z in (iz0 + 2..iz1).step_by(2) {
                self.taruh(ix0, 0, z, Block::Bookshelf);
                self.taruh(ix0, 1, z, Block::Bookshelf);
                self.taruh(ix1, 0, z, Block::Bookshelf);
                self.taruh(ix1, 1, z, Block::Crate);
            }
        }
        // Meja + kursi + tanaman sudut depan, di luar lorong tengah.
        for (mx, mz) in [(ix0 + 1, iz1 - 1), (ix1 - 1, iz1 - 1)] {
            if mx < pintu_x - 1 || mx > pintu_x + 2 {
                self.taruh(mx, 0, mz, Block::Planks);
                self.taruh(mx, 1, mz, Block::Gold);
                if mz - 1 > iz0 {
                    self.taruh(mx, 0, mz - 1, Block::Crate);
                }
            }
        }
        for (px, pz) in [(ix0, iz1), (ix1, iz1)] {
            if px < pintu_x - 1 || px > pintu_x + 2 {
                self.taruh(px, 0, pz, Block::Crate);
                self.taruh(px, 1, pz, Block::Bush);
            }
        }
        // Lampu gantung tengah + sudut (di atas kepala pemain).
        let y_lampu = (tinggi_dinding - 1).max(3);
        self.taruh(pintu_x, y_lampu, (iz0 + iz1) / 2, Block::Lamp);
        self.taruh(ix0, y_lampu, iz0 + 1, Block::Lamp);
        self.taruh(ix1, y_lampu, iz0 + 1, Block::Lamp);
    }

    /// Koridor jalan utama/arteri/cincin wajib bersih setinggi
    /// pemain (y 0..2): dekorasi distrik, sawah/kebun, petak bunga,
    /// kanopi pohon, lapak, dan sisa bangunan yang digenerate
    /// setelah terrain tidak boleh menimpa ruas jalan (keluhan
    /// v0.13.2). Yang disengaja dipertahankan: dek + rel jembatan
    /// di atas air, karpet tipis 1/16 (keset/jalur), dan gerbang/
    /// awning/layar di atas kepala (y>=3 tidak disentuh).
    /// Permukaan jalan yang tertimpa lantai bangunan/sawah juga
    /// dipulihkan jadi Path. Trotoar hanya dibersihkan dari
    /// vegetasi liar (lampu jalan & lapak tepi tetap boleh).
    fn bersihkan_koridor_jalan(&mut self) {
        for z in -BATAS_DUNIA..BATAS_DUNIA {
            for x in -BATAS_DUNIA..BATAS_DUNIA {
                if di_jalan(x, z) {
                    let jembatan = inti_air(x, z);
                    for y in 0..=2 {
                        let blok = self.blok_di(x, y, z);
                        let pertahankan = blok == Block::Air
                            || self.sel_jembatan.contains(&(x, y, z))
                            || blok.karpet()
                            || blok.keluarga_tangga()
                            || (jembatan
                                && matches!(
                                    blok,
                                    Block::Planks | Block::Fence | Block::Log | Block::Lamp
                                ));
                        if !pertahankan {
                            // Audit: material bangunan yang dimakan
                            // jalan = "bangunan tepi jalan terpotong".
                            if blok.material_bangunan() {
                                self.koridor_terpotong.push((x, y, z, blok));
                            }
                            self.taruh(x, y, z, Block::Air);
                        }
                    }
                    if !jembatan && tinggi_tanah(x, z) == 0 {
                        self.taruh(x, -1, z, Block::Path);
                    }
                } else if di_trotoar(x, z) {
                    for y in 0..=1 {
                        if matches!(
                            self.blok_di(x, y, z),
                            Block::Plant
                                | Block::FlowerRed
                                | Block::FlowerYellow
                                | Block::FlowerPurple
                                | Block::Bush
                                | Block::Rock
                                | Block::Hay
                        ) {
                            self.taruh(x, y, z, Block::Air);
                        }
                    }
                }
            }
        }
    }

    /// Setelah vegetasi/dekorasi: pastikan jalur masuk tiap pintu
    /// (2 blok lebar, 3 blok ke depan) bebas pohon/pagar/lapak/peti.
    fn bersihkan_jalur_pintu(&mut self) {
        let pintu = self.pintu_bangunan.clone();
        for (px, pz) in pintu {
            for dx in [px, px + 1] {
                for dz in -1..=3 {
                    // Baris fasad (dz=0): hanya daun pintu/kusen/dinding
                    // yang ada di sini — daun tidak boleh dibersihkan
                    // dan kusen Log di kolom pintu+1 wajib bertahan.
                    if dz == 0 {
                        continue;
                    }
                    for y in 0..=3 {
                        let blok = self.blok_di(dx, y, pz + dz);
                        if matches!(
                            blok,
                            Block::Log
                                | Block::Leaves
                                | Block::LeavesDark
                                | Block::LeavesFlower
                                | Block::Fence
                                | Block::Crate
                                | Block::Barrel
                                | Block::Bush
                                | Block::Plant
                                | Block::FlowerRed
                                | Block::FlowerYellow
                                | Block::FlowerPurple
                                | Block::Rock
                                | Block::Hay
                                // Lereng tanah di tepi pad tidak boleh
                                // menimbun jalur masuk pintu.
                                | Block::Dirt
                                | Block::Grass
                                | Block::Stone
                                | Block::Sand
                                | Block::Gravel
                                | Block::Snow
                        ) {
                            self.taruh(dx, y, pz + dz, Block::Air);
                        }
                    }
                    if matches!(self.blok_di(dx, -1, pz + dz), Block::Water | Block::Air) {
                        // Pintu menghadap air/lubang: beri pijakan papan.
                        self.taruh(dx, -1, pz + dz, Block::Planks);
                    }
                }
            }
        }
    }

    /// Pass terakhir: pastikan daun pintu selalu ada di bidang fasad
    /// walau dekorasi/vegetasi yang digenerate setelah bangunan
    /// menimpa bukaannya. Daun yang sudah ada (dan status buka/
    /// tutupnya) dipertahankan; daun baru lahir tertutup.
    fn pasang_daun_pintu(&mut self) {
        let pintu = self.pintu_bangunan.clone();
        for (px, pz) in pintu {
            if di_jalan(px, pz) {
                continue;
            }
            let state = StatePintu {
                hadap: ArahPintu::Selatan,
                engsel: if px % 2 == 0 {
                    EngselPintu::Kiri
                } else {
                    EngselPintu::Kanan
                },
            };
            for y in 0..2 {
                if !self.blok_di(px, y, pz).daun_pintu() {
                    self.taruh(px, y, pz, Block::DoorClosed);
                }
                // Daun lama maupun baru selalu punya state facing/hinge.
                self.set_state_pintu(px, y, pz, state);
            }
        }
    }

    fn bangkitkan_bangunan(&mut self) {
        // Ruang Belajar (barat laut): dinding putih, atap merah bata.
        self.bangunan(
            -14,
            -14,
            -6,
            -7,
            Block::WhiteWall,
            Block::Roof,
            -10,
            Block::Gold,
        );
        // Ruang Mentor AI (timur laut): dinding teal.
        self.bangunan(
            6,
            -14,
            14,
            -7,
            Block::TealWall,
            Block::RoofTeal,
            10,
            Block::TealWall,
        );
        // Galeri Bisnis (timur): dinding ungu.
        self.bangunan(
            8,
            1,
            15,
            9,
            Block::PurpleWall,
            Block::RoofSlate,
            11,
            Block::PurpleWall,
        );
        // Kios Modal/Bursa (barat): bangunan bata terbuka di depan.
        self.bangunan(-15, 0, -9, 8, Block::Brick, Block::Roof, -12, Block::Gold);
        // Bukaan etalase kios menghadap plaza (sisi timur).
        for y in 1..3 {
            for z in 2..7 {
                self.taruh(-9, y, z, Block::Air);
            }
        }
        self.isi_kotak(ivec3(-10, 1, 2), ivec3(-10, 1, 6), Block::Planks);
        for z in [3, 4, 5] {
            self.taruh(-10, 2, z, Block::Gold);
        }

        // Arena Tantangan (utara): dinding batu bata rendah, gerbang
        // pilar, karpet merah, piala emas di tengah.
        for x in -6i32..=6 {
            if x.abs() > 1 {
                for y in 0..3 {
                    self.taruh(x, y, -18, Block::Cobble);
                }
            }
            if x.abs() > 2 {
                for y in 0..2 {
                    self.taruh(x, y, -11, Block::Cobble);
                }
            }
        }
        for z in -18..=-11 {
            for y in 0..2 {
                self.taruh(-6, y, z, Block::Cobble);
                self.taruh(6, y, z, Block::Cobble);
            }
        }
        for dx in [-3, 3] {
            self.isi_kotak(ivec3(dx, 0, -11), ivec3(dx, 4, -11), Block::Brick);
            self.taruh(dx, 5, -11, Block::Lamp);
        }
        self.isi_kotak(ivec3(-3, 5, -11), ivec3(3, 5, -11), Block::Log);
        // Gerbang utara arena (Milestone 11C): poros jalan utara
        // tembus ke taman/bank/studio tanpa memutar plaza.
        for dx in [-2, 2] {
            self.isi_kotak(ivec3(dx, 0, -18), ivec3(dx, 4, -18), Block::Brick);
            self.taruh(dx, 5, -18, Block::Lamp);
        }
        self.isi_kotak(ivec3(-2, 5, -18), ivec3(2, 5, -18), Block::Log);
        self.taruh(-3, 3, -10, Block::AwningRed);
        self.taruh(3, 3, -10, Block::AwningRed);
        for z in -17..=-11 {
            for x in -1..=1 {
                self.taruh(x, -1, z, Block::Path);
                self.taruh(x, 0, z, Block::CarpetRed);
            }
        }
        self.taruh(0, 0, -15, Block::Cobble);
        self.taruh(0, 1, -15, Block::Gold);
        self.taruh(0, 2, -15, Block::Gold);

        // Lapak dagangan galeri timur + kanopi ungu.
        for dz in 0..3 {
            self.taruh(7, 0, 5 + dz, Block::Planks);
            self.taruh(
                7,
                1,
                5 + dz,
                [Block::Gold, Block::TealWall, Block::Terracotta][dz as usize],
            );
        }
        for x in 6..=8 {
            for z in 4..=8 {
                self.taruh(x, 3, z, Block::AwningPurple);
            }
        }
        for (x, z) in [(6, 4), (8, 4), (6, 8), (8, 8)] {
            self.isi_kotak(ivec3(x, 0, z), ivec3(x, 2, z), Block::Log);
        }

        // Distrik tambahan agar kota tidak kosong: rumah/ruko kecil di
        // empat sisi plaza, tetap menyisakan jalan dan area misi.
        self.bangunan(
            -19,
            -18,
            -13,
            -13,
            Block::TealWall,
            Block::Roof,
            -16,
            Block::Lamp,
        );
        self.bangunan(
            13,
            -18,
            19,
            -13,
            Block::WhiteWall,
            Block::Roof,
            16,
            Block::Gold,
        );
        self.bangunan(
            -20,
            11,
            -14,
            16,
            Block::CreamWall,
            Block::RoofSlate,
            -17,
            Block::Lamp,
        );
        self.bangunan(
            14,
            12,
            20,
            17,
            Block::Terracotta,
            Block::Roof,
            17,
            Block::Gold,
        );
        self.bangunan(
            -20,
            -6,
            -17,
            -1,
            Block::WhiteWall,
            Block::Roof,
            -18,
            Block::TealWall,
        );
        self.bangunan(
            17,
            -6,
            20,
            -1,
            Block::TealWall,
            Block::Roof,
            18,
            Block::Lamp,
        );

        // Lampu jalan: alas bata batu, tiang kayu, lampu, penutup trim.
        for z in [-14, 2, 16] {
            for x in [-3, 3] {
                self.taruh(x, 0, z, Block::StoneBrick);
                self.taruh(x, 1, z, Block::Log);
                self.taruh(x, 2, z, Block::Lamp);
                self.taruh(x, 3, z, Block::TrimWood);
            }
        }
        // Pagar kayu berel di tepi kanal + tiang tiap 4 blok; rel
        // pagar juga di sisi jembatan agar tidak jatuh ke air.
        // Milestone 13: pagar hanya sebagian — celah wajib di
        // jembatan utama (|x|<=2) dan di setiap tangga keluar
        // kanal, agar yang jatuh ke air bisa naik lagi.
        for x in -14i32..=14 {
            let celah_tangga = TANGGA_KANAL_X.iter().any(|&sx| x == sx || x == sx + 1);
            if x.abs() > 2 && !celah_tangga {
                self.taruh(x, 0, 20, if x % 4 == 0 { Block::Log } else { Block::Fence });
            }
        }
        // --- Properti kota (Milestone 9): pasar, gerobak, bangku,
        // planter, peti/tong, papan penunjuk. Semua di luar jalur
        // jalan utama dan titik misi/NPC agar tidak menghalangi. ---
        // Lapak pasar selatan menghadap plaza (awning garis + dagangan).
        for (lx, awning, dagangan) in [
            (-7, Block::AwningRed, Block::Gold),
            (5, Block::AwningTeal, Block::CarpetRed),
            (-13, Block::AwningPurple, Block::TealWall),
            (11, Block::AwningRed, Block::Hay),
        ] {
            let lz = 14;
            for dx in 0..3 {
                self.taruh(lx + dx, 0, lz, Block::Planks); // meja lapak
                self.taruh(lx + dx, 1, lz, dagangan);
                self.taruh(lx + dx, 3, lz, awning);
                self.taruh(lx + dx, 3, lz + 1, awning);
            }
            for (px, pz) in [(lx, lz), (lx + 2, lz), (lx, lz + 1), (lx + 2, lz + 1)] {
                self.isi_kotak(ivec3(px, 0, pz), ivec3(px, 2, pz), Block::Log);
            }
            // Meja depan tetap terlihat: dagangan di atas meja tengah.
            self.taruh(lx + 1, 1, lz, dagangan);
            self.taruh(lx - 1, 0, lz + 1, Block::Crate);
            self.taruh(lx + 3, 0, lz + 1, Block::Barrel);
        }
        // Gerobak angkut di tepi jalan selatan: bak, roda kayu, muatan.
        for dx in 0..2 {
            for dz in 0..3 {
                self.taruh(3 + dx, 1, 11 + dz, Block::Planks);
            }
        }
        self.taruh(2, 0, 12, Block::Log);
        self.taruh(5, 0, 12, Block::Log);
        self.taruh(3, 2, 11, Block::Hay);
        self.taruh(4, 2, 12, Block::Crate);
        self.taruh(3, 1, 14, Block::TrimWood);
        self.taruh(4, 1, 14, Block::TrimWood);
        // Bangku taman menghadap jalan utama.
        for (bx, bz) in [(3, -3), (-3, 12)] {
            self.taruh(bx, 0, bz, Block::Log);
            self.taruh(bx, 0, bz + 2, Block::Log);
            for dz in 0..3 {
                self.taruh(bx, 1, bz + dz, Block::Planks);
            }
        }
        // Planter bunga di sudut plaza + peti/tong dekat kios & galeri.
        for (px, pz) in [(-5, -6), (5, -6)] {
            self.taruh(px, 0, pz, Block::Crate);
            self.taruh(px, 1, pz, Block::Bush);
        }
        self.taruh(-8, 0, 7, Block::Crate);
        self.taruh(-8, 1, 7, Block::Crate);
        self.taruh(-8, 0, 8, Block::Barrel);
        self.taruh(16, 0, 5, Block::Barrel);
        self.taruh(16, 0, 6, Block::Crate);
        // Papan penunjuk di persimpangan plaza.
        for (px, pz) in [(-2, -8), (2, 17)] {
            self.isi_kotak(ivec3(px, 0, pz), ivec3(px, 1, pz), Block::Log);
            self.taruh(px, 2, pz, Block::Sign);
            self.sisip_tanda(px, 2, pz, "Plaza");
        }
        // Lapak plaza lama ikut terhitung sebagai bangunan.
        self.jumlah_bangunan += 4;
        // Milestone 11C: distrik menyebar di dunia 256x256.
        self.bangkitkan_distrik_baru();
    }

    // --- Milestone 11C: helper + distrik dunia luas ---

    /// Lapak pasar/kuliner 3 blok: meja, dagangan, awning, tiang,
    /// peti & tong di sisi. Menghadap selatan (meja di z, awning z..z+1).
    fn lapak(&mut self, lx: i32, lz: i32, awning: Block, dagangan: Block) {
        let dagangan = match dagangan {
            Block::CarpetRed => Block::Terracotta,
            Block::CarpetPurple => Block::PurpleWall,
            Block::CarpetTeal => Block::TealWall,
            lain => lain,
        };
        // Lapak tidak boleh menimpa jalan/bangunan: geser menyamping
        // sampai tapaknya bebas, atau batalkan bila tidak ada ruang.
        let bebas = |lx: i32| {
            // Cakup peti di kiri (lx-1) & tong di kanan (lx+3) juga:
            // kedua dekor itu dipasang di luar badan lapak.
            (-1..=3).all(|dx| {
                (0..=1).all(|dz| {
                    !di_jalan(lx + dx, lz + dz) && self.blok_di(lx + dx, 0, lz + dz) == Block::Air
                })
            })
        };
        let mut lx = lx;
        if !bebas(lx) {
            match [4, -4, 8, -8, 12, -12].into_iter().find(|&o| bebas(lx + o)) {
                Some(o) => lx += o,
                None => return,
            }
        }
        self.jumlah_bangunan += 1;
        for dx in 0..3 {
            self.taruh(lx + dx, 0, lz, Block::Planks);
            self.taruh(lx + dx, 1, lz, dagangan);
            self.taruh(lx + dx, 3, lz, awning);
            self.taruh(lx + dx, 3, lz + 1, awning);
        }
        for (px, pz) in [(lx, lz), (lx + 2, lz), (lx, lz + 1), (lx + 2, lz + 1)] {
            self.isi_kotak(ivec3(px, 0, pz), ivec3(px, 2, pz), Block::Log);
        }
        self.taruh(lx + 1, 1, lz, dagangan);
        self.taruh(lx - 1, 0, lz + 1, Block::Crate);
        self.taruh(lx + 3, 0, lz + 1, Block::Barrel);
    }

    /// Gudang logistik: bangunan tinggi berdinding lebar, pintu
    /// bongkar-muat besar di fasad selatan, dermaga muat + peti/tong.
    #[allow(clippy::too_many_arguments)]
    fn gudang(&mut self, x0: i32, z0: i32, x1: i32, z1: i32, dinding: Block, atap: Block) {
        // Clamp identik dengan bangunan_tinggi supaya koordinat tanda
        // di atas pintu sama persis dengan blok Sign yang dipasang.
        let pintu_x = ((x0 + x1) / 2).clamp(x0 + 1, (x1 - 2).max(x0 + 1));
        self.bangunan_tinggi(x0, z0, x1, z1, 6, dinding, atap, pintu_x, Block::Sign);
        // Papan tanda di atas pintu (dipasang bangunan_tinggi).
        self.sisip_tanda(pintu_x, 4, z1 + 1, "Gudang & Logistik");
        // Bukaan pintu bongkar-muat besar 3x3 + rel atas trim;
        // pasang_daun_pintu memulihkan daun 1x2 di kolom tengah,
        // jadi hasil akhirnya daun di tengah lubang lebar simetris.
        for y in 0..3 {
            for x in pintu_x - 1..=pintu_x + 1 {
                self.taruh(x, y, z1, Block::Air);
            }
        }
        self.isi_kotak(
            ivec3(pintu_x - 2, 3, z1),
            ivec3(pintu_x + 2, 3, z1),
            Block::TrimWood,
        );
        // Dermaga muat papan + tumpukan peti/tong/jerami di depan.
        self.isi_kotak(
            ivec3(pintu_x - 3, -1, z1 + 1),
            ivec3(pintu_x + 3, -1, z1 + 2),
            Block::Planks,
        );
        self.taruh(pintu_x - 3, 0, z1 + 1, Block::Crate);
        self.taruh(pintu_x - 3, 1, z1 + 1, Block::Crate);
        self.taruh(pintu_x + 3, 0, z1 + 1, Block::Barrel);
        self.taruh(pintu_x + 2, 0, z1 + 2, Block::Hay);
        self.taruh(x0 + 2, 0, z0 + 2, Block::Crate);
        self.taruh(x1 - 2, 0, z0 + 2, Block::Barrel);
    }

    /// Petak sawah: pematang jalan, baris tanaman, saluran air.
    fn sawah(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let tepi = x == x0 || x == x1 || z == z0 || z == z1;
                if tepi {
                    self.taruh(x, -1, z, Block::Path);
                } else if (z - z0) % 5 == 3 {
                    self.taruh(x, -1, z, Block::Water);
                } else {
                    self.taruh(x, -1, z, Block::Dirt);
                    if (x + z) % 2 == 0 {
                        self.taruh(x, 0, z, Block::Plant);
                    }
                }
            }
        }
    }

    /// Kebun baris tanaman di tanah cokelat (perkebunan/palawija).
    fn kebun(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if (z - z0) % 3 == 2 {
                    self.taruh(x, -1, z, Block::Path);
                } else {
                    self.taruh(x, -1, z, Block::Dirt);
                    if hash2(x, z, 91) % 100 < 55 {
                        self.taruh(x, 0, z, Block::Bush);
                    }
                }
            }
        }
    }

    /// Dermaga papan menjorok ke sungai: dek, tiang pancang, lampu ujung.
    fn dermaga(&mut self, x: i32, z0: i32, z1: i32) {
        for z in z0..=z1 {
            for dx in 0..2 {
                self.taruh(x + dx, 0, z, Block::Planks);
            }
            if (z - z0) % 4 == 0 {
                self.isi_kotak(ivec3(x, -4, z), ivec3(x, -1, z), Block::Log);
                self.isi_kotak(ivec3(x + 1, -4, z), ivec3(x + 1, -1, z), Block::Log);
            }
        }
        // Tangga masuk dermaga di sisi darat (dek y0 di atas tanah).
        let darat_utara =
            self.blok_di(x, -1, z0 - 1).solid() && self.blok_di(x, -1, z0 - 1) != Block::Water;
        if darat_utara {
            for dx in 0..2 {
                if self.blok_di(x + dx, 0, z0 - 1) == Block::Air {
                    self.taruh(x + dx, 0, z0 - 1, Block::TanggaPapanSelatan);
                }
            }
        } else {
            for dx in 0..2 {
                if self.blok_di(x + dx, 0, z1 + 1) == Block::Air {
                    self.taruh(x + dx, 0, z1 + 1, Block::TanggaPapanUtara);
                }
            }
        }
        self.taruh(x, 1, z1, Block::Log);
        self.taruh(x, 2, z1, Block::Lamp);
        self.taruh(x + 1, 1, z0 + 1, Block::Crate);
        self.taruh(x, 1, z0 + 2, Block::Barrel);
    }

    /// Perahu sungai: lambung papan, tiang, layar karpet, muatan peti.
    fn perahu(&mut self, x: i32, z: i32, layar: Block) {
        // Layar butuh blok penuh; karpet sekarang lapisan 1/16.
        let layar = match layar {
            Block::CarpetRed => Block::Terracotta,
            Block::CarpetPurple => Block::PurpleWall,
            Block::CarpetTeal => Block::TealWall,
            lain => lain,
        };
        for dz in 0..7 {
            let lebar: i32 = if dz == 0 || dz == 6 { 1 } else { 2 };
            for dx in -lebar..=lebar {
                let tepi = dx.abs() == lebar || dz == 0 || dz == 6;
                self.taruh(x + dx, -1, z + dz, Block::Planks);
                if tepi {
                    self.taruh(x + dx, 0, z + dz, Block::TrimWood);
                }
            }
        }
        self.isi_kotak(ivec3(x, 0, z + 3), ivec3(x, 4, z + 3), Block::Log);
        for y in 2..=4 {
            for dz in 1..=2 {
                self.taruh(x, y, z + 3 + dz, layar);
            }
        }
        self.taruh(x - 1, 0, z + 1, Block::Crate);
        self.taruh(x + 1, 0, z + 5, Block::Barrel);
    }

    /// Gazebo taman: lantai papan, tiang sudut, atap bertingkat, bangku.
    fn gazebo(&mut self, x: i32, z: i32) {
        // Tapak + apron (1 blok) tidak boleh menabrak jalan/trotoar:
        // bila offset awal nabrak, geser sejauh mungkin (terdekat
        // dulu); bila tetap tak ada ruang, gazebo dilewati.
        let bebas = |x: i32, z: i32| {
            (x - 1..=x + 5)
                .all(|xx| (z - 1..=z + 5).all(|zz| !di_jalan(xx, zz) && !di_trotoar(xx, zz)))
        };
        let (mut x, mut z) = (x, z);
        if !bebas(x, z) {
            let mut offset: Vec<(i32, i32)> = (-10..=10)
                .flat_map(|ox| {
                    (-10..=10)
                        .filter(move |&oz| ox != 0 || oz != 0)
                        .map(move |oz| (ox, oz))
                })
                .collect();
            offset.sort_by_key(|&(ox, oz)| ox.abs() + oz.abs());
            match offset
                .iter()
                .map(|&(ox, oz)| (x + ox, z + oz))
                .find(|&(xx, zz)| bebas(xx, zz))
            {
                Some((nx, nz)) => {
                    x = nx;
                    z = nz;
                }
                None => return,
            }
        }
        self.jumlah_bangunan += 1;
        self.isi_kotak(ivec3(x, -1, z), ivec3(x + 4, -1, z + 4), Block::Planks);
        for (px, pz) in [(x, z), (x + 4, z), (x, z + 4), (x + 4, z + 4)] {
            self.isi_kotak(ivec3(px, 0, pz), ivec3(px, 2, pz), Block::Log);
        }
        self.isi_kotak(
            ivec3(x - 1, 3, z - 1),
            ivec3(x + 5, 3, z + 5),
            Block::RoofTeal,
        );
        self.isi_kotak(ivec3(x, 4, z), ivec3(x + 4, 4, z + 4), Block::RoofTeal);
        self.taruh(x + 2, 5, z + 2, Block::Lamp);
        self.isi_kotak(
            ivec3(x + 1, 0, z + 1),
            ivec3(x + 3, 0, z + 1),
            Block::Planks,
        );
    }

    /// Tiang lampu jalan (hanya bila ruangnya bebas & tanahnya padat).
    fn lampu_jalan(&mut self, x: i32, z: i32) {
        if di_jalan(x, z)
            || self.blok_di(x, 0, z) != Block::Air
            || self.blok_di(x, 1, z) != Block::Air
            || !self.blok_di(x, -1, z).solid()
            || self.blok_di(x, -1, z) == Block::Planks
        {
            return;
        }
        self.taruh(x, 0, z, Block::StoneBrick);
        self.taruh(x, 1, z, Block::Log);
        self.taruh(x, 2, z, Block::Lamp);
        self.taruh(x, 3, z, Block::TrimWood);
    }

    /// Penanda distrik: tiang papan tanda + blok warna distrik.
    /// `nama` dicetak di papan (2 baris x 8 huruf).
    fn penanda(&mut self, x: i32, z: i32, warna: Block, nama: &str) {
        let warna = match warna {
            Block::CarpetRed => Block::Terracotta,
            Block::CarpetPurple => Block::PurpleWall,
            Block::CarpetTeal => Block::TealWall,
            lain => lain,
        };
        // Tidak boleh berdiri di tengah ruas jalan (akan dimakan
        // pembersih koridor); di trotoar tidak apa-apa.
        if di_jalan(x, z) || self.blok_di(x, 0, z) != Block::Air || !self.blok_di(x, -1, z).solid()
        {
            return;
        }
        self.isi_kotak(ivec3(x, 0, z), ivec3(x, 1, z), Block::Log);
        self.taruh(x, 2, z, Block::Sign);
        self.sisip_tanda(x, 2, z, nama);
        self.taruh(x, 3, z, warna);
    }

    fn bangkitkan_distrik_baru(&mut self) {
        use Block::*;
        // --- Pasar Besar (barat): aula pasar + deret lapak ---
        self.bangunan(-76, -20, -68, -12, CreamWall, Roof, -72, AwningRed);
        self.bangunan(-60, -20, -51, -12, Terracotta, RoofSlate, -55, AwningTeal);
        self.bangunan(-47, -20, -38, -13, WhiteWall, RoofTeal, -42, AwningPurple);
        self.bangunan(-76, 10, -68, 17, Brick, Roof, -72, Gold);
        self.bangunan(-46, 10, -38, 17, TealWall, Roof, -42, Lamp);
        for (i, lx) in [-74, -60, -54, -48, -42].iter().enumerate() {
            let (awning, dagangan) = [
                (AwningRed, Gold),
                (AwningTeal, Hay),
                (AwningPurple, CarpetRed),
                (AwningRed, TealWall),
                (AwningTeal, Gold),
            ][i];
            self.lapak(*lx, -5, awning, dagangan);
            self.lapak(*lx, 0, awning, dagangan);
        }
        self.lapak(-60, 12, AwningRed, Gold);
        self.lapak(-54, 12, AwningTeal, Hay);
        self.penanda(-52, 8, CarpetRed, "Pasar Besar");

        // --- Bank & Koperasi (timur laut plaza) ---
        self.bangunan_tinggi(38, -50, 50, -41, 8, WhiteWall, RoofSlate, 44, Gold);
        self.bangunan_tinggi(52, -50, 60, -42, 6, TealWall, RoofTeal, 56, TealWall);
        self.bangunan(38, -32, 48, -25, CreamWall, Roof, 43, Lamp);
        self.bangunan(50, -32, 58, -25, PurpleWall, RoofSlate, 54, PurpleWall);
        // Pilar + karpet merah pintu bank, peti emas di halaman.
        for dx in [-3, 3] {
            self.isi_kotak(ivec3(44 + dx, 0, -39), ivec3(44 + dx, 3, -39), StoneBrick);
            self.taruh(44 + dx, 4, -39, Lamp);
        }
        self.isi_kotak(ivec3(43, -1, -40), ivec3(45, -1, -38), Path);
        self.isi_kotak(ivec3(43, 0, -40), ivec3(45, 0, -38), CarpetRed);
        self.taruh(40, 0, -38, Gold);
        self.taruh(58, 0, -38, Crate);
        self.penanda(51, -33, TealWall, "Bank & Koperasi");

        // --- Gudang & Logistik (timur selatan) ---
        self.gudang(70, 28, 85, 36, CreamWall, RoofSlate);
        self.gudang(70, 44, 85, 53, Terracotta, Roof);
        self.gudang(56, 44, 61, 53, Brick, RoofSlate);
        for (px, pz) in [(67, 33), (67, 34), (67, 47), (90, 40), (58, 33)] {
            // Tumpukan peti/tong hias: jangan pernah di ruas jalan.
            if di_jalan(px, pz) {
                continue;
            }
            self.taruh(px, 0, pz, Crate);
            self.taruh(px, 1, pz, Barrel);
        }
        self.penanda(69, 43, Hay, "Gudang & Logistik");

        // --- Sentra Kuliner (barat daya) ---
        self.bangunan(-72, 32, -67, 37, Terracotta, Roof, -69, AwningRed);
        self.bangunan(-58, 32, -50, 37, CreamWall, RoofTeal, -54, AwningTeal);
        self.bangunan(-46, 32, -38, 37, WhiteWall, Roof, -42, AwningPurple);
        self.bangunan(-72, 49, -67, 55, TealWall, Roof, -69, Lamp);
        self.bangunan(-60, 49, -52, 55, CreamWall, RoofTeal, -56, AwningTeal);
        self.bangunan(-46, 49, -38, 55, Brick, RoofSlate, -42, Gold);
        for (i, lx) in [-69, -60, -54, -48, -42, -37].iter().enumerate() {
            let (awning, dagangan) = [
                (AwningRed, Hay),
                (AwningTeal, Gold),
                (AwningPurple, CarpetRed),
                (AwningRed, TealWall),
                (AwningTeal, Hay),
                (AwningPurple, Gold),
            ][i];
            self.lapak(*lx, 43, awning, dagangan);
        }
        // Meja makan luar: meja papan + bangku peti.
        for (mx, mz) in [(-67, 46), (-55, 46), (-43, 46), (-61, 57), (-49, 57)] {
            self.taruh(mx, 0, mz, Planks);
            self.taruh(mx, 1, mz, Gold);
            self.taruh(mx - 1, 0, mz, Crate);
            self.taruh(mx + 1, 0, mz, Crate);
        }
        self.penanda(-48, 37, AwningRed, "Sentra Kuliner");

        // --- Studio Kreatif (timur laut jauh) ---
        self.bangunan_tinggi(42, -86, 52, -78, 7, PurpleWall, RoofSlate, 47, PurpleWall);
        self.bangunan_tinggi(54, -86, 61, -78, 6, TealWall, RoofTeal, 57, TealWall);
        self.bangunan_tinggi(42, -60, 54, -54, 6, CreamWall, Roof, 48, Gold);
        self.bangunan(56, -60, 61, -54, WhiteWall, RoofTeal, 58, Lamp);
        // Layar raksasa studio menghadap jalan utara + panggung kecil.
        // Layar di barat fasad, TIDAK menutup jalur pintu studio.
        self.isi_kotak(ivec3(38, 1, -77), ivec3(44, 4, -77), Screen);
        self.isi_kotak(ivec3(37, 0, -76), ivec3(45, 0, -76), Planks);
        // Tangga naik panggung studio dari kedua sisi.
        self.taruh(36, 0, -76, TanggaPapanTimur);
        self.taruh(46, 0, -76, TanggaPapanBarat);
        self.penanda(61, -67, PurpleWall, "Studio Kreatif");

        // --- Permukiman Barat: 8 rumah dua deret + kebun ---
        let dinding_rumah = [WhiteWall, CreamWall, TealWall, Terracotta];
        let atap_rumah = [Roof, RoofSlate, RoofTeal, Roof];
        for (i, hx) in [-82, -74, -60, -52].iter().enumerate() {
            self.bangunan(
                *hx,
                -75,
                hx + 6,
                -69,
                dinding_rumah[i % 4],
                atap_rumah[i % 4],
                hx + 3,
                Lamp,
            );
            self.bangunan(
                *hx,
                -57,
                hx + 6,
                -51,
                dinding_rumah[(i + 2) % 4],
                atap_rumah[(i + 1) % 4],
                hx + 3,
                Gold,
            );
        }
        self.kebun(-82, -47, -70, -42);
        self.kebun(-58, -47, -46, -42);
        self.penanda(-61, -67, CarpetTeal, "Permukiman Barat");

        // --- Ruko Timur: 4 ruko menghadap poros tengah ---
        self.bangunan_tinggi(76, -20, 84, -12, 6, CreamWall, Roof, 80, AwningRed);
        self.bangunan_tinggi(90, -20, 98, -12, 6, TealWall, RoofTeal, 94, AwningTeal);
        self.bangunan(76, 10, 84, 17, PurpleWall, RoofSlate, 80, PurpleWall);
        self.bangunan(90, 10, 98, 17, WhiteWall, Roof, 94, Gold);
        self.lapak(78, -8, AwningRed, Gold);
        self.lapak(92, -8, AwningTeal, Hay);
        self.penanda(85, 8, CarpetPurple, "Ruko Timur");

        // --- Taman Kota: gazebo, kolam (terrain), petak bunga, bangku ---
        self.gazebo(-24, -58);
        for (bx, bz, bunga) in [
            (-38, -58, FlowerRed),
            (-18, -70, FlowerYellow),
            (-38, -70, FlowerPurple),
            (-16, -56, FlowerRed),
        ] {
            for dx in 0..4 {
                for dz in 0..3 {
                    self.taruh(bx + dx, -1, bz + dz, Dirt);
                    self.taruh(bx + dx, 0, bz + dz, bunga);
                }
            }
        }
        for (bx, bz) in [(-28, -60), (-36, -52), (-16, -64)] {
            // Bangku taman: lewati bila dudukan menabrak ruas jalan.
            if (bz..=bz + 2).any(|z| di_jalan(bx, z)) {
                continue;
            }
            self.taruh(bx, 0, bz, Log);
            self.taruh(bx, 0, bz + 2, Log);
            for dz in 0..3 {
                self.taruh(bx, 1, bz + dz, Planks);
            }
        }
        self.penanda(-29, -61, CarpetTeal, "Taman Kota");

        // --- Dermaga Mahakam (tepi utara sungai besar) ---
        self.gudang(-20, 59, -12, 64, CreamWall, RoofSlate);
        self.gudang(12, 59, 20, 64, Terracotta, Roof);
        self.lapak(-9, 63, AwningTeal, Gold);
        self.lapak(6, 63, AwningRed, Hay);
        // Piers menjorok ke sungai + perahu berlabuh di antaranya.
        self.dermaga(-16, 71, 80);
        self.dermaga(-7, 71, 79);
        self.dermaga(6, 71, 79);
        self.dermaga(15, 71, 80);
        self.perahu(-11, 76, CarpetTeal);
        self.perahu(11, 77, CarpetRed);
        self.perahu(-24, 78, CarpetPurple);
        self.perahu(24, 79, CarpetTeal);
        // Pagar tepi sungai di sela pier/jembatan.
        for x in -28i32..=28 {
            if x.abs() > 3 && ![-16, -15, -7, -6, 6, 7, 15, 16].contains(&x) {
                let h = tinggi_tanah(x, 72);
                if h == 0 && self.blok_di(x, 0, 72) == Air {
                    self.taruh(x, 0, 72, if x % 4 == 0 { Log } else { Fence });
                }
            }
        }
        self.penanda(3, 65, TealWall, "Dermaga Mahakam");

        // --- Kampung Tepi Mahakam (selatan sungai) ---
        for (i, (hx, hz)) in [
            (-24, 98),
            (-16, 98),
            (12, 98),
            (20, 98),
            (-24, 110),
            (20, 110),
        ]
        .iter()
        .enumerate()
        {
            self.bangunan(
                *hx,
                *hz,
                hx + 6,
                hz + 5,
                dinding_rumah[i % 4],
                atap_rumah[(i + 1) % 4],
                hx + 3,
                Lamp,
            );
        }
        self.dermaga(-7, 90, 97);
        self.perahu(-12, 88, CarpetRed);
        self.penanda(3, 103, Hay, "Kampung");

        // --- Pertanian (barat daya, seberang sungai) ---
        self.gudang(-84, 97, -74, 102, Brick, Roof);
        self.bangunan(-60, 98, -54, 103, CreamWall, RoofTeal, -57, Lamp);
        self.bangunan(-46, 98, -40, 103, WhiteWall, Roof, -43, Gold);
        self.sawah(-90, 110, -70, 119);
        self.sawah(-58, 111, -40, 119);
        self.kebun(-53, 98, -47, 104);
        // Tumpukan jerami + gerobak tani di tepi jalan.
        for (px, pz) in [(-68, 102), (-66, 102), (-68, 103)] {
            self.taruh(px, 0, pz, Hay);
        }
        self.taruh(-68, 1, 102, Hay);
        self.penanda(-61, 103, CarpetTeal, "Pertanian");

        // --- Perkebunan Timur ---
        self.gudang(76, 97, 86, 102, CreamWall, RoofSlate);
        // Digeser barat dua kali: fasad lama (x82..87) masih menimpa
        // ruas jalan vertikal x87..89 (z94..176) — termasuk atap
        // menjorok +1. Body x81..85 + lip x80..86 kini bebas jalan.
        self.bangunan(81, 110, 85, 114, Terracotta, Roof, 84, Lamp);
        self.bangunan(44, 98, 50, 103, TealWall, RoofTeal, 47, Gold);
        self.sawah(42, 111, 58, 119);
        self.kebun(54, 98, 61, 104);
        self.kebun(67, 98, 72, 104);
        self.lapak(58, 100, AwningTeal, Hay);
        self.lapak(67, 100, AwningRed, Gold);
        for (px, pz) in [(60, 110), (70, 110), (60, 111)] {
            self.taruh(px, 0, pz, Hay);
            self.taruh(px + 1, 0, pz, Crate);
        }
        self.penanda(61, 103, CarpetTeal, "Perkebunan Timur");

        // --- Milestone 12: distrik cincin luar dunia 512 ---
        self.bangkitkan_distrik_luar();

        // --- Lampu jalan sepanjang semua ruas (bergantian sisi) ---
        for &(x0, z0, x1, z1) in RUAS_JALAN {
            if x1 - x0 < z1 - z0 {
                let mut z = z0 + 4;
                let mut sisi = 0;
                while z <= z1 - 2 {
                    let x = if sisi % 2 == 0 { x0 - 2 } else { x1 + 2 };
                    self.lampu_jalan(x, z);
                    z += 16;
                    sisi += 1;
                }
            } else {
                let mut x = x0 + 4;
                let mut sisi = 0;
                while x <= x1 - 2 {
                    let z = if sisi % 2 == 0 { z0 - 2 } else { z1 + 2 };
                    self.lampu_jalan(x, z);
                    x += 16;
                    sisi += 1;
                }
            }
        }

        // --- Batas area main +-248: pagar mengikuti terrain,
        // tiang lampu tiap 8 blok (fondasi sampai tanah di sungai) ---
        for i in -248..=248 {
            for (x, z) in [(i, -248), (i, 248), (-248, i), (248, i)] {
                let h = tinggi_tanah(x, z);
                if i % 8 == 0 {
                    self.isi_kotak(ivec3(x, h.min(0), z), ivec3(x, h.max(0) + 1, z), Log);
                    self.taruh(x, h.max(0) + 2, z, Lamp);
                } else if h >= 0 && self.blok_di(x, h, z) == Air {
                    self.taruh(x, h, z, Fence);
                }
            }
        }
    }

    /// Satu distrik cincin luar: 8 bangunan berpintu/berinterior di
    /// empat kuadran (bebas jalan arteri/cincin yang lewat tengah),
    /// lapak, penanda, plus ciri khas per jenis distrik.
    /// jenis: 0 permukiman/desa, 1 kampus, 2 industri/gudang,
    /// 3 taman danau, 4 kebun/bukit, 5 pelabuhan, 6 pasar grosir,
    /// 7 sawah, 8 satelit, 9 kebun rempah.
    fn distrik_luar(&mut self, cx: i32, cz: i32, jenis: usize, warna_penanda: Block) {
        use Block::*;
        let dinding = [
            WhiteWall, CreamWall, TealWall, Terracotta, PurpleWall, Brick,
        ];
        let atap = [Roof, RoofSlate, RoofTeal, Roof, RoofSlate, RoofTeal];
        // (dx, dz, lebar, dalam) kuadran bebas jalan tengah.
        let petak = [
            (-25, -19, 8, 6),
            (-14, -20, 9, 7),
            (7, -19, 8, 6),
            (18, -20, 9, 7),
            (-25, 11, 8, 6),
            (-14, 12, 9, 7),
            (7, 11, 8, 6),
            (18, 12, 9, 7),
        ];
        for (i, (dx, dz, lebar, dalam)) in petak.iter().enumerate() {
            // Petak distrik tepi (kampus/satelit/danau/pelabuhan/
            // grosir) semula menimpa jalan cincin yang lewat di sisi
            // distrik. Geser petak sejauh mungkin seperlunya (offset
            // terkecil dulu) sampai tapak + apronnya bebas jalan/
            // trotoar dan tidak menimpa bangunan yang sudah ada.
            let bebas = |x0: i32, z0: i32| {
                (x0 - 1..=x0 + lebar)
                    .all(|x| (z0 - 1..=z0 + dalam).all(|z| !di_jalan(x, z) && !di_trotoar(x, z)))
                    && (x0..x0 + lebar).all(|x| {
                        (z0..z0 + dalam).all(|z| {
                            let blok = self.blok_di(x, 0, z);
                            !blok.solid() || blok == Block::Water
                        })
                    })
            };
            let mut offset: Vec<(i32, i32)> = (-12..=12)
                .flat_map(|ox| (-12..=12).map(move |oz| (ox, oz)))
                .collect();
            // Utamakan geser ke arah pusat distrik (menjauhi jalan
            // cincin di sisi luar), bukan menyeberangi jalan.
            let arah_x = if dx + lebar / 2 < 0 { 1 } else { -1 };
            let arah_z = if dz + dalam / 2 < 0 { 1 } else { -1 };
            offset.sort_by_key(|&(ox, oz)| {
                let lawan = (ox * arah_x < 0) as i32 + (oz * arah_z < 0) as i32;
                (ox.abs() + oz.abs() + lawan * 4, ox.abs())
            });
            let Some(&(ox, oz)) = offset
                .iter()
                .find(|&&(ox, oz)| bebas(cx + dx + ox, cz + dz + oz))
            else {
                continue;
            };
            let (x0, z0) = (cx + dx + ox, cz + dz + oz);
            let (x1, z1) = (x0 + lebar - 1, z0 + dalam - 1);
            let d = dinding[(i + jenis) % dinding.len()];
            let a = atap[(i + jenis * 2) % atap.len()];
            match jenis {
                // Industri & pelabuhan & grosir: separuh gudang besar.
                2 | 5 | 6 if i % 2 == 0 => self.gudang(x0, z0, x1, z1, d, a),
                // Kampus: gedung bertingkat.
                1 if i % 2 == 0 => {
                    self.bangunan_tinggi(x0, z0, x1, z1, 7, d, a, x0 + lebar / 2 - 1, Sign);
                    let px = (x0 + lebar / 2 - 1).clamp(x0 + 1, (x1 - 2).max(x0 + 1));
                    self.sisip_tanda(px, 4, z1 + 1, "Kampus");
                }
                // Taman danau: hanya 4 bangunan, sisanya gazebo/bunga.
                3 if i % 2 == 1 => {}
                // Sawah/rempah/kebun: 6 bangunan + petak tani di bawah.
                4 | 7 | 9 if i >= 6 => {}
                _ => self.bangunan(x0, z0, x1, z1, d, a, x0 + lebar / 2 - 1, Lamp),
            }
        }
        // Lapak di tepi jalan tengah, tidak menutup jalur pintu.
        self.lapak(cx - 11, cz + 5, AwningRed, Gold);
        self.lapak(cx + 8, cz + 5, AwningTeal, Hay);
        self.lapak(cx - 11, cz - 8, AwningPurple, CarpetRed);
        self.penanda(
            cx + 4,
            cz + 4,
            warna_penanda,
            DISTRIK[DISTRIK_LUAR_AWAL + jenis].nama,
        );
        match jenis {
            3 => {
                // Taman Danau Barat: gazebo + petak bunga tepi danau.
                self.gazebo(cx - 22, cz + 12);
                self.gazebo(cx + 16, cz - 20);
                for (bx, bz, bunga) in [
                    (cx - 24, cz - 8, FlowerRed),
                    (cx + 18, cz + 12, FlowerYellow),
                    (cx + 12, cz - 8, FlowerPurple),
                ] {
                    for dx in 0..5 {
                        for dz in 0..3 {
                            self.taruh(bx + dx, -1, bz + dz, Dirt);
                            self.taruh(bx + dx, 0, bz + dz, bunga);
                        }
                    }
                }
                self.dermaga(cx - 1, cz + 8, cz + 14);
            }
            4 | 7 | 9 => {
                // Petak sawah/kebun menggantikan dua petak bangunan.
                self.sawah(cx + 6, cz + 10, cx + 26, cz + 20);
                self.kebun(cx - 26, cz + 10, cx - 6, cz + 20);
                for (px, pz) in [(cx - 4, cz + 14), (cx + 4, cz - 14)] {
                    self.taruh(px, 0, pz, Hay);
                    self.taruh(px, 1, pz, Hay);
                    self.taruh(px + 1, 0, pz, Crate);
                }
            }
            5 => {
                // Pelabuhan Barat: pier ke sungai + perahu berlabuh.
                self.dermaga(cx - 12, cz + 22, cz + 34);
                self.dermaga(cx + 10, cz + 22, cz + 34);
                self.perahu(cx - 6, cz + 30, CarpetTeal);
                // Perahu timur digeser dari cx+16 ke cx+22: tiang +
                // layar (y2..4) lama jatuh di cincin barat (x-178..-174,
                // z83..84) — layar memakan koridor, tiang lambung
                // lolos karena selnya dianggap area jembatan sungai.
                self.perahu(cx + 22, cz + 31, CarpetRed);
            }
            1 => {
                self.gazebo(cx + 16, cz + 12);
                // Layar besar kampus dengan celah untuk arteri +
                // trotoar yang menembus: reklame di tepi jalan, bukan
                // tembok yang memblokir poros utara.
                for sx in cx - 6..=cx + 6 {
                    if di_jalan(sx, cz - 10) || di_trotoar(sx, cz - 10) {
                        continue;
                    }
                    for y in 1..=4 {
                        self.taruh(sx, y, cz - 10, Screen);
                    }
                }
            }
            _ => {}
        }
    }

    fn bangkitkan_distrik_luar(&mut self) {
        use Block::*;
        self.distrik_luar(-176, -176, 0, CarpetPurple); // Desa Tenun
        self.distrik_luar(0, -192, 1, TealWall); // Kampus
        self.distrik_luar(176, -176, 2, Hay); // Industri
        self.distrik_luar(-192, -64, 3, CarpetTeal); // Taman Danau
        self.distrik_luar(192, -64, 4, CarpetTeal); // Bukit & Kebun
        self.distrik_luar(-192, 48, 5, TealWall); // Pelabuhan
        self.distrik_luar(192, 48, 6, AwningRed); // Pasar Grosir
        self.distrik_luar(-176, 176, 7, CarpetTeal); // Sawah Barat Daya
        self.distrik_luar(0, 192, 8, Gold); // Kota Satelit
        self.distrik_luar(176, 176, 9, CarpetTeal); // Kebun Rempah
    }

    /// Pohon bervariasi (Milestone 9): 0 rindang, 1 pinus, 2 palem
    /// tropis Samarinda, 3 berbunga. Kanopi berlapis daun gelap di
    /// bawah dan terang/berbunga di luar agar tidak bola hijau polos.
    fn pohon(&mut self, x: i32, z: i32, dasar: i32, tinggi: i32, jenis: u32) {
        let daun_luar = match jenis {
            1 => Block::LeavesDark,
            3 => Block::LeavesFlower,
            _ => Block::Leaves,
        };
        match jenis {
            1 => {
                // Pinus: batang tinggi, kerucut daun gelap bertingkat.
                for y in 0..tinggi + 2 {
                    self.taruh(x, dasar + y, z, Block::Log);
                }
                for lapis in 0..4 {
                    let y = dasar + 2 + lapis;
                    let r: i32 = [2, 2, 1, 1][lapis as usize];
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx.abs() == r && dz.abs() == r {
                                continue;
                            }
                            if self.blok_di(x + dx, y, z + dz) == Block::Air {
                                self.taruh(x + dx, y, z + dz, daun_luar);
                            }
                        }
                    }
                }
                self.taruh(x, dasar + tinggi + 2, z, daun_luar);
            }
            2 => {
                // Palem: batang miring bertahap, pelepah menjuntai,
                // buah kelapa (jerami) di bawah mahkota.
                let puncak_x = x + 1;
                for y in 0..tinggi + 3 {
                    let bx = if y > tinggi { puncak_x } else { x };
                    self.taruh(bx, dasar + y, z, Block::Log);
                }
                let puncak = dasar + tinggi + 3;
                self.taruh(puncak_x, puncak - 1, z + 1, Block::Hay);
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)] {
                    for langkah in 1..=3 {
                        let y = if langkah == 3 { puncak - 1 } else { puncak };
                        let (lx, lz) = (puncak_x + dx * langkah, z + dz * langkah);
                        if self.blok_di(lx, y, lz) == Block::Air {
                            self.taruh(lx, y, lz, Block::Leaves);
                        }
                    }
                }
                self.taruh(puncak_x, puncak + 1, z, Block::Leaves);
            }
            _ => {
                // Rindang/berbunga: batang bercabang + kanopi 3 lapis.
                for y in 0..tinggi {
                    self.taruh(x, dasar + y, z, Block::Log);
                }
                let arah_cabang = if hash2(x, z, 21).is_multiple_of(2) {
                    1
                } else {
                    -1
                };
                self.taruh(x + arah_cabang, dasar + tinggi - 1, z, Block::Log);
                let puncak = dasar + tinggi;
                for lapis in 0..3 {
                    let y = puncak - 2 + lapis;
                    let r: i32 = if lapis == 2 { 1 } else { 2 };
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx.abs() == r
                                && dz.abs() == r
                                && hash2(x + dx, z + dz, y as u32).is_multiple_of(2)
                            {
                                continue;
                            }
                            if dx == 0 && dz == 0 && y < puncak {
                                continue;
                            }
                            if self.blok_di(x + dx, y, z + dz) == Block::Air {
                                let blok = if lapis == 0 && dx.abs() + dz.abs() < 2 {
                                    Block::LeavesDark
                                } else {
                                    daun_luar
                                };
                                self.taruh(x + dx, y, z + dz, blok);
                            }
                        }
                    }
                }
                self.taruh(x, puncak + 1, z, daun_luar);
                // Semak + bunga di kaki pohon.
                if self.blok_di(x + 1, dasar, z + 1) == Block::Air
                    && self.blok_di(x + 1, dasar - 1, z + 1) == Block::Grass
                {
                    self.taruh(x + 1, dasar, z + 1, Block::Bush);
                }
            }
        }
    }

    fn bangkitkan_vegetasi(&mut self) {
        // Pohon tersebar deterministik skala dunia 256: rapat di hutan
        // barat/utara/timur & lereng gunung (pinus), jarang di meadow,
        // palem di tepi sungai selatan. Tidak di jalan/pad paving/
        // bangunan (cek permukaan rumput + ruang bebas 3x3).
        for gz in (-250..250).step_by(5) {
            for gx in (-250..250).step_by(5) {
                let x = gx + (hash2(gx, gz, 7) % 3) as i32 - 1;
                let z = gz + (hash2(gx, gz, 8) % 3) as i32 - 1;
                if x.abs() < 26 && z.abs() < 22 {
                    continue; // plaza lama: pohon hias manual di bawah
                }
                if di_jalan(x, z) || di_trotoar(x, z) {
                    continue;
                }
                if DISTRIK.iter().any(|d| {
                    (x as f32 - d.pusat.x).abs() < 4.0 && (z as f32 - d.pusat.z).abs() < 4.0
                }) {
                    continue; // pusat distrik bebas kanopi (fast travel/NPC)
                }
                if matches!(pad_di(x, z), Some(1) | Some(2)) {
                    continue; // pad paving/logistik: pohon manual saja
                }
                let h = tinggi_tanah(x, z);
                if !(0..=26).contains(&h) || self.blok_di(x, h - 1, z) != Block::Grass {
                    continue;
                }
                let bebas = (-1..=1)
                    .all(|dx| (-1..=1).all(|dz| self.blok_di(x + dx, h + 1, z + dz) == Block::Air));
                if !bebas {
                    continue;
                }
                let hutan = x < -80 || z < -84 || x > 100 || (z < -52 && x.abs() < 40);
                let peluang = if hutan {
                    72
                } else if h >= 5 {
                    48
                } else if pad_di(x, z).is_some() {
                    16 // taman/permukiman/kampung: pohon taman sesekali
                } else {
                    26
                };
                if hash2(x, z, 9) % 100 < peluang {
                    let tinggi = 4 + (hash2(x, z, 10) % 3) as i32;
                    let jenis = if h >= 5 {
                        1 // pinus lereng/gunung
                    } else if z > 56 {
                        [2, 0, 3, 2][(hash2(x, z, 11) % 4) as usize] // palem sungai
                    } else if hutan {
                        [1, 0, 1, 3][(hash2(x, z, 11) % 4) as usize]
                    } else {
                        [0, 0, 3, 1][(hash2(x, z, 11) % 4) as usize]
                    };
                    self.pohon(x, z, h, tinggi, jenis);
                }
            }
        }
        // Pohon hias plaza lama: rindang + berbunga bergantian.
        for (i, (x, z)) in [
            (-19, -4),
            (19, -4),
            (-19, 12),
            (19, 12),
            (-5, -20),
            (-14, 16),
        ]
        .iter()
        .enumerate()
        {
            let h = tinggi_tanah(*x, *z);
            if h >= 0 && self.blok_di(*x, h - 1, *z).solid() && !di_jalan(*x, *z) {
                self.pohon(*x, *z, h, 5, if i % 2 == 0 { 3 } else { 0 });
            }
        }
        // Palem penanda dermaga kanal lama, di tepi utara kanal
        // (z mengikuti lengkung kanal; posisi tetap lama sebagian
        // jatuh di atas air kanal sehingga batang melayang).
        for x in [-16, -5, 5, 16] {
            let z = kanal_z(x).round() as i32 - 6;
            let h = tinggi_tanah(x, z);
            if h >= 0 && self.blok_di(x, h - 1, z).solid() && !di_jalan(x, z) {
                self.pohon(x, z, h, 5, 2);
            }
        }
        // Pohon peneduh distrik baru (taman, permukiman, kuliner,
        // pasar, dermaga sungai besar, kampung, perkebunan palem).
        for (x, z, jenis) in [
            (-36, -54, 3),
            (-16, -76, 0),
            (-36, -76, 0),
            (-72, -61, 0),
            (-56, -61, 3),
            (-72, -44, 0),
            (-56, -44, 0),
            (-68, 57, 0),
            (-36, 57, 3),
            (-74, -9, 0),
            (-37, -9, 3),
            (-26, 71, 2),
            (26, 71, 2),
            (-28, 100, 2),
            (28, 100, 2),
            (57, -70, 3),
            (85, -8, 0),
        ] {
            // Dekorasi tidak pernah di air: tanah penopang wajib
            // padat kering (bukan Water) di bawah batang.
            if self.blok_di(x, 0, z) == Block::Air
                && self.blok_di(x, -1, z).solid()
                && !di_jalan(x, z)
            {
                self.pohon(x, z, 0, 5, jenis);
            }
        }
        // Deret palem perkebunan timur (grid teratur di selatan jalan).
        for gx in (64..=84).step_by(5) {
            for gz in [112, 117] {
                if !di_jalan(gx, gz)
                    && self.blok_di(gx, 0, gz) == Block::Air
                    && self.blok_di(gx, -1, gz).solid()
                {
                    self.pohon(gx, gz, 0, 5, 2);
                }
            }
        }
        // Rumput tinggi, bunga berkelompok, semak, batu di rumput.
        // Kepadatan hemat agar mesh chunk jauh tetap ringan.
        for z in -250..250 {
            for x in -250..250 {
                // Saring hash dulu: 84% sel tidak perlu tinggi_tanah
                // (penting agar generasi 512x512 tetap cepat di wasm).
                let r_awal = hash2(x, z, 42) % 100;
                if r_awal >= 16 {
                    continue;
                }
                let h = tinggi_tanah(x, z);
                if h < 0 || self.blok_di(x, h - 1, z) != Block::Grass {
                    continue;
                }
                if self.blok_di(x, h, z) != Block::Air || di_jalan(x, z) {
                    continue;
                }
                if x.abs() < 7 && z.abs() < 11 {
                    continue; // area spawn/plaza bersih
                }
                let rumpun = noise2(x as f32 / 3.5, z as f32 / 3.5, 77);
                let r = r_awal;
                if r < 4 {
                    self.taruh(x, h, z, Block::Plant);
                } else if rumpun > 0.68 && r < 16 {
                    let bunga = [Block::FlowerRed, Block::FlowerYellow, Block::FlowerPurple]
                        [(hash2(x, z, 43) % 3) as usize];
                    self.taruh(x, h, z, bunga);
                } else if r < 6 {
                    self.taruh(x, h, z, Block::Bush);
                } else if r < 7 {
                    self.taruh(x, h, z, Block::Rock);
                }
            }
        }
    }

    // --- Interior ruangan sebagai dunia voxel kecil ---

    /// ruangan: 0 Belajar, 1 Galeri, 2 Mentor, 3 Arena.
    pub fn ruangan(jenis: usize) -> Self {
        let mut w = Self::kosong(20, 12, 16, ivec3(-10, -2, -8));
        let (lantai, karpet, dinding) = match jenis {
            0 => (Block::Planks, Block::CarpetTeal, Block::WhiteWall),
            1 => (Block::Planks, Block::CarpetPurple, Block::PurpleWall),
            2 => (Block::Stone, Block::CarpetTeal, Block::TealWall),
            _ => (Block::Cobble, Block::CarpetRed, Block::Brick),
        };
        for x in -9i32..=9 {
            for z in -7..=7 {
                w.taruh(x, -1, z, lantai);
                if x.abs() <= 2 && (-5..=6).contains(&z) {
                    // Karpet lapisan 1/16 di atas lantai.
                    w.taruh(x, 0, z, karpet);
                }
            }
        }
        // Dinding utara/barat/timur penuh dengan jendela; selatan rendah
        // dengan celah pintu keluar agar kamera bisa melihat ke dalam.
        for y in 0..5 {
            for x in -9..=9 {
                let jendela = y == 3 && x % 3 == 0;
                w.taruh(x, y, -7, if jendela { Block::Glass } else { dinding });
                if y < 2 && x.abs() > 1 {
                    w.taruh(x, y, 7, dinding);
                }
            }
            for z in -7..=7 {
                let jendela = y == 3 && z % 3 == 0;
                w.taruh(-9, y, z, if jendela { Block::Glass } else { dinding });
                w.taruh(9, y, z, if jendela { Block::Glass } else { dinding });
            }
        }
        // Pita trim kayu di atas dinding interior.
        for x in -9..=9 {
            w.taruh(x, 4, -7, Block::TrimWood);
        }
        for z in -7..=7 {
            w.taruh(-9, 4, z, Block::TrimWood);
            w.taruh(9, 4, z, Block::TrimWood);
        }
        w.taruh(-8, 0, 6, Block::Crate);
        w.taruh(8, 0, 6, Block::Barrel);
        w.taruh(8, 1, 6, Block::Bush);
        // Balok langit-langit kayu.
        for x in [-6, -3, 0, 3, 6] {
            w.isi_kotak(ivec3(x, 5, -7), ivec3(x, 5, 7), Block::Log);
        }
        match jenis {
            0 => {
                // Papan tulis + rak buku + meja.
                w.isi_kotak(ivec3(-3, 1, -6), ivec3(3, 3, -6), Block::Screen);
                for z in [-5, -3, -1] {
                    w.isi_kotak(ivec3(-8, 0, z), ivec3(-8, 2, z), Block::Bookshelf);
                    w.isi_kotak(ivec3(8, 0, z), ivec3(8, 2, z), Block::Bookshelf);
                }
                for x in [-4, 0, 4] {
                    w.isi_kotak(ivec3(x - 1, 0, 1), ivec3(x + 1, 0, 1), Block::Planks);
                    w.taruh(x, 1, 1, Block::Gold);
                }
            }
            1 => {
                // Etalase produk.
                for (i, x) in [-6, -3, 0, 3, 6].iter().enumerate() {
                    w.isi_kotak(ivec3(x - 1, 0, -5), ivec3(x + 1, 0, -5), Block::Planks);
                    w.taruh(
                        *x,
                        1,
                        -5,
                        [
                            Block::Gold,
                            Block::PurpleWall,
                            Block::TealWall,
                            Block::Terracotta,
                            Block::Lamp,
                        ][i],
                    );
                    w.taruh(*x, 3, -6, Block::Lamp);
                }
                w.isi_kotak(ivec3(-7, 0, 2), ivec3(-5, 0, 3), Block::CarpetPurple);
                w.isi_kotak(ivec3(5, 0, 2), ivec3(7, 0, 3), Block::Gold);
            }
            2 => {
                // Layar AI besar + meja mentor + tanaman.
                w.isi_kotak(ivec3(-4, 1, -6), ivec3(4, 4, -6), Block::Screen);
                w.taruh(0, 2, -5, Block::Lamp);
                w.isi_kotak(ivec3(-2, 0, -2), ivec3(2, 0, -2), Block::Stone);
                for x in [-7, 7] {
                    w.taruh(x, 0, 4, Block::Dirt);
                    w.taruh(x, 1, 4, Block::Leaves);
                    w.taruh(x, 2, 4, Block::Leaves);
                }
            }
            _ => {
                // Ring arena + pilar + piala + papan skor.
                for x in -4i32..=4 {
                    for z in -4..=2 {
                        if x.abs() == 4 || z == -4 || z == 2 {
                            w.taruh(x, -1, z, Block::Sand);
                        }
                    }
                }
                for dx in [-4, 4] {
                    w.isi_kotak(ivec3(dx, 0, -5), ivec3(dx, 4, -5), Block::Brick);
                    w.taruh(dx, 5, -5, Block::Lamp);
                }
                w.isi_kotak(ivec3(-4, 5, -5), ivec3(4, 5, -5), Block::Log);
                w.taruh(0, 0, -4, Block::Cobble);
                w.taruh(0, 1, -4, Block::Gold);
                w.isi_kotak(ivec3(-8, 2, -6), ivec3(-6, 3, -6), Block::Screen);
            }
        }
        w.bangun_mesh();
        w
    }

    // --- Meshing chunk streaming (face culling + AO + cardinal) ---

    /// Kumpulkan posisi lampu ke spatial hash per chunk (sekali,
    /// setelah generasi; glow hanya mengecek bucket tetangga).
    fn kumpulkan_lampu(&mut self) {
        self.lampu_per_chunk.clear();
        self.puncak_chunk.clear();
        for y in self.asal.y..self.asal.y + self.tinggi {
            for z in self.asal.z..self.asal.z + self.dalam {
                for x in self.asal.x..self.asal.x + self.lebar {
                    let blok = self.blok_di(x, y, z);
                    if blok == Block::Air {
                        continue;
                    }
                    let kunci = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
                    let puncak = self.puncak_chunk.entry(kunci).or_insert(y);
                    *puncak = (*puncak).max(y);
                    if blok == Block::Lamp {
                        self.lampu_per_chunk
                            .entry(kunci)
                            .or_default()
                            .push(ivec3(x, y, z));
                    }
                }
            }
        }
        self.lampu_siap = true;
    }

    fn semua_kunci_chunk(&self) -> Vec<(i32, i32)> {
        let cx0 = self.asal.x.div_euclid(CHUNK);
        let cx1 = (self.asal.x + self.lebar - 1).div_euclid(CHUNK);
        let cz0 = self.asal.z.div_euclid(CHUNK);
        let cz1 = (self.asal.z + self.dalam - 1).div_euclid(CHUNK);
        let mut hasil = Vec::with_capacity(self.chunk_total);
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                hasil.push((cx, cz));
            }
        }
        hasil
    }

    fn pusat_chunk(kunci: (i32, i32)) -> Vec2 {
        vec2(
            (kunci.0 * CHUNK + CHUNK / 2) as f32,
            (kunci.1 * CHUNK + CHUNK / 2) as f32,
        )
    }

    /// Mesh satu chunk ke cache (no-op bila sudah termesh).
    fn mesh_chunk(&mut self, kunci: (i32, i32)) {
        self.mesh_chunk_paksa(kunci, false);
    }

    /// Bangun ulang mesh satu chunk yang sudah ada (setelah blok
    /// berubah karena pintu dibuka/ditutup). `paksa = true` melewati
    /// pemeriksaan "sudah termesh"; chunk yang belum pernah termesh
    /// cukup dilewati karena nanti dibangun streaming seperti biasa.
    fn mesh_chunk_paksa(&mut self, kunci: (i32, i32), paksa: bool) {
        if !paksa && self.chunks.contains_key(&kunci) {
            return;
        }
        if paksa && !self.chunks.contains_key(&kunci) {
            return;
        }
        if !self.lampu_siap {
            self.kumpulkan_lampu();
        }
        let mut entri: BufferChunk = Default::default();
        let x0 = (kunci.0 * CHUNK).max(self.asal.x);
        let x1 = (kunci.0 * CHUNK + CHUNK).min(self.asal.x + self.lebar);
        let z0 = (kunci.1 * CHUNK).max(self.asal.z);
        let z1 = (kunci.1 * CHUNK + CHUNK).min(self.asal.z + self.dalam);
        let y_maks = self
            .puncak_chunk
            .get(&kunci)
            .copied()
            .unwrap_or(self.asal.y - 1);
        for y in self.asal.y..=y_maks {
            for z in z0..z1 {
                for x in x0..x1 {
                    let blok = self.blok_di(x, y, z);
                    if blok == Block::Air {
                        continue;
                    }
                    if blok.cross() {
                        self.tambah_silang(&mut entri, x, y, z, blok);
                    } else {
                        self.tambah_blok(&mut entri, x, y, z, blok);
                    }
                }
            }
        }
        let (v_opak, i_opak, v_tembus, i_tembus, v_air, i_air) = entri;
        let muka = (i_opak.len() + i_tembus.len() + i_air.len()) / 6;
        let chunk = ChunkMesh {
            pusat: Self::pusat_chunk(kunci),
            opak: self.pecah_mesh(v_opak, i_opak),
            tembus: self.pecah_mesh(v_tembus, i_tembus),
            air: self.pecah_mesh(v_air, i_air),
            muka,
        };
        self.jumlah_muka -= self.chunks.get(&kunci).map_or(0, |c| c.muka);
        self.jumlah_muka += muka;
        self.chunks.insert(kunci, chunk);
        self.jumlah_chunk = self.chunks.len();
    }

    /// Mesh semua chunk sekaligus (ruangan kecil & uji meshing murni;
    /// dunia plaza memakai streaming, bukan ini).
    fn bangun_mesh(&mut self) {
        self.kumpulkan_lampu();
        self.chunks.clear();
        self.jumlah_muka = 0;
        self.jumlah_chunk = 0;
        for kunci in self.semua_kunci_chunk() {
            self.mesh_chunk(kunci);
        }
    }

    /// Evict chunk terjauh bila cache melebihi batas (chunk dalam
    /// radius render + margin tidak pernah dievict).
    fn rapikan_cache(&mut self, pemain: Vec3, jarak_render: f32) {
        if self.chunks.len() <= MAKS_CACHE_CHUNK {
            return;
        }
        let posisi = vec2(pemain.x, pemain.z);
        let mut kunci: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        kunci.sort_by(|a, b| {
            posisi
                .distance(Self::pusat_chunk(*b))
                .total_cmp(&posisi.distance(Self::pusat_chunk(*a)))
        });
        for k in kunci {
            if self.chunks.len() <= MAKS_CACHE_CHUNK - 16 {
                break;
            }
            if posisi.distance(Self::pusat_chunk(k)) > jarak_render + 24.0 {
                if let Some(chunk) = self.chunks.remove(&k) {
                    self.jumlah_muka -= chunk.muka;
                }
            }
        }
        self.jumlah_chunk = self.chunks.len();
    }

    /// Kunci chunk dalam radius (pusat chunk <= radius + toleransi
    /// setengah diagonal, sama seperti visibilitas `gambar`),
    /// terurut terdekat dulu.
    fn kunci_dalam_radius(&self, pemain: Vec3, radius: f32) -> Vec<(i32, i32)> {
        let posisi = vec2(pemain.x, pemain.z);
        let toleransi = CHUNK as f32 * 0.75;
        // Hanya kotak chunk di sekitar pemain, bukan enumerasi
        // seluruh grid 1024 chunk tiap frame.
        let jangkauan = ((radius + toleransi) / CHUNK as f32).ceil() as i32 + 1;
        let (pcx, pcz) = (
            (pemain.x as i32).div_euclid(CHUNK),
            (pemain.z as i32).div_euclid(CHUNK),
        );
        let (cx0, cx1) = (
            self.asal.x.div_euclid(CHUNK),
            (self.asal.x + self.lebar - 1).div_euclid(CHUNK),
        );
        let (cz0, cz1) = (
            self.asal.z.div_euclid(CHUNK),
            (self.asal.z + self.dalam - 1).div_euclid(CHUNK),
        );
        let mut hasil = Vec::new();
        for cz in (pcz - jangkauan).max(cz0)..=(pcz + jangkauan).min(cz1) {
            for cx in (pcx - jangkauan).max(cx0)..=(pcx + jangkauan).min(cx1) {
                let kunci = (cx, cz);
                if posisi.distance(Self::pusat_chunk(kunci)) <= radius + toleransi {
                    hasil.push(kunci);
                }
            }
        }
        hasil.sort_by(|a, b| {
            posisi
                .distance(Self::pusat_chunk(*a))
                .total_cmp(&posisi.distance(Self::pusat_chunk(*b)))
        });
        hasil
    }

    /// Siapkan (mesh sinkron) semua chunk dalam `radius` dari titik
    /// ini: untuk spawn awal, fast travel, dan screenshot distrik.
    /// Mengembalikan jumlah chunk yang baru dimesh.
    pub fn siapkan_area(&mut self, titik: Vec3, radius: f32) -> usize {
        let mut baru = 0;
        for kunci in self.kunci_dalam_radius(titik, radius) {
            if !self.chunks.contains_key(&kunci) {
                self.mesh_chunk(kunci);
                baru += 1;
            }
        }
        self.rapikan_cache(titik, radius);
        baru
    }

    /// Mesh bertahap maksimal `budget` chunk terdekat yang belum
    /// termesh dalam radius render. Dipanggil `gambar` tiap frame.
    fn bangun_bertahap(&mut self, pemain: Vec3, jarak_render: f32, budget: usize) -> usize {
        let mut baru = 0;
        for kunci in self.kunci_dalam_radius(pemain, jarak_render) {
            if baru >= budget {
                break;
            }
            if !self.chunks.contains_key(&kunci) {
                self.mesh_chunk(kunci);
                baru += 1;
            }
        }
        self.rapikan_cache(pemain, jarak_render);
        baru
    }

    /// Pecah mesh menjadi submesh <= 8.000 vertex (2.000 muka).
    fn pecah_mesh(&self, vertices: Vec<Vertex>, indices: Vec<u32>) -> Vec<Mesh> {
        debug_assert_eq!(vertices.len() % 4, 0);
        debug_assert_eq!(indices.len(), vertices.len() / 4 * 6);
        const MAKS_VERTEX: usize = 8000;
        let mut hasil = Vec::new();
        let mut awal = 0usize;
        while awal < vertices.len() {
            let akhir = (awal + MAKS_VERTEX).min(vertices.len());
            let jumlah_muka = (akhir - awal) / 4;
            let indeks_awal = awal / 4 * 6;
            let indeks_akhir = indeks_awal + jumlah_muka * 6;
            hasil.push(Mesh {
                vertices: vertices[awal..akhir].to_vec(),
                indices: indices[indeks_awal..indeks_akhir.min(indices.len())]
                    .iter()
                    .map(|i| (i - awal as u32) as u16)
                    .collect(),
                texture: self.atlas.clone(),
            });
            awal = akhir;
        }
        hasil
    }

    /// Chunk termesh yang masuk jarak render (pusat chunk + toleransi
    /// setengah diagonal agar chunk tidak hilang mendadak/bolong).
    #[cfg(test)]
    pub fn chunk_terlihat(&self, pemain: Vec3, jarak_render: f32) -> usize {
        let posisi = vec2(pemain.x, pemain.z);
        let toleransi = CHUNK as f32 * 0.75;
        self.chunks
            .values()
            .filter(|c| posisi.distance(c.pusat) <= jarak_render + toleransi)
            .count()
    }

    /// Total chunk grid (termesh atau belum) dalam radius ini.
    #[cfg(test)]
    pub fn chunk_dalam_radius(&self, pemain: Vec3, radius: f32) -> usize {
        self.kunci_dalam_radius(pemain, radius).len()
    }

    /// Gambar chunk dalam jarak render eksplisit (blok), sambil
    /// memesh bertahap chunk terdekat yang belum termesh
    /// (`MAKS_MESH_PER_FRAME` per panggilan). Bucket opak selalu
    /// sebelum translusen agar air/kaca/daun tidak menelan blok.
    /// Milestone 11C: `&mut self` (sebelumnya `&self`) untuk streaming.
    pub fn gambar(&mut self, pemain: Vec3, jarak_render: f32, waktu: f32) {
        self.gambar_opak(pemain, jarak_render, waktu);
        self.gambar_tembus(pemain, jarak_render);
    }

    /// Bucket opak/cutout saja. Dipisah dari translusen agar pemanggil
    /// bisa menggambar langit di antaranya: kubah langit menulis depth
    /// (tidak boleh sebelum terrain jauh), tetapi juga tidak boleh
    /// sesudah air/kaca yang depth_write-nya mati (langit akan
    /// menimpa permukaan air jadi biru pucat rata).
    pub fn gambar_opak(&mut self, pemain: Vec3, jarak_render: f32, waktu: f32) {
        self.bangun_bertahap(pemain, jarak_render, MAKS_MESH_PER_FRAME);
        // Fog shader selaras jarak render: mulai 55% radius, penuh di
        // tepi radius agar chunk tidak hilang mendadak (pop-in).
        for material in [&self.material, &self.material_tembus]
            .into_iter()
            .flatten()
        {
            material.set_uniform("fog_warna", vec4(0.70, 0.83, 0.92, 1.0));
            material.set_uniform(
                "fog_jarak",
                vec4(jarak_render * 0.55, jarak_render * 1.02, 0.0, 0.0),
            );
            material.set_uniform("kamera_waktu", vec4(pemain.x, pemain.y, pemain.z, waktu));
        }
        if let Some(material) = &self.material {
            gl_use_material(material);
        }
        let posisi = vec2(pemain.x, pemain.z);
        let toleransi = CHUNK as f32 * 0.75;
        for chunk in self.chunks.values() {
            if posisi.distance(chunk.pusat) <= jarak_render + toleransi {
                for mesh in &chunk.opak {
                    draw_mesh(mesh);
                }
            }
        }
        if self.material.is_some() {
            gl_use_default_material();
        }
    }

    /// Bucket translusen: kaca jauh -> dekat, lalu air jauh -> dekat
    /// (urutan layer Minecraft). Materialnya depth_write mati agar
    /// muka translusen tidak menelan muka translusen di belakangnya.
    pub fn gambar_tembus(&mut self, pemain: Vec3, jarak_render: f32) {
        let posisi = vec2(pemain.x, pemain.z);
        let toleransi = CHUNK as f32 * 0.75;
        let mut urut: Vec<&ChunkMesh> = self
            .chunks
            .values()
            .filter(|c| posisi.distance(c.pusat) <= jarak_render + toleransi)
            .collect();
        urut.sort_by(|a, b| {
            posisi
                .distance(b.pusat)
                .total_cmp(&posisi.distance(a.pusat))
        });
        if let Some(material) = &self.material_tembus {
            gl_use_material(material);
        }
        for chunk in &urut {
            for mesh in &chunk.tembus {
                draw_mesh(mesh);
            }
        }
        for chunk in urut {
            for mesh in &chunk.air {
                draw_mesh(mesh);
            }
        }
        if self.material_tembus.is_some() {
            gl_use_default_material();
        }
    }

    /// Ganti atlas tekstur saat runtime (Milestone 9): `Some(tiles)`
    /// menimpa tile bawaan orisinal dengan tile hasil impor asset lokal
    /// milik pengguna (tile yang tidak ada tetap bawaan); `None`
    /// kembali penuh ke asset bawaan. Mesh tidak dibangun ulang, hanya
    /// handle tekstur tiap submesh yang diperbarui.
    pub fn ganti_atlas(&mut self, tiles: Option<&[(usize, Vec<u8>)]>) {
        let tekstur = buat_atlas_dengan(tiles);
        self.atlas = Some(tekstur.clone());
        for chunk in self.chunks.values_mut() {
            for mesh in chunk
                .opak
                .iter_mut()
                .chain(chunk.tembus.iter_mut())
                .chain(chunk.air.iter_mut())
            {
                mesh.texture = Some(tekstur.clone());
            }
        }
    }

    /// Perbarui satu tile di atlas yang sudah ada tanpa membuat
    /// tekstur baru (dipakai animasi air: ganti tile 13 per frame).
    /// Semua submesh memakai handle tekstur yang sama, jadi ikut
    /// berubah. `rgba` harus RGBA `TILE_PX * TILE_PX * 4` byte.
    pub fn perbarui_tile(&mut self, tile: usize, rgba: &[u8]) {
        if tile >= JUMLAH_TILE_ATLAS || rgba.len() != TILE_PX * TILE_PX * 4 {
            return;
        }
        let Some(atlas) = &self.atlas else {
            return;
        };
        let gambar = Image {
            bytes: rgba.to_vec(),
            width: TILE_PX as u16,
            height: TILE_PX as u16,
        };
        let ox = ((tile % TILE_PER_BARIS) * TILE_PX) as i32;
        let oy = ((tile / TILE_PER_BARIS) * TILE_PX) as i32;
        atlas.update_part(&gambar, ox, oy, TILE_PX as i32, TILE_PX as i32);
    }

    /// Seed posisi Minecraft (`Mth.getSeed(x, 0, z)`): Y sengaja
    /// dipaksa 0, jadi tanaman pada kolom X/Z yang sama selalu
    /// bergeser dengan pola yang sama di ketinggian berapa pun.
    fn seed_posisi_minecraft(x: i32, z: i32) -> i64 {
        let campuran = x.wrapping_mul(3_129_871) as i64 ^ (z as i64).wrapping_mul(116_129_781);
        campuran
            .wrapping_mul(campuran)
            .wrapping_mul(42_317_861)
            .wrapping_add(campuran.wrapping_mul(11))
            >> 16
    }

    /// Offset model tanaman Minecraft. `short_grass`/fern memakai
    /// OffsetType.XYZ (horizontal maks 0,25 dan vertikal maks 0,2
    /// ke bawah); bunga memakai OffsetType.XZ (vertikal 0).
    fn offset_tanaman_minecraft(x: i32, z: i32, vertikal: f32) -> Vec3 {
        let seed = Self::seed_posisi_minecraft(x, z);
        let nibble = |geser: u32| ((seed >> geser) & 15) as f32 / 15.0;
        vec3(
            ((nibble(0) - 0.5) * 0.5).clamp(-0.25, 0.25),
            (nibble(4) - 1.0) * vertikal,
            ((nibble(8) - 0.5) * 0.5).clamp(-0.25, 0.25),
        )
    }

    fn tambah_silang(&self, entri: &mut BufferChunk, x: i32, y: i32, z: i32, blok: Block) {
        let tile = blok.tiles().2;
        let (u0, v0, u1, v1) = uv_tile(tile);
        let warna = [248u8, 248, 248, 255];
        // Model `cross` Minecraft: dua bidang diagonal yang ujungnya
        // masuk 0,8/16 blok dari sudut (0,05..0,95), bukan sudut ke
        // sudut penuh. Seluruh model lalu digeser offset deterministik
        // per kolom seperti short_grass/bunga Minecraft. Bush adalah
        // semak custom Entrepreneur World tanpa padanan vanilla persis;
        // base model terdekatnya cross plant, jadi ikut offset XZ
        // bunga (tanpa offset Y agar pangkalnya tidak tenggelam).
        let offset = match blok {
            Block::Plant => Self::offset_tanaman_minecraft(x, z, 0.2),
            Block::FlowerRed | Block::FlowerYellow | Block::FlowerPurple | Block::Bush => {
                Self::offset_tanaman_minecraft(x, z, 0.0)
            }
            _ => Vec3::ZERO,
        };
        let x0 = x as f32 + offset.x + 0.05;
        let x1 = x as f32 + offset.x + 0.95;
        let y0 = y as f32 + offset.y;
        let y1 = y0 + 1.0;
        let z0 = z as f32 + offset.z + 0.05;
        let z1 = z as f32 + offset.z + 0.95;
        let quad = [
            (vec3(x0, y0, z0), vec2(u0, v1)),
            (vec3(x1, y0, z1), vec2(u1, v1)),
            (vec3(x1, y1, z1), vec2(u1, v0)),
            (vec3(x0, y1, z0), vec2(u0, v0)),
        ];
        let quad2 = [
            (vec3(x1, y0, z0), vec2(u0, v1)),
            (vec3(x0, y0, z1), vec2(u1, v1)),
            (vec3(x0, y1, z1), vec2(u1, v0)),
            (vec3(x1, y1, z0), vec2(u0, v0)),
        ];
        for q in [quad, quad2] {
            // Dua sisi (tanaman terlihat dari segala arah; material
            // memakai backface culling seperti Minecraft, jadi sisi
            // balik memang perlu quad terpisah).
            for balik in [false, true] {
                let dasar = entri.0.len() as u32;
                for (pos, uv) in q {
                    entri.0.push(Vertex {
                        position: pos,
                        uv,
                        color: warna,
                        // w=3: tanaman cutout (discard alpha<0,5)
                        // + bergoyang di shader. Bucket opak/cutout
                        // (entri.0/1), bukan translusen: tanaman
                        // Minecraft adalah cutout, bukan blend.
                        normal: vec4(0.0, 1.0, 0.0, 3.0),
                    });
                }
                if balik {
                    entri
                        .1
                        .extend([dasar, dasar + 2, dasar + 1, dasar, dasar + 3, dasar + 2]);
                } else {
                    entri
                        .1
                        .extend([dasar, dasar + 1, dasar + 2, dasar, dasar + 2, dasar + 3]);
                }
            }
        }
    }

    /// Daun pintu sebagai panel tipis (bukan kubus penuh), supaya
    /// pintu terbaca sebagai pintu dan bukan tambalan dinding.
    ///
    /// - Tertutup: panel 3/16 blok di sisi sel sesuai blokstate
    ///   `facing`, menutup bukaan. Blok `DoorClosed` ikut menghalangi
    ///   pemain lewat shape tipis ini.
    /// - Terbuka: panel 3/16 blok berengsel di tepi `hinge`, membentang
    ///   penuh sepanjang kedalaman sel, jadi bukaan benar-benar kosong
    ///   seperti pintu Minecraft yang dibuka 90 derajat.
    ///
    /// Tekstur memakai tile pintu: 44 = `oak_door_bottom` (bawah),
    /// 64 = `oak_door_top` (atas) — split per separuh seperti MC.
    fn tambah_daun_pintu(&self, entri: &mut BufferChunk, x: i32, y: i32, z: i32, terbuka: bool) {
        let kotak = self.kotak_daun_pintu(x, y, z, terbuka);
        // Tekstur atas/bawah terpisah seperti Minecraft: sel atas
        // kolom (y - dasar >= 1) memakai tile 64 (oak_door_top),
        // sel bawah tile 44 (oak_door_bottom). Pintu 2 blok tinggi.
        let y_dasar = self.kolom_pintu(x, y, z).map_or(y, |(_, yd, _)| yd);
        let tile = if y - y_dasar >= 1 { 64 } else { 44 };
        // Jenis shader 4 = cutout tanpa goyang: lubang jendela pada
        // tekstur pintu lokal pengguna benar-benar dibuang (alpha
        // test), bukan jadi kotak hitam opak.
        self.tambah_kotak_model(entri, kotak, tile, 4.0);
    }

    /// Enam muka kotak model (pagar/pintu/papan/awning) dengan
    /// normal dan terang kardinal yang benar per muka. UV memakai
    /// satu tile penuh; bentuk ditentukan geometri, bukan alpha.
    fn tambah_kotak_model(
        &self,
        entri: &mut BufferChunk,
        kotak: [[f32; 2]; 3],
        tile: usize,
        jenis_shader: f32,
    ) {
        self.tambah_kotak_model_tiles(entri, kotak, (tile, tile, tile), jenis_shader);
    }

    /// Kotak model dengan tile (atas, bawah, samping) dan UV
    /// proporsional terhadap ukuran muka dalam satuan blok, seperti
    /// model Minecraft: muka sempit (sisi panel pintu 3/16, rel
    /// pagar 2/16x3/16, sisi path 15/16, karpet 1/16) mengambil
    /// sub-rect tile yang sesuai posisi/ukuran kotaknya, bukan satu
    /// tile penuh yang ter-squeeze.
    fn tambah_kotak_model_tiles(
        &self,
        entri: &mut BufferChunk,
        kotak: [[f32; 2]; 3],
        tiles: (usize, usize, usize),
        jenis_shader: f32,
    ) {
        let [[x0, x1], [y0, y1], [z0, z1]] = kotak;
        // (normal, posisi 4 sudut, sumbu UV (u dari sumbu, v dari
        // sumbu), terang kardinal, tile)
        type MukaKotak = ([f32; 3], [f32; 12], (usize, usize), f32, usize);
        let muka: [MukaKotak; 6] = [
            (
                [0.0, 0.0, 1.0],
                [x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1],
                (0, 1),
                0.88,
                tiles.2,
            ),
            (
                [0.0, 0.0, -1.0],
                [x1, y0, z0, x0, y0, z0, x0, y1, z0, x1, y1, z0],
                (0, 1),
                0.76,
                tiles.2,
            ),
            (
                [1.0, 0.0, 0.0],
                [x1, y0, z1, x1, y0, z0, x1, y1, z0, x1, y1, z1],
                (2, 1),
                0.78,
                tiles.2,
            ),
            (
                [-1.0, 0.0, 0.0],
                [x0, y0, z0, x0, y0, z1, x0, y1, z1, x0, y1, z0],
                (2, 1),
                0.66,
                tiles.2,
            ),
            (
                [0.0, 1.0, 0.0],
                [x0, y1, z1, x1, y1, z1, x1, y1, z0, x0, y1, z0],
                (0, 2),
                1.0,
                tiles.0,
            ),
            (
                [0.0, -1.0, 0.0],
                [x0, y0, z0, x1, y0, z0, x1, y0, z1, x0, y0, z1],
                (0, 2),
                0.52,
                tiles.1,
            ),
        ];
        let cahaya_tinggi = 0.93 + ((y0 + 2.0) / 16.0).clamp(0.0, 1.0) * 0.09;
        for (normal, pos, (sumbu_u, sumbu_v), kardinal, tile) in muka {
            let (tu0, tv0, tu1, tv1) = uv_tile(tile);
            let terang = (kardinal * cahaya_tinggi).clamp(0.0, 1.0);
            let c = (terang * 255.0) as u8;
            let dasar = entri.0.len() as u32;
            for i in 0..4 {
                let p = [pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]];
                // Fraksi posisi dalam blok menentukan titik UV di
                // dalam tile; muka 1 blok penuh memakai tile penuh.
                let fu = p[sumbu_u].rem_euclid(1.0);
                let fv = p[sumbu_v].rem_euclid(1.0);
                // Sudut di batas atas blok (fraksi 0 tapi di sisi
                // maksimum kotak) harus memetakan ke tepi tile.
                let fu = if fu == 0.0 && p[sumbu_u] > kotak[sumbu_u][0] {
                    1.0
                } else {
                    fu
                };
                let fv = if fv == 0.0 && p[sumbu_v] > kotak[sumbu_v][0] {
                    1.0
                } else {
                    fv
                };
                entri.0.push(Vertex {
                    position: vec3(p[0], p[1], p[2]),
                    uv: vec2(tu0 + (tu1 - tu0) * fu, tv1 - (tv1 - tv0) * fv),
                    color: [c, c, c, 255],
                    normal: vec4(normal[0], normal[1], normal[2], jenis_shader),
                });
            }
            entri
                .1
                .extend([dasar, dasar + 1, dasar + 2, dasar, dasar + 2, dasar + 3]);
        }
    }

    /// Koneksi pagar Minecraft: ke pagar lain dan blok kubus penuh
    /// berwajah solid (bukan daun/kaca/tanaman/pintu/papan/awning).
    fn pagar_terhubung(&self, x: i32, y: i32, z: i32) -> bool {
        // Minecraft: pagar menyambung ke pagar lain, fence gate, dan
        // blok yang sisi menghadap pagarnya solid penuh (isSolidSide)
        // — termasuk slab atas (awning), path 15/16, dan panel pintu
        // tertutup di bidang fasad; bukan hanya kubus opak penuh.
        // Daun/kaca/tanaman/papan tanda tidak menyambung.
        let b = self.blok_di(x, y, z);
        // Muka pendukung (face-sturdy) Minecraft: kubus penuh
        // termasuk kaca; path 15/16, slab awning, panel pintu,
        // daun, karpet, papan tanda TIDAK menyambung pagar.
        b == Block::Fence || b.opaque() || b == Block::Glass
    }

    /// Kotak-kotak model pagar: tiang 4/16 di tengah + dua rel
    /// setebal 2/16 pada y 6..9/16 dan 12..15/16 ke tiap tetangga
    /// yang terhubung. Tanpa tetangga hanya tiang yang tampil.
    fn kotak_pagar(&self, x: i32, y: i32, z: i32) -> Vec<[[f32; 2]; 3]> {
        let (x, y, z) = (x as f32, y as f32, z as f32);
        let mut kotak = vec![[
            [x + 6.0 / 16.0, x + 10.0 / 16.0],
            [y, y + 1.0],
            [z + 6.0 / 16.0, z + 10.0 / 16.0],
        ]];
        let (bx, by, bz) = (x as i32, y as i32, z as i32);
        for (dx, dz) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            if !self.pagar_terhubung(bx + dx, by, bz + dz) {
                continue;
            }
            for (ry0, ry1) in [(6.0 / 16.0, 9.0 / 16.0), (12.0 / 16.0, 15.0 / 16.0)] {
                let rel = if dx == 0 {
                    let (z0, z1) = if dz < 0 {
                        (z, z + 6.0 / 16.0)
                    } else {
                        (z + 10.0 / 16.0, z + 1.0)
                    };
                    [
                        [x + 7.0 / 16.0, x + 9.0 / 16.0],
                        [y + ry0, y + ry1],
                        [z0, z1],
                    ]
                } else {
                    let (x0, x1) = if dx < 0 {
                        (x, x + 6.0 / 16.0)
                    } else {
                        (x + 10.0 / 16.0, x + 1.0)
                    };
                    [
                        [x0, x1],
                        [y + ry0, y + ry1],
                        [z + 7.0 / 16.0, z + 9.0 / 16.0],
                    ]
                };
                kotak.push(rel);
            }
        }
        kotak
    }

    fn tambah_pagar(&self, entri: &mut BufferChunk, x: i32, y: i32, z: i32) {
        for kotak in self.kotak_pagar(x, y, z) {
            self.tambah_kotak_model(entri, kotak, Block::Fence.tiles().2, 0.0);
        }
    }

    /// Papan tanda berdiri: papan 1 x 0,5 setebal 2/16 di tengah
    /// blok + tiang kecil, bukan kubus penuh. Tanpa collision.
    /// Bila sel punya entri `teks_tanda`, dua muka papan diberi
    /// glyph font 5x7 (region font pada atlas yang sama, jenis 4).
    fn tambah_papan_tanda(&self, entri: &mut BufferChunk, x: i32, y: i32, z: i32) {
        if let Some(teks) = self.teks_tanda.get(&(x, y, z)) {
            self.tambah_teks_tanda(entri, x, y, z, teks);
        }
        let (x, y, z) = (x as f32, y as f32, z as f32);
        let tile = Block::Sign.tiles().2;
        self.tambah_kotak_model(
            entri,
            [
                [x, x + 1.0],
                [y + 0.25, y + 0.75],
                [z + 7.0 / 16.0, z + 9.0 / 16.0],
            ],
            tile,
            0.0,
        );
        self.tambah_kotak_model(
            entri,
            [
                [x + 7.5 / 16.0, x + 8.5 / 16.0],
                [y, y + 0.5],
                [z + 7.5 / 16.0, z + 8.5 / 16.0],
            ],
            tile,
            0.0,
        );
    }

    /// Teks papan tanda: quad glyph per huruf di kedua muka papan
    /// (selatan +z dan utara -z), membaca dengan benar dari kedua
    /// sisi. Satu baris dipusatkan; dua baris memakai dua deret
    /// simetris di dalam papan y+0.25..0.75.
    fn tambah_teks_tanda(
        &self,
        entri: &mut BufferChunk,
        x: i32,
        y: i32,
        z: i32,
        teks: &[String; 2],
    ) {
        // Skala dunia per texel font: sel 8 texel = 5/32 blok.
        const TEXEL: f32 = 5.0 / 256.0;
        const ART_W: f32 = 5.0 * TEXEL;
        const ART_H: f32 = 7.0 * TEXEL;
        const ADV: f32 = 6.0 * TEXEL;
        let aktif: Vec<&String> = teks.iter().filter(|s| !s.is_empty()).collect();
        if aktif.is_empty() {
            return;
        }
        let (bx, by, bz) = (x as f32, y as f32, z as f32);
        // Deret baris: satu baris di pusat papan, dua baris simetris
        // (baris atas y+168/256, baris bawah y+123/256).
        let atas: &[f32] = if aktif.len() == 1 {
            &[by + 0.5 + ART_H / 2.0]
        } else {
            &[by + 168.0 / 256.0, by + 123.0 / 256.0]
        };
        for (i_baris, baris) in aktif.iter().enumerate() {
            let glyph: Vec<usize> = baris
                .chars()
                .map(|c| c.to_ascii_uppercase())
                .filter_map(|c| crate::font_teks::KUNCI.iter().position(|&k| k == c as u8))
                .take(8)
                .collect();
            if glyph.is_empty() {
                continue;
            }
            let mulai = bx + 0.5 - (glyph.len() as f32) * ADV / 2.0;
            let top = atas[i_baris];
            let bottom = top - ART_H;
            for (i, &kunci) in glyph.iter().enumerate() {
                let (u0, v0, u1, v1) = uv_glyph(kunci);
                let gx0 = mulai + i as f32 * ADV + (ADV - ART_W) / 2.0;
                let gx1 = gx0 + ART_W;
                // (sudut, uv, normal, muka terbalik): selatan dibaca
                // dari +z (kanan layar = +x), utara dari -z (kanan
                // layar = -x) sehingga teks tidak terbalik.
                let muka = [
                    (
                        [
                            (gx0, bottom, u0, v1),
                            (gx1, bottom, u1, v1),
                            (gx1, top, u1, v0),
                            (gx0, top, u0, v0),
                        ],
                        [0.0, 0.0, 1.0],
                        bz + 9.0 / 16.0 + 0.004,
                        false,
                    ),
                    (
                        [
                            (gx1, bottom, u0, v1),
                            (gx0, bottom, u1, v1),
                            (gx0, top, u1, v0),
                            (gx1, top, u0, v0),
                        ],
                        [0.0, 0.0, -1.0],
                        bz + 7.0 / 16.0 - 0.004,
                        false,
                    ),
                ];
                for (sudut, normal, z_teks, _) in muka {
                    let dasar = entri.0.len() as u32;
                    for (px, py, u, v) in sudut {
                        entri.0.push(Vertex {
                            position: vec3(px, py, z_teks),
                            uv: vec2(u, v),
                            color: [255, 255, 255, 255],
                            // Jenis 4 = cutout biner (seperti kaca):
                            // piksel transparan di-discard, tanpa
                            // goyang/blend — teks ikut bucket opak.
                            normal: vec4(normal[0], normal[1], normal[2], 4.0),
                        });
                    }
                    entri
                        .1
                        .extend([dasar, dasar + 1, dasar + 2, dasar, dasar + 2, dasar + 3]);
                }
            }
        }
    }

    /// Catat teks papan tanda untuk sel (nama distrik/gudang/kampus/
    /// penunjuk). Teks dipecah maksimum 2 baris x 8 karakter huruf
    /// besar — muat di papan 1 blok dengan lebar maju glyph 6 texel.
    fn sisip_tanda(&mut self, x: i32, y: i32, z: i32, teks: &str) {
        self.teks_tanda.insert((x, y, z), pecah_label(teks));
    }

    fn tambah_blok(&self, entri: &mut BufferChunk, x: i32, y: i32, z: i32, blok: Block) {
        if blok.daun_pintu() {
            self.tambah_daun_pintu(entri, x, y, z, blok == Block::Door);
            return;
        }
        if blok == Block::Fence {
            self.tambah_pagar(entri, x, y, z);
            return;
        }
        if blok == Block::Sign {
            self.tambah_papan_tanda(entri, x, y, z);
            return;
        }
        if blok.keluarga_tangga() {
            for k in self.kotak_tangga(x, y, z) {
                self.tambah_kotak_model_tiles(entri, k, blok.tiles(), 0.0);
            }
            return;
        }
        if blok.keluarga_atap() {
            if let Some(kotak) = self.kotak_tangga_atap(x, y, z) {
                // Atap tepi = stairs Minecraft: slab bawah + anak
                // tangga atas sisi dalam, UV proporsional.
                for k in kotak {
                    self.tambah_kotak_model_tiles(entri, k, blok.tiles(), 0.0);
                }
                return;
            }
        }
        if let Some(tinggi_model) = blok.tinggi_model() {
            // Path = dirt_path Minecraft 15/16, karpet = 1/16 di
            // atas lantai. Bukan kubus penuh: permukaan jalan
            // sedikit di bawah blok tetangga, karpet lapisan tipis.
            let (tile_atas, tile_bawah, tile_samping) = blok.tiles();
            let tile_atas =
                if blok == Block::Path && hash2(x, z, 700u32.wrapping_add(y as u32)) % 100 < 46 {
                    37
                } else {
                    tile_atas
                };
            self.tambah_kotak_model_tiles(
                entri,
                [
                    [x as f32, x as f32 + 1.0],
                    [y as f32, y as f32 + tinggi_model],
                    [z as f32, z as f32 + 1.0],
                ],
                (tile_atas, tile_bawah, tile_samping),
                0.0,
            );
            return;
        }
        if matches!(
            blok,
            Block::AwningRed | Block::AwningTeal | Block::AwningPurple
        ) {
            // Awning = slab atas setengah blok (base slab Minecraft),
            // bukan kubus penuh yang menutup fasad/jalur di bawahnya.
            self.tambah_kotak_model(
                entri,
                [
                    [x as f32, x as f32 + 1.0],
                    [y as f32 + 0.5, y as f32 + 1.0],
                    [z as f32, z as f32 + 1.0],
                ],
                blok.tiles().2,
                0.0,
            );
            return;
        }
        // (normal, sudut-sudut muka, faktor kardinal Horizon)
        const MUKA: [([i32; 3], [[f32; 3]; 4], f32); 6] = [
            // Atas
            (
                [0, 1, 0],
                [[0., 1., 1.], [1., 1., 1.], [1., 1., 0.], [0., 1., 0.]],
                1.0,
            ),
            // Bawah
            (
                [0, -1, 0],
                [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
                0.52,
            ),
            // Utara (-z)
            (
                [0, 0, -1],
                [[1., 0., 0.], [0., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
                0.76,
            ),
            // Selatan (+z)
            (
                [0, 0, 1],
                [[0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
                0.88,
            ),
            // Barat (-x)
            (
                [-1, 0, 0],
                [[0., 0., 0.], [0., 0., 1.], [0., 1., 1.], [0., 1., 0.]],
                0.66,
            ),
            // Timur (+x)
            (
                [1, 0, 0],
                [[1., 0., 1.], [1., 0., 0.], [1., 1., 0.], [1., 1., 1.]],
                0.78,
            ),
        ];
        let (tile_atas, tile_bawah, tile_samping) = blok.tiles();
        // Glow lampu terbakar, dihitung sekali per blok (bukan per
        // muka) dan hanya dari bucket spatial hash chunk sendiri +
        // 8 tetangga (radius glow 6,5 < ukuran chunk 16).
        let glow_lampu = {
            let pusat = vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
            let (cx, cz) = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
            let mut terdekat2 = f32::MAX;
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if let Some(lampu) = self.lampu_per_chunk.get(&(cx + dx, cz + dz)) {
                        for l in lampu {
                            let d = pusat.distance_squared(vec3(
                                l.x as f32 + 0.5,
                                l.y as f32 + 0.5,
                                l.z as f32 + 0.5,
                            ));
                            if d < terdekat2 {
                                terdekat2 = d;
                            }
                        }
                    }
                }
            }
            if terdekat2 < 42.0 {
                (1.0 - terdekat2.sqrt() / 6.5).clamp(0.0, 1.0) * 0.34
            } else {
                0.0
            }
        };
        for (indeks_muka, (normal, sudut, kardinal)) in MUKA.iter().enumerate() {
            let (nx, ny, nz) = (x + normal[0], y + normal[1], z + normal[2]);
            let tetangga = self.blok_di(nx, ny, nz);
            // Face culling seperti Minecraft:
            // - muka di balik blok kubus opak dibuang (daun bukan
            //   opak untuk culling: fancy graphics, muka internal
            //   antar daun digambar agar lubang alpha tidak tembus
            //   langit);
            // - muka internal di antara dua blok translusen sejenis
            //   (air-air, kaca-kaca) dibuang, jadi kolom air tidak
            //   punya dinding internal dan permukaan atas hanya ada
            //   bila blok di atasnya bukan air;
            // - muka sisi air terhadap tetangga bukan air/opak tetap
            //   digambar per lapisan (seperti Minecraft), muka bawah
            //   air hanya bila di bawahnya bukan air/opak (air
            //   terjun/pancuran), bukan di dasar kanal.
            if tetangga.opaque()
                || (tetangga == blok && blok.translucent())
                // Air di samping kaca kubus penuh: muka kaca yang
                // terlihat, muka air sebidang tidak digambar (tanpa
                // ini keduanya z-fighting/tembus biru).
                || (blok == Block::Water && tetangga == Block::Glass)
            {
                continue;
            }
            let tile_dasar = match indeks_muka {
                0 => tile_atas,
                1 => tile_bawah,
                _ => tile_samping,
            };
            // Varian tile deterministik per posisi: memecah pola
            // berulang (tiling) rumput/daun/atap/jalan/dinding.
            let acak_posisi = hash2(x, z, 700u32.wrapping_add(y as u32)) % 100;
            let tile = match (blok, indeks_muka) {
                (Block::Grass, 0) if acak_posisi < 28 => 32,
                (Block::Grass, 0) if acak_posisi < 52 => 33,
                (Block::Leaves, _) if acak_posisi < 38 => 34,
                (Block::Roof, _) if acak_posisi < 42 => 36,
                (Block::Path, 0) if acak_posisi < 46 => 37,
                (Block::Planks, _) if acak_posisi < 34 => 38,
                (Block::WhiteWall, _) if acak_posisi < 38 => 59,
                (Block::PurpleWall, _) if acak_posisi < 38 => 60,
                (Block::TealWall, _) if acak_posisi < 38 => 61,
                (Block::Sand, _) if acak_posisi < 34 => 62,
                (Block::Dirt, _) if acak_posisi < 26 => 63,
                _ => tile_dasar,
            };
            let (u0, v0, u1, v1) = uv_tile(tile);
            let uv_sudut = [vec2(u0, v1), vec2(u1, v1), vec2(u1, v0), vec2(u0, v0)];
            // Sumbu tangen muka untuk AO.
            let sumbu = if normal[0] != 0 {
                0
            } else if normal[1] != 0 {
                1
            } else {
                2
            };
            let tangen: [usize; 2] = match sumbu {
                0 => [1, 2],
                1 => [0, 2],
                _ => [0, 1],
            };
            let mut ao = [3u8; 4];
            for (i, s) in sudut.iter().enumerate() {
                let mut sel = [nx, ny, nz];
                let mut sisi = [false; 2];
                for (t, &sumbu_t) in tangen.iter().enumerate() {
                    let arah = if s[sumbu_t] > 0.5 { 1 } else { -1 };
                    let mut p = sel;
                    p[sumbu_t] += arah;
                    sisi[t] = self.blok_di(p[0], p[1], p[2]).menghalangi_ao();
                    sel[sumbu_t] += arah;
                }
                let sudut_blok = self.blok_di(sel[0], sel[1], sel[2]).menghalangi_ao();
                ao[i] = if sisi[0] && sisi[1] {
                    0
                } else {
                    3 - (sisi[0] as u8 + sisi[1] as u8 + sudut_blok as u8)
                };
            }
            // Bucket: air sendiri (digambar terakhir), kaca tembus,
            // sisanya opak/cutout (termasuk daun & pagar).
            let (vertices, indices) = match blok {
                Block::Water => (&mut entri.4, &mut entri.5),
                // Kaca cutout ikut bucket opak/cutout; bucket tembus
                // kini hanya cadangan translusen non-air.
                _ => (&mut entri.0, &mut entri.1),
            };
            let dasar = vertices.len() as u32;
            // Pencahayaan terbakar (baked): kardinal + AO lembut +
            // tint matahari hangat dari tenggara / ambient sejuk dari
            // barat laut + glow lampu terdekat. Fog jarak kini di
            // shader (selaras pemain & jarak render), bukan dibakar
            // dari titik asal dunia.
            let tint = if blok == Block::Water {
                // Air tidak ditint hangat: tile bawaan sudah diwarnai
                // mendekati tint biome Minecraft #3F76E4 di atlas,
                // tile impor pengguna sudah berwarna sendiri, jadi
                // vertex hanya memberi pencahayaan + dorongan biru
                // sangat kecil agar tidak menggelapkan/menguningkan.
                [0.96f32, 0.99, 1.04]
            } else {
                match indeks_muka {
                    0 => [1.04f32, 1.01, 0.94],
                    3 | 5 => [1.03, 0.99, 0.92],
                    2 | 4 => [0.92, 0.97, 1.05],
                    _ => [0.94, 0.96, 1.02],
                }
            };
            let cahaya_tinggi = 0.93 + ((y as f32 + 2.0) / 16.0).clamp(0.0, 1.0) * 0.09;
            // Kode jenis untuk shader (normal.w):
            // 0 biasa, 1 air, 2 daun cutout+goyang,
            // 3 tanaman silang cutout+goyang (di tambah_silang).
            // Pagar bukan kubus cutout lagi: model tiang+rel opak
            // digambar tambah_pagar dengan jenis 0.
            let jenis_shader = match blok {
                Block::Water => 1.0,
                Block::Leaves | Block::LeavesFlower | Block::LeavesDark => 2.0,
                // Kaca blok = cutout Minecraft (jenis 4), bukan
                // translusen: tidak ada tint/sortir/depth kaca.
                Block::Glass => 4.0,
                _ => 0.0,
            };
            // Hanya lapisan air teratas yang permukaannya turun ke
            // 14/16 (0,875). Lapisan di bawah air lain penuh 1,0,
            // sehingga dinding kanal tidak bergaris berlapis.
            let air_teratas = blok == Block::Water && self.blok_di(x, y + 1, z) != Block::Water;
            for (i, s) in sudut.iter().enumerate() {
                let mut pos = vec3(x as f32 + s[0], y as f32 + s[1], z as f32 + s[2]);
                if air_teratas && s[1] > 0.5 {
                    pos.y = y as f32 + TINGGI_PERMUKAAN_AIR;
                }
                let terang_ao = [0.54f32, 0.71, 0.87, 1.0][ao[i] as usize];
                let mut terang = if blok.daun() {
                    // Daun: AO + kardinal diringankan agar kanopi
                    // tetap hijau jenuh, tidak pucat/berbintik gelap
                    // karena penggelapan berlapis (tile impor sudah
                    // ditint biome oleh asset loader).
                    let kardinal_daun = kardinal.max(0.82);
                    let ao_daun = 0.78 + 0.22 * terang_ao;
                    kardinal_daun * ao_daun * cahaya_tinggi
                } else if blok == Block::Water {
                    // Air: tanpa AO (Minecraft tidak meng-AO fluid),
                    // hanya shading arah muka yang diringankan.
                    kardinal.max(0.80) * cahaya_tinggi
                } else {
                    kardinal * terang_ao * cahaya_tinggi
                };
                if blok == Block::Lamp {
                    terang = 1.06;
                }
                let saluran = |tint_c: f32, hangat: f32| -> u8 {
                    ((terang * tint_c + glow_lampu * hangat).clamp(0.0, 1.0) * 255.0) as u8
                };
                // Alpha akhir air ~0,80: tile ~218/255 x vertex
                // 240/255. Sebelumnya 186 x osilasi shader membuat
                // air terlalu bening berlapis.
                let alpha = if blok == Block::Water {
                    ALPHA_VERTEX_AIR
                } else {
                    255
                };
                vertices.push(Vertex {
                    position: pos,
                    uv: uv_sudut[i],
                    color: [
                        saluran(tint[0], 1.0),
                        saluran(tint[1], 0.78),
                        saluran(tint[2], 0.42),
                        alpha,
                    ],
                    normal: vec4(
                        normal[0] as f32,
                        normal[1] as f32,
                        normal[2] as f32,
                        jenis_shader,
                    ),
                });
            }
            // Balik diagonal quad bila AO sudut lebih seimbang (menghindari
            // artefak interpolasi AO, seperti smooth lighting Horizon).
            if ao[0] + ao[2] > ao[1] + ao[3] {
                indices.extend([dasar, dasar + 1, dasar + 2, dasar, dasar + 2, dasar + 3]);
            } else {
                indices.extend([dasar + 1, dasar + 2, dasar + 3, dasar + 1, dasar + 3, dasar]);
            }
            // Permukaan air terlihat dari bawah (kamera tenggelam):
            // material memakai backface culling seperti Minecraft,
            // jadi muka atas perlu pasangan winding terbalik pada
            // bidang yang sama. Dari atas hanya muka asli yang
            // lolos culling, dari bawah hanya pasangannya, sehingga
            // tidak ada alpha ganda/z-fight antar keduanya.
            if air_teratas && indeks_muka == 0 {
                let dasar_balik = vertices.len() as u32;
                for i in 0..4 {
                    let mut v = vertices[dasar as usize + i];
                    v.normal = vec4(0.0, -1.0, 0.0, jenis_shader);
                    vertices.push(v);
                }
                if ao[0] + ao[2] > ao[1] + ao[3] {
                    indices.extend([
                        dasar_balik,
                        dasar_balik + 2,
                        dasar_balik + 1,
                        dasar_balik,
                        dasar_balik + 3,
                        dasar_balik + 2,
                    ]);
                } else {
                    indices.extend([
                        dasar_balik + 1,
                        dasar_balik + 3,
                        dasar_balik + 2,
                        dasar_balik + 1,
                        dasar_balik,
                        dasar_balik + 3,
                    ]);
                }
            }
        }
    }
}

// --- Material shader voxel: fog jarak, air beranimasi, daun bergoyang ---

const SHADER_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying mediump vec2 uv;
varying mediump vec4 color;
varying vec3 v_pos;
varying vec4 v_normal;
uniform mat4 Model;
uniform mat4 Projection;
uniform vec4 kamera_waktu;
void main() {
    vec3 pos = position;
    // Hanya tanaman silang (jenis 3) bergoyang; daun (jenis 2)
    // diam seperti vanilla — goyangan kubus daun utuh membuat
    // kanopi berkedip/berbintik dan muka internal z-fight.
    if (normal.w > 2.5 && normal.w < 3.5) {
        float t = kamera_waktu.w;
        // Pangkal diam menempel tanah, hanya ujung atas bergoyang.
        // Bobot dari posisi V lokal tile (atas tile = ujung).
        // 10.5 = TINGGI_ATLAS_PX/TILE_PX (336/32): tinggi tile dalam
        // satuan v setelah region font menambah tinggi atlas.
        float bobot = clamp(1.0 - fract(texcoord.y * 10.5), 0.0, 1.0);
        bobot *= bobot;
        pos.x += sin(t * 1.4 + position.x * 0.8 + position.z * 0.6) * 0.035 * bobot;
        pos.z += cos(t * 1.1 + position.z * 0.7) * 0.025 * bobot;
    }
    gl_Position = Projection * Model * vec4(pos, 1);
    // Diffuse matahari di vertex (fragment tetap ringan).
    vec3 arah_matahari = normalize(vec3(0.45, 0.85, 0.35));
    float diffuse = max(dot(normalize(normal.xyz), arah_matahari), 0.0);
    color = color0 / 255.0 * vec4(vec3(0.92 + 0.16 * diffuse), 1.0);
    uv = texcoord;
    v_pos = position;
    v_normal = normal;
}"#;

const SHADER_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying mediump vec4 color;
varying mediump vec2 uv;
varying vec3 v_pos;
varying vec4 v_normal;
uniform sampler2D Texture;
uniform vec4 fog_warna;
uniform vec4 fog_jarak;
uniform vec4 kamera_waktu;
void main() {
    vec2 uv2 = uv;
    float t = kamera_waktu.w;
    if (v_normal.w > 0.5 && v_normal.w < 1.5) {
        // Air sumber Minecraft tidak mengalir menyamping: animasinya
        // frame tekstur yang berubah halus. Engine ini hanya punya
        // satu frame (impor mengambil frame pertama strip), jadi
        // penggantinya drift UV sangat kecil di dalam sel tile,
        // bukan geseran besar yang terlihat meluncur aneh.
        // Grid 8 x 10.5: 10.5 = TINGGI_ATLAS_PX/TILE_PX (336/32),
        // yaitu tinggi tile dalam satuan v sejak atlas bertambah
        // region font teks papan tanda.
        vec2 sel = floor(uv * vec2(8.0, 10.5)) / vec2(8.0, 10.5);
        vec2 lokal = fract(uv * vec2(8.0, 10.5));
        lokal.y = fract(lokal.y + t * 0.008);
        lokal.x = fract(lokal.x + sin(t * 0.5 + v_pos.z * 0.6) * 0.008);
        uv2 = sel + lokal / vec2(8.0, 10.5);
    }
    vec4 tex = texture2D(Texture, uv2);
    float jarak_awal = length(v_pos - kamera_waktu.xyz);
    // Cutout daun/tanaman/pintu (jenis 2/3/4): alpha-test seperti
    // Minecraft. Daun (jenis 2) di atas 42 blok digambar opak
    // seperti fast graphics: atlas tanpa mipmap membuat lubang
    // cutout jauh berkedip/tembus langit. Dekat tetap fancy.
    bool daun_jauh = v_normal.w > 1.5 && v_normal.w < 2.5 && jarak_awal > 42.0;
    if (v_normal.w > 1.5 && tex.a < 0.5 && !daun_jauh) {
        discard;
    }
    if (daun_jauh && tex.a < 0.5) {
        tex.rgb *= 0.72;
    }
    // Alpha air konstan ~0,80 dari tile x vertex; tidak diosilasi.
    vec4 hasil = color * tex;
    // Cutout/opak biner seperti Minecraft: alpha sisa 0,5..0,99
    // tidak diblend (urutan chunk tidak diurut).
    if (v_normal.w < 0.5 || v_normal.w > 1.5) {
        hasil.a = 1.0;
    }
    float jarak = length(v_pos - kamera_waktu.xyz);
    float kabut = smoothstep(fog_jarak.x, fog_jarak.y, jarak) * 0.92;
    hasil.rgb = mix(hasil.rgb, fog_warna.rgb, kabut);
    gl_FragColor = hasil;
}"#;

const SHADER_METAL: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Uniforms {
    float4x4 Model;
    float4x4 Projection;
    float4 _Time;
    float4 fog_warna;
    float4 fog_jarak;
    float4 kamera_waktu;
};
struct Vertex {
    float3 position [[attribute(0)]];
    float2 texcoord [[attribute(1)]];
    float4 color0   [[attribute(2)]];
    float4 normal   [[attribute(3)]];
};
struct RasterizerData {
    float4 position [[position]];
    float4 color [[user(locn0)]];
    float2 uv [[user(locn1)]];
    float3 v_pos [[user(locn2)]];
    float4 v_normal [[user(locn3)]];
};
vertex RasterizerData vertexShader(Vertex v [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    RasterizerData out;
    float3 pos = v.position;
    if (v.normal.w > 2.5 && v.normal.w < 3.5) {
        float t = u.kamera_waktu.w;
        float bobot = clamp(1.0 - fract(v.texcoord.y * 10.5), 0.0, 1.0);
        bobot *= bobot;
        pos.x += sin(t * 1.4 + v.position.x * 0.8 + v.position.z * 0.6) * 0.035 * bobot;
        pos.z += cos(t * 1.1 + v.position.z * 0.7) * 0.025 * bobot;
    }
    out.position = u.Projection * u.Model * float4(pos, 1);
    float3 arah = normalize(float3(0.45, 0.85, 0.35));
    float diffuse = max(dot(normalize(v.normal.xyz), arah), 0.0);
    out.color = v.color0 / 255.0 * float4(float3(0.92 + 0.16 * diffuse), 1.0);
    out.uv = v.texcoord;
    out.v_pos = v.position;
    out.v_normal = v.normal;
    return out;
}
fragment float4 fragmentShader(RasterizerData in [[stage_in]],
                               constant Uniforms& u [[buffer(0)]],
                               texture2d<float> Texture [[texture(0)]],
                               sampler TextureSmplr [[sampler(0)]]) {
    float2 uv2 = in.uv;
    float t = u.kamera_waktu.w;
    bool air = in.v_normal.w > 0.5 && in.v_normal.w < 1.5;
    if (air) {
        float2 sel = floor(in.uv * float2(8.0, 10.5)) / float2(8.0, 10.5);
        float2 lokal = fract(in.uv * float2(8.0, 10.5));
        lokal.y = fract(lokal.y + t * 0.008);
        lokal.x = fract(lokal.x + sin(t * 0.5 + in.v_pos.z * 0.6) * 0.008);
        uv2 = sel + lokal / float2(8.0, 10.5);
    }
    float4 tex = Texture.sample(TextureSmplr, uv2);
    float jarak_awal = length(in.v_pos - u.kamera_waktu.xyz);
    bool daun_jauh = in.v_normal.w > 1.5 && in.v_normal.w < 2.5 && jarak_awal > 42.0;
    if (in.v_normal.w > 1.5 && tex.a < 0.5 && !daun_jauh) {
        discard_fragment();
    }
    if (daun_jauh && tex.a < 0.5) {
        tex.rgb *= 0.72;
    }
    float4 hasil = in.color * tex;
    if (in.v_normal.w < 0.5 || in.v_normal.w > 1.5) {
        hasil.a = 1.0;
    }
    float jarak = length(in.v_pos - u.kamera_waktu.xyz);
    float kabut = smoothstep(u.fog_jarak.x, u.fog_jarak.y, jarak) * 0.92;
    hasil.rgb = mix(hasil.rgb, u.fog_warna.rgb, kabut);
    return hasil;
}"#;

/// Muat material voxel; `None` bila shader tidak didukung perangkat
/// (gambar tetap jalan dengan material bawaan, tanpa fog shader).
fn buat_material_voxel(depth_write: bool) -> Option<Material> {
    use macroquad::window::miniquad::{
        Backend, BlendFactor, BlendState, BlendValue, CullFace, Equation,
    };
    let ctx = unsafe { get_internal_gl().quad_context };
    load_material(
        match ctx.info().backend {
            Backend::OpenGl => ShaderSource::Glsl {
                vertex: SHADER_VERTEX,
                fragment: SHADER_FRAGMENT,
            },
            Backend::Metal => ShaderSource::Msl {
                program: SHADER_METAL,
            },
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                depth_write,
                depth_test: Comparison::LessOrEqual,
                // Backface culling seperti Minecraft. Default
                // macroquad/miniquad adalah CullFace::Nothing
                // (semua muka dua sisi): itulah penyebab utama
                // dinding air seberang + lapisan internal terlihat
                // bertumpuk dari dalam kanal. Muka yang memang
                // perlu dua sisi (tanaman silang, permukaan air
                // dari bawah) digandakan eksplisit di mesher.
                cull_face: CullFace::Back,
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("fog_warna", UniformType::Float4),
                UniformDesc::new("fog_jarak", UniformType::Float4),
                UniformDesc::new("kamera_waktu", UniformType::Float4),
            ],
            ..Default::default()
        },
    )
    .ok()
}

// --- Atlas tekstur prosedural orisinal (32x32 per tile, 64 tile) ---

const TILE_PER_BARIS: usize = 8;
/// Ukuran tile atlas px. Kontrak dengan `asset_lokal.rs` (impor tile
/// RGBA 32x32) dan `ASSET-PACK.md`; jangan diubah sepihak.
const TILE_PX: usize = 32;
/// Jumlah tile atlas & barisnya; satu-satunya tempat mengubah ukuran
/// atlas (uv_tile + buat_atlas_dengan mengikuti konstanta ini).
const JUMLAH_TILE_ATLAS: usize = 72;
const BARIS_ATLAS: usize = JUMLAH_TILE_ATLAS / TILE_PER_BARIS;
/// Region font teks papan tanda di BAWAH baris blok pada atlas yang
/// sama (satu tekstur, satu mesh): sel 8x8 px, 16 kolom x 6 baris.
const FONT_SEL: usize = 8;
const FONT_KOLOM: usize = 16;
const FONT_BARIS: usize = 6;
const FONT_TINGGI_PX: usize = FONT_SEL * FONT_BARIS;
/// Tinggi total atlas blok + font (288 + 48 = 336 px). Semua UV dan
/// konstanta shader (grid air/goyangan `10.5 = 336/32`) wajib memakai
/// angka ini, bukan `BARIS_ATLAS` semata.
const TINGGI_ATLAS_PX: usize = BARIS_ATLAS * TILE_PX + FONT_TINGGI_PX;

fn uv_tile(tile: usize) -> (f32, f32, f32, f32) {
    let kolom = (tile % TILE_PER_BARIS) as f32;
    let baris = (tile / TILE_PER_BARIS) as f32;
    let lebar_atlas = (TILE_PER_BARIS * TILE_PX) as f32;
    let tinggi_atlas = TINGGI_ATLAS_PX as f32;
    // Inset setengah piksel seni agar tidak bleeding antar tile.
    let inset = 0.5 / lebar_atlas;
    let u0 = kolom * TILE_PX as f32 / lebar_atlas + inset;
    let u1 = (kolom + 1.0) * TILE_PX as f32 / lebar_atlas - inset;
    let v0 = baris * TILE_PX as f32 / tinggi_atlas + inset;
    let v1 = (baris + 1.0) * TILE_PX as f32 / tinggi_atlas - inset;
    (u0, v0, u1, v1)
}

/// Gambar glif font putih ke buffer RGBA atlas pada region di bawah
/// baris blok (kanvas sel 8x8, art 5x7 di offset (1,1) — cocok dengan
/// `uv_glyph`). Murni (tanpa GPU) supaya bisa diuji langsung.
fn raster_font_teks(bytes: &mut [u8], lebar: usize) {
    for (i, glif) in crate::font_teks::FONT_GLYPH.iter().enumerate() {
        let gx = (i % FONT_KOLOM) * FONT_SEL;
        let gy = BARIS_ATLAS * TILE_PX + (i / FONT_KOLOM) * FONT_SEL;
        for (kolom, byte) in glif.iter().enumerate() {
            for baris in 0..7u32 {
                if (byte >> baris) & 1 == 1 {
                    let idx = ((gy + 1 + baris as usize) * lebar + gx + 1 + kolom) * 4;
                    bytes[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
    }
}

/// Pecah label papan tanda menjadi maksimum 2 baris x 8 karakter.
/// Huruf dijadikan besar (font hanya punya glif kapital). Utama:
/// pindah di spasi supaya kata tidak terpotong; bila sisa tidak
/// muat di baris kedua (atau kata pertama > 8), wrapping per
/// karakter seperti tanda Minecraft.
fn pecah_label(teks: &str) -> [String; 2] {
    let polos: String = teks
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .collect();
    let bersih = polos.split_whitespace().collect::<Vec<_>>().join(" ");
    if bersih.len() <= 8 {
        return [bersih, String::new()];
    }
    let mut baris0 = String::new();
    let mut habis = 0usize;
    for (i, kata) in bersih.split(' ').enumerate() {
        if baris0.len() + kata.len() + usize::from(!baris0.is_empty()) <= 8 {
            if !baris0.is_empty() {
                baris0.push(' ');
            }
            baris0.push_str(kata);
            habis = i + 1;
        } else {
            break;
        }
    }
    let sisa = bersih.split(' ').skip(habis).collect::<Vec<_>>().join(" ");
    if !baris0.is_empty() {
        // Baris pertama sudah berhenti di spasi; baris kedua mengambil
        // sisa sebanyak 8 karakter (kelebihan > 16 karakter hilang).
        let b1 = sisa.chars().take(8).collect::<String>();
        return [baris0, b1.trim_end().to_string()];
    }
    // Kata pertama tidak muat sama sekali: wrapping per karakter
    // seperti tanda Minecraft.
    let potong = bersih[..8].rfind(' ').filter(|&p| p > 0).unwrap_or(8);
    let b0 = bersih[..potong].to_string();
    let b1 = bersih[potong..]
        .trim_start()
        .chars()
        .take(8)
        .collect::<String>();
    [b0, b1.trim_end().to_string()]
}

/// UV art glif font (5x7 px di dalam sel 8x8, offset (1,1)) pada
/// region font di bawah baris blok. Tanpa inset: tetangga sel adalah
/// piksel transparan, jadi tidak mungkin bleeding.
fn uv_glyph(kunci: usize) -> (f32, f32, f32, f32) {
    let kolom = (kunci % FONT_KOLOM) as f32;
    let baris = (kunci / FONT_KOLOM) as f32;
    let lebar_atlas = (TILE_PER_BARIS * TILE_PX) as f32;
    let tinggi_atlas = TINGGI_ATLAS_PX as f32;
    let px0 = kolom * FONT_SEL as f32 + 1.0;
    let py0 = (BARIS_ATLAS * TILE_PX) as f32 + baris * FONT_SEL as f32 + 1.0;
    (
        px0 / lebar_atlas,
        py0 / tinggi_atlas,
        (px0 + 5.0) / lebar_atlas,
        (py0 + 7.0) / tinggi_atlas,
    )
}

type Rgba = [u8; 4];

/// Piksel tile atlas 32x32 (px, py dalam 0..32). Seluruhnya digambar
/// prosedural orisinal Milestone 9: palet lebih natural (rumput tidak
/// neon), detail gumpal (cluster) + bintik halus, bevel tepi, dan tile
/// varian 32-63 untuk memecah tiling. Lihat `ASSET-PACK.md`.
#[allow(clippy::manual_is_multiple_of)]
fn piksel_tile(tile: usize, px: usize, py: usize) -> Rgba {
    let acak = hash2(px as i32, py as i32, 1000 + tile as u32) % 100;
    // Gumpal 3-4 piksel agar tekstur tidak terlihat seperti noise TV.
    let gumpal = hash2((px / 3) as i32, (py / 3) as i32, 2000 + tile as u32) % 100;
    let variasi = |dasar: [u8; 3], rentang: i32| -> Rgba {
        let d = ((acak as i32 % (rentang * 2 + 1)) - rentang) / 2 + ((gumpal as i32 % 13) - 6);
        [
            (dasar[0] as i32 + d).clamp(0, 255) as u8,
            (dasar[1] as i32 + d).clamp(0, 255) as u8,
            (dasar[2] as i32 + d).clamp(0, 255) as u8,
            255,
        ]
    };
    let rumput = |dasar: [u8; 3], terang: [u8; 3], gelap: [u8; 3]| -> Rgba {
        if gumpal < 18 {
            variasi(gelap, 8)
        } else if gumpal > 82 {
            variasi(terang, 8)
        } else if acak < 7 {
            variasi(terang, 6) // helai menonjol
        } else {
            variasi(dasar, 9)
        }
    };
    let daun = |dasar: [u8; 3], terang: [u8; 3], gelap: [u8; 3], bunga: bool| -> Rgba {
        // Lubang cutout secukupnya (6%): kanopi rapat hijau jenuh,
        // bukan pucat berbintik lubang.
        if acak < 6 {
            [0, 0, 0, 0] // lubang tembus cahaya
        } else if bunga && gumpal > 86 && acak < 55 {
            variasi([232, 130, 170], 10) // bunga pink berkelompok
        } else if gumpal < 26 {
            variasi(gelap, 8)
        } else if gumpal > 74 {
            variasi(terang, 8)
        } else {
            variasi(dasar, 9)
        }
    };
    let papan = |dasar: [u8; 3], gelap: [u8; 3]| -> Rgba {
        let baris = py / 8;
        if py % 8 == 7 {
            variasi(gelap, 5) // celah antar papan
        } else if py % 8 == 0 {
            variasi(
                [
                    dasar[0].saturating_add(22),
                    dasar[1].saturating_add(18),
                    dasar[2].saturating_add(10),
                ],
                5,
            )
        } else if (px == 2 || px == 29) && py % 8 == 4 {
            [84, 64, 40, 255] // paku
        } else if (px + baris * 5) % 9 == 0 {
            variasi(gelap, 7) // serat kayu
        } else {
            let geser = [0i32, 7, -6, 4][baris % 4];
            variasi(
                [
                    (dasar[0] as i32 + geser).clamp(0, 255) as u8,
                    (dasar[1] as i32 + geser).clamp(0, 255) as u8,
                    (dasar[2] as i32 + geser / 2).clamp(0, 255) as u8,
                ],
                7,
            )
        }
    };
    let sirap = |dasar: [u8; 3], gelap: [u8; 3], terang: [u8; 3]| -> Rgba {
        let baris = py / 8;
        let geser = if baris % 2 == 0 { 0 } else { 4 };
        if py % 8 >= 6 {
            variasi(gelap, 5) // bayangan bawah sirap
        } else if py % 8 == 0 {
            variasi(terang, 5)
        } else if (px + geser) % 8 == 7 {
            variasi(gelap, 6)
        } else {
            variasi(dasar, 8)
        }
    };
    let plester = |dasar: [u8; 3], motif: bool| -> Rgba {
        // Motif belah ketupat samar (varian dinding) + noda plester.
        if motif && (px as i32 - 16).abs() + (py as i32 - 16).abs() == 9 {
            variasi(
                [
                    dasar[0].saturating_sub(26),
                    dasar[1].saturating_sub(26),
                    dasar[2].saturating_sub(20),
                ],
                4,
            )
        } else if gumpal < 12 {
            variasi(
                [
                    dasar[0].saturating_sub(14),
                    dasar[1].saturating_sub(14),
                    dasar[2].saturating_sub(12),
                ],
                5,
            )
        } else {
            variasi(dasar, 6)
        }
    };
    let karpet = |dasar: [u8; 3], aksen: [u8; 3]| -> Rgba {
        let tepi = px < 3 || py < 3 || px > 28 || py > 28;
        let motif = (px as i32 - 16).abs() + (py as i32 - 16).abs() <= 6;
        if tepi || motif {
            variasi(aksen, 6)
        } else {
            variasi(dasar, 7)
        }
    };
    let awning = |warna: [u8; 3]| -> Rgba {
        if py > 28 {
            variasi([96, 78, 62], 5) // bayangan rumbai bawah
        } else if (px / 8) % 2 == 0 {
            variasi(warna, 7)
        } else {
            variasi([244, 236, 218], 6)
        }
    };
    let bunga_silang = |kelopak: [u8; 3], tengah: [u8; 3]| -> Rgba {
        let (dx, dy) = (px as i32 - 16, py as i32 - 9);
        let jarak = dx * dx + dy * dy;
        if jarak <= 9 {
            variasi(tengah, 6)
        } else if jarak <= 42 && (dx.abs() > 2 || dy.abs() > 2) {
            variasi(kelopak, 9)
        } else if (15..=17).contains(&px) && py > 13 {
            variasi([62, 122, 48], 8) // tangkai
        } else if py > 20 && py < 27 && ((px as i32 - 16).abs() == (py as i32 - 20)) {
            variasi([76, 140, 54], 8) // daun tangkai
        } else {
            [0, 0, 0, 0]
        }
    };
    match tile {
        0 => rumput([88, 152, 58], [116, 182, 74], [66, 124, 46]),
        32 => rumput([104, 170, 66], [134, 198, 84], [80, 142, 52]),
        33 => rumput([72, 134, 52], [96, 162, 64], [54, 108, 40]),
        // Sisi rumput: bibir rumput bergerigi + akar menjuntai di tanah.
        1 => {
            let bibir = 6 + (hash2((px / 2) as i32, 0, 55) % 5) as usize;
            if py < bibir {
                rumput([84, 148, 56], [110, 176, 70], [62, 118, 44])
            } else if py < bibir + 3 && px % 5 == 2 {
                variasi([96, 128, 60], 8)
            } else {
                variasi([128, 92, 62], 11)
            }
        }
        2 => {
            if gumpal < 14 {
                variasi([104, 72, 48], 7)
            } else if acak < 5 {
                variasi([158, 128, 96], 7) // kerikil kecil
            } else {
                variasi([128, 92, 62], 11)
            }
        }
        63 => variasi([110, 78, 54], 11),
        3 => {
            if py % 11 == 10 || (px + py * 2) % 17 == 0 {
                variasi([98, 100, 104], 5)
            } else {
                variasi([126, 128, 132], 8)
            }
        }
        4 => variasi([222, 206, 164], 8),
        62 => {
            if gumpal > 80 {
                variasi([168, 156, 138], 8) // batu sungai di pasir
            } else {
                variasi([216, 198, 156], 8)
            }
        }
        // Kulit kayu: alur vertikal dalam + mata kayu.
        5 => {
            if px % 6 == 0 || px % 6 == 5 {
                variasi([74, 56, 34], 6)
            } else if (px as i32 - 20).abs() + (py as i32 - 12).abs() <= 2 {
                variasi([88, 66, 40], 5)
            } else {
                variasi([104, 80, 50], 8)
            }
        }
        6 => {
            let d = (px as i32 - 16).abs().max((py as i32 - 16).abs());
            if d >= 15 {
                variasi([92, 70, 42], 6) // kulit tepi
            } else if d % 3 == 0 {
                variasi([186, 150, 96], 6)
            } else {
                variasi([160, 126, 78], 7)
            }
        }
        7 => daun([48, 132, 36], [72, 164, 46], [32, 102, 28], false),
        34 => daun([62, 152, 40], [88, 186, 54], [44, 120, 32], false),
        35 => daun([34, 104, 32], [48, 134, 40], [24, 80, 24], false),
        52 => daun([54, 142, 42], [76, 176, 52], [38, 110, 32], true),
        8 => papan([172, 136, 88], [124, 94, 56]),
        38 => papan([186, 146, 92], [136, 102, 60]),
        31 => papan([96, 68, 42], [64, 44, 26]),
        // Kaca: bingkai putih + palang tengah + kilau diagonal.
        9 => {
            if px < 2 || py < 2 || px > 29 || py > 29 || px == 15 || px == 16 {
                [226, 238, 240, 255]
            } else if (px + py) % 32 == 12 || (px + py) % 32 == 13 {
                // Kaca blok Minecraft = cutout (alpha biner), bukan
                // translusen: coretan kilau opak, interior transparan.
                [255, 255, 255, 255]
            } else {
                [176, 216, 228, 0]
            }
        }
        10 => {
            let baris = py / 8;
            let geser = if baris % 2 == 0 { 0 } else { 8 };
            if py % 8 == 7 || (px + geser) % 16 == 15 {
                variasi([196, 182, 170], 6) // mortar
            } else if py % 8 == 0 {
                variasi([172, 88, 68], 7)
            } else {
                variasi([152, 74, 58], 10)
            }
        }
        11 => sirap([146, 72, 52], [104, 48, 36], [172, 92, 66]),
        36 => sirap([158, 80, 56], [114, 54, 40], [184, 100, 72]),
        53 => sirap([44, 128, 128], [30, 92, 96], [66, 156, 152]),
        54 => sirap([82, 96, 118], [56, 68, 88], [106, 122, 146]),
        // Jalan: lempeng batu besar bersela tanah.
        12 | 37 => {
            let dasar = if tile == 12 {
                [162, 152, 138]
            } else {
                [150, 142, 130]
            };
            let sel_x = px / 16;
            let sel_y = py / 16;
            let geser = hash2(sel_x as i32, sel_y as i32, 88) % 14;
            if px % 16 == 15 || py % 16 == 15 || px % 16 == 0 && py % 16 == 0 {
                variasi([112, 104, 92], 6)
            } else {
                variasi(
                    [
                        (dasar[0] + geser as i32 - 7).clamp(0, 255) as u8,
                        (dasar[1] + geser as i32 - 7).clamp(0, 255) as u8,
                        (dasar[2] + geser as i32 - 7).clamp(0, 255) as u8,
                    ],
                    7,
                )
            }
        }
        // Air: biru mendekati tint biome Minecraft #3F76E4
        // (63,118,228) + garis ombak terang terputus. Alpha tile
        // 218/255; dikali alpha vertex 240/255 hasil ~0,80.
        13 => {
            let ombak = (py + (px / 6)) % 9 == 0 && (px + py * 3) % 13 < 8;
            if ombak {
                [150, 192, 255, 218]
            } else {
                let dalam = py as i32 / 4;
                let mut warna = variasi(
                    [
                        (56 + dalam).clamp(0, 255) as u8,
                        (112 + dalam * 2).clamp(0, 255) as u8,
                        (224 - dalam).clamp(0, 255) as u8,
                    ],
                    7,
                );
                warna[3] = 218;
                warna
            }
        }
        14 => {
            let sel = hash2((px / 8) as i32, (py / 8) as i32, 77) % 26;
            if px % 8 == 7 || py % 8 == 7 {
                variasi([82, 84, 88], 5)
            } else if px % 8 == 0 || py % 8 == 0 {
                variasi([150, 152, 156], 6)
            } else {
                variasi([116 + sel as u8, 118 + sel as u8, 122 + sel as u8], 7)
            }
        }
        15 => plester([240, 232, 216], false),
        59 => plester([234, 224, 204], true),
        16 => plester([132, 92, 176], false),
        60 => plester([122, 84, 166], true),
        17 => plester([50, 136, 140], false),
        61 => plester([44, 126, 132], true),
        55 => plester([196, 116, 78], false),
        56 => plester([242, 226, 192], true),
        18 => {
            if px < 2 || py < 2 || px > 29 || py > 29 {
                [198, 152, 34, 255]
            } else if (px + py) % 28 < 4 {
                [255, 232, 130, 255] // kilau
            } else {
                variasi([242, 198, 64], 8)
            }
        }
        // Lampu: rangka kayu + kaca kuning berpendar (tengah paling terang).
        19 => {
            if px < 3 || py < 3 || px > 28 || py > 28 || px == 15 || px == 16 {
                variasi([92, 66, 38], 5)
            } else {
                let d = (px as i32 - 16).abs() + (py as i32 - 16).abs();
                if d < 7 {
                    [255, 240, 176, 255]
                } else {
                    variasi([255, 214, 112], 9)
                }
            }
        }
        20 => karpet([172, 56, 50], [128, 38, 36]),
        21 => karpet([118, 72, 164], [86, 50, 128]),
        22 => karpet([42, 124, 128], [30, 92, 98]),
        23 => {
            if py % 16 >= 14 || py < 2 {
                variasi([120, 88, 52], 5) // papan rak
            } else {
                let warna = [
                    [170, 60, 50],
                    [60, 110, 170],
                    [70, 150, 70],
                    [210, 170, 60],
                    [130, 80, 170],
                    [200, 120, 50],
                    [52, 140, 140],
                    [180, 90, 130],
                ];
                let buku = (px / 4) % warna.len();
                if px % 4 == 3 {
                    variasi([70, 52, 34], 5)
                } else {
                    variasi(warna[buku], 8)
                }
            }
        }
        // Layar grafik usaha: grid samar + garis naik + batang.
        24 => {
            let garis = (py as i32 - (26 - px as i32 * 2 / 3)).abs() <= 1 && px > 3;
            let batang = px % 8 >= 5 && py > 30 - (px / 8) * 4 && py < 30;
            if garis {
                [84, 232, 204, 255]
            } else if batang {
                variasi([36, 140, 150], 6)
            } else if px % 8 == 0 || py % 8 == 0 {
                variasi([26, 48, 66], 4)
            } else {
                variasi([16, 32, 46], 5)
            }
        }
        // Rumput tinggi silang: beberapa helai meruncing menyebar.
        25 => {
            let helai = [6i32, 11, 16, 21, 26].iter().any(|&akar| {
                let miring = (32 - py as i32) / 6;
                (px as i32 - (akar + miring - 2)).abs() <= 1 && py as i32 > 6 + (akar % 7)
            });
            if helai {
                variasi([80, 148, 54], 10)
            } else {
                [0, 0, 0, 0]
            }
        }
        26 => bunga_silang([214, 62, 62], [250, 214, 84]),
        27 => bunga_silang([248, 206, 62], [196, 120, 44]),
        50 => bunga_silang([156, 96, 214], [250, 230, 150]),
        28 => {
            if acak < 6 {
                [255, 255, 255, 255]
            } else {
                variasi([238, 244, 250], 5)
            }
        }
        29 => {
            if py < 8 {
                variasi([238, 244, 250], 5)
            } else {
                variasi([128, 92, 62], 11)
            }
        }
        30 => {
            let sel = hash2((px / 6) as i32, (py / 6) as i32, 99) % 40;
            variasi([(118 + sel) as u8, (110 + sel) as u8, (102 + sel) as u8], 9)
        }
        39 => {
            let baris = py / 11;
            let geser = if baris % 2 == 0 { 0 } else { 11 };
            if py % 11 == 10 || (px + geser) % 22 == 21 {
                variasi([96, 98, 102], 5)
            } else if py % 11 == 0 {
                variasi([158, 160, 164], 5)
            } else {
                variasi([134, 136, 140], 7)
            }
        }
        // Peti: rangka + papan + palang diagonal.
        40 => {
            let rangka = px < 4 || py < 4 || px > 27 || py > 27;
            let diagonal = (px as i32 - py as i32).abs() < 3;
            if rangka || diagonal {
                variasi([124, 92, 54], 6)
            } else {
                papan([176, 140, 92], [130, 98, 60])
            }
        }
        41 => {
            if py == 6 || py == 7 || py == 24 || py == 25 {
                variasi([92, 94, 100], 5) // gelang besi tong
            } else if px % 8 == 7 {
                variasi([110, 82, 50], 6)
            } else {
                variasi([146, 110, 68], 8)
            }
        }
        42 => {
            let d = (px as i32 - 16).abs().max((py as i32 - 16).abs());
            if d >= 14 {
                variasi([110, 82, 50], 6)
            } else if px % 8 == 7 {
                variasi([124, 94, 56], 6)
            } else {
                variasi([164, 128, 82], 7)
            }
        }
        // Papan tanda: papan kayu berbingkai POLOS — teks asli
        // digambar engine dari font 5x7 (font_teks), bukan garis cat.
        43 => {
            if px < 3 || py < 3 || px > 28 || py > 28 {
                variasi([96, 68, 42], 5)
            } else {
                papan([150, 108, 64], [110, 78, 44])
            }
        }
        // Pintu: kusen + jendela kecil + papan vertikal + gagang.
        // Pintu bawah: panel papan + gagang, tanpa jendela
        // (jendela ada di tile atas 64).
        44 => {
            if !(3..=28).contains(&px) || !(3..=29).contains(&py) {
                variasi([92, 64, 38], 5)
            } else if (px as i32 - 25).abs() + (py as i32 - 14).abs() <= 2 {
                [232, 192, 80, 255]
            } else if px % 7 == 0 {
                variasi([116, 84, 50], 6)
            } else {
                variasi([150, 110, 66], 8)
            }
        }
        // Pintu atas: jendela lebih besar + papan vertikal, tanpa
        // gagang (gagang ada di tile bawah 44).
        64 => {
            if !(3..=28).contains(&px) || !(3..=29).contains(&py) {
                variasi([92, 64, 38], 5)
            } else if (5..=17).contains(&py) && (8..=23).contains(&px) {
                if px == 8 || px == 23 || py == 5 || py == 17 || px == 15 {
                    variasi([92, 64, 38], 5)
                } else {
                    [176, 216, 228, 200]
                }
            } else if px % 7 == 0 {
                variasi([116, 84, 50], 6)
            } else {
                variasi([150, 110, 66], 8)
            }
        }
        65..=71 => papan([150, 108, 64], [110, 78, 44]),
        45 => awning([204, 66, 58]),
        46 => awning([44, 150, 150]),
        47 => awning([140, 92, 196]),
        // Pagar: tekstur kayu opak penuh. Bentuk tiang+rel kini
        // geometri model (kotak_pagar), bukan alpha cutout kubus.
        48 => papan([166, 128, 80], [128, 94, 54]),
        // Semak silang: gumpalan daun + bunga kecil, sudut transparan.
        49 => {
            let (dx, dy) = (px as i32 - 16, py as i32 - 18);
            if dx * dx + dy * dy > 210 || py > 30 {
                [0, 0, 0, 0]
            } else if gumpal > 84 && acak < 50 {
                variasi([240, 150, 90], 9)
            } else if gumpal < 30 {
                variasi([44, 104, 40], 8)
            } else {
                variasi([66, 138, 52], 9)
            }
        }
        51 => {
            if (px + py) % 19 == 0 {
                variasi([88, 90, 94], 5)
            } else if px < py {
                variasi([138, 140, 144], 7)
            } else {
                variasi([112, 114, 118], 7)
            }
        }
        57 => {
            if py == 15 || py == 16 {
                variasi([150, 104, 52], 6) // tali pengikat jerami
            } else if px % 3 == 0 {
                variasi([206, 168, 84], 8)
            } else {
                variasi([228, 192, 104], 8)
            }
        }
        58 => {
            let d = (px as i32 - 16).abs().max((py as i32 - 16).abs());
            if d % 4 == 0 {
                variasi([206, 168, 84], 7)
            } else {
                variasi([232, 198, 112], 7)
            }
        }
        _ => [255, 0, 255, 255],
    }
}

fn buat_atlas() -> Texture2D {
    buat_atlas_dengan(None)
}

/// Atlas asset pack orisinal Milestone 9 (64px/tile, 8x8) yang
/// dibundel dari `assets-original/` — semua orisinal proyek, tanpa
/// aset Mojang. Lihat `ASSET-PACK.md` untuk kontrak & pemetaan.
const ATLAS_PACK_PNG: &[u8] = include_bytes!("../assets-original/atlas/atlas-512-quant.png");

/// Pemetaan indeks tile engine -> indeks tile pack untuk tile 31-63
/// (0-30 sama persis). Tile engine yang tidak ada di daftar ini
/// (pagar, semak, bunga ungu, daun berbunga/gelap, jerami, awning
/// ungu, varian atap) memakai tile prosedural orisinal.
const PETA_PACK: &[(usize, usize)] = &[
    (31, 43), // trim kayu gelap <- planks_dark
    (32, 31), // rumput terang <- grass_top_b
    (33, 32), // rumput pekat <- grass_top_c
    (37, 33), // jalan varian <- paving_b
    (38, 44), // papan varian <- bamboo
    (39, 35), // bata batu <- stone_bricks
    (40, 49), // peti <- crate
    (41, 50), // tong samping
    (42, 51), // tong atas
    (43, 52), // papan tanda <- sign_blank
    (45, 40), // awning merah
    (46, 41), // awning teal
    (53, 60), // atap teal <- roof_teal
    (54, 39), // atap slate <- metal_corrugated
    (55, 45), // terakota <- terracotta_floor
    (56, 58), // krem <- wall_cream_trim
    (59, 36), // dinding putih varian <- concrete
    (60, 53), // dinding ungu varian <- banner_plum
    (61, 46), // dinding teal varian <- ceramic_teal
    (62, 56), // pasir berbatu <- sandstone
    (63, 34), // tanah pekat <- dirt_path
];

/// Tile pack terdekode 32x32 per indeks engine (di-cache sekali).
/// Kosong bila PNG gagal didekode: engine jatuh ke prosedural penuh.
fn tiles_pack() -> &'static [(usize, Vec<u8>)] {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Vec<(usize, Vec<u8>)>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let Ok(gambar) = Image::from_file_with_format(ATLAS_PACK_PNG, Some(ImageFormat::Png))
        else {
            return Vec::new();
        };
        if gambar.width != 512 || gambar.height != 512 {
            return Vec::new();
        }
        let ambil = |indeks_pack: usize| -> Vec<u8> {
            let (ox, oy) = ((indeks_pack % 8) * 64, (indeks_pack / 8) * 64);
            let mut tile = vec![0u8; TILE_PX * TILE_PX * 4];
            for y in 0..TILE_PX {
                for x in 0..TILE_PX {
                    // Downscale 64px pack -> 32px engine dengan pooling
                    // sadar-alfa: alpha = MAKSIMUM kotak 2x2 supaya
                    // garis tanaman 1-2px tidak lenyap di bawah
                    // ambang cutout shader (alpha<0,5) — itulah akar
                    // "daun/rumput belang" (putus-putus). Warna =
                    // rata-rata BERBOBOT alpha: piksel transparan tidak
                    // menggelapkan warna garis. Kotak sepenuhnya opak
                    // identik dengan rata-rata biasa (nol regresi).
                    let mut jumlah_rgb = [0u32; 3];
                    let mut berat = 0u32;
                    let mut alpha_maks = 0u8;
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let i = ((oy + y * 2 + dy) * 512 + ox + x * 2 + dx) * 4;
                            let a = gambar.bytes[i + 3];
                            alpha_maks = alpha_maks.max(a);
                            let a32 = a as u32;
                            for c in 0..3 {
                                jumlah_rgb[c] += gambar.bytes[i + c] as u32 * a32;
                            }
                            berat += a32;
                        }
                    }
                    let tujuan = (y * TILE_PX + x) * 4;
                    if berat == 0 {
                        // Kotak kosong: biarkan RGBA nol.
                        continue;
                    }
                    for c in 0..3 {
                        tile[tujuan + c] = (jumlah_rgb[c] / berat) as u8;
                    }
                    tile[tujuan + 3] = alpha_maks;
                }
            }
            tile
        };
        let mut hasil: Vec<(usize, Vec<u8>)> = (0..31).map(|i| (i, ambil(i))).collect();
        hasil.extend(
            PETA_PACK
                .iter()
                .map(|&(engine, pack)| (engine, ambil(pack))),
        );
        hasil
    })
}

/// Atlas bawaan orisinal + pack, dengan tile tertentu ditimpa tile
/// RGBA 32x32 hasil impor asset lokal milik pengguna (Milestone 9).
/// Tile impor yang ukurannya salah diabaikan (tetap bawaan/pack).
fn buat_atlas_dengan(tiles_impor: Option<&[(usize, Vec<u8>)]>) -> Texture2D {
    let lebar = TILE_PER_BARIS * TILE_PX;
    let tinggi = TINGGI_ATLAS_PX;
    let mut bytes = vec![0u8; lebar * tinggi * 4];
    for tile in 0..JUMLAH_TILE_ATLAS {
        let ox = (tile % TILE_PER_BARIS) * TILE_PX;
        let oy = (tile / TILE_PER_BARIS) * TILE_PX;
        for py in 0..TILE_PX {
            for px in 0..TILE_PX {
                let mut warna = piksel_tile(tile, px, py);
                // Bevel tepi halus pada tile opak: atas lebih terang,
                // bawah lebih gelap, memberi kedalaman tanpa shader.
                let tile_alpha = matches!(
                    tile,
                    7 | 9 | 13 | 25 | 26 | 27 | 34 | 35 | 44 | 49 | 50 | 52 | 64
                );
                if !tile_alpha && warna[3] == 255 {
                    let faktor = if py == 0 {
                        1.10
                    } else if py == TILE_PX - 1 {
                        0.82
                    } else if px == 0 {
                        1.04
                    } else if px == TILE_PX - 1 {
                        0.92
                    } else {
                        1.0
                    };
                    for c in &mut warna[..3] {
                        *c = ((*c as f32) * faktor).clamp(0.0, 255.0) as u8;
                    }
                }
                let i = ((oy + py) * lebar + ox + px) * 4;
                bytes[i..i + 4].copy_from_slice(&warna);
            }
        }
    }
    // Lapisan asset pack orisinal di atas prosedural; tile impor
    // lokal milik pengguna (bila ada) menimpa di atasnya lagi.
    for (tile, rgba) in tiles_pack() {
        let ox = (tile % TILE_PER_BARIS) * TILE_PX;
        let oy = (tile / TILE_PER_BARIS) * TILE_PX;
        for y in 0..TILE_PX {
            let tujuan = ((oy + y) * lebar + ox) * 4;
            let sumber = y * TILE_PX * 4;
            bytes[tujuan..tujuan + TILE_PX * 4]
                .copy_from_slice(&rgba[sumber..sumber + TILE_PX * 4]);
        }
    }
    // M10: harmoniskan palet bawaan (desaturasi lembut + hangat)
    // agar tidak jenuh/ramai; tile impor pengguna tidak diubah
    // (ditempel sesudah langkah ini).
    // M13: tile daun (7/34/35/52) dan air (13) dikecualikan dari
    // desaturasi — itulah yang membuat daun pucat dan air kelabu.
    // Daun bawaan justru dijenuhkan hijaunya, air bawaan digeser
    // mendekati tint biome Minecraft #3F76E4 sambil mempertahankan
    // pola terang/gelap tile-nya. Tile impor menimpa sesudah ini,
    // jadi warna asset pengguna tidak diubah sama sekali.
    for tile in 0..JUMLAH_TILE_ATLAS {
        let ox = (tile % TILE_PER_BARIS) * TILE_PX;
        let oy = (tile / TILE_PER_BARIS) * TILE_PX;
        for y in 0..TILE_PX {
            for x in 0..TILE_PX {
                let i = ((oy + y) * lebar + ox + x) * 4;
                let piksel = &mut bytes[i..i + 4];
                if piksel[3] == 0 {
                    continue;
                }
                match tile {
                    7 | 34 | 35 | 52 => {
                        piksel[0] = (piksel[0] as f32 * 0.82).clamp(0.0, 255.0) as u8;
                        piksel[1] = (piksel[1] as f32 * 1.18).clamp(0.0, 255.0) as u8;
                        piksel[2] = (piksel[2] as f32 * 0.82).clamp(0.0, 255.0) as u8;
                    }
                    13 => {
                        let lum = 0.299 * piksel[0] as f32
                            + 0.587 * piksel[1] as f32
                            + 0.114 * piksel[2] as f32;
                        let faktor = (0.35 + 0.65 * lum / 110.0).clamp(0.5, 1.25);
                        for (c, target) in piksel[..3].iter_mut().zip([63.0f32, 118.0, 228.0]) {
                            *c =
                                (*c as f32 * 0.35 + target * faktor * 0.65).clamp(0.0, 255.0) as u8;
                        }
                    }
                    _ => {
                        let lum = 0.299 * piksel[0] as f32
                            + 0.587 * piksel[1] as f32
                            + 0.114 * piksel[2] as f32;
                        for (c, hangat) in piksel[..3].iter_mut().zip([1.03f32, 1.0, 0.96]) {
                            *c = ((*c as f32 * 0.80 + lum * 0.20) * hangat).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
    }
    if let Some(tiles) = tiles_impor {
        for (tile, rgba) in tiles {
            if *tile >= JUMLAH_TILE_ATLAS || rgba.len() != TILE_PX * TILE_PX * 4 {
                continue;
            }
            let ox = (tile % TILE_PER_BARIS) * TILE_PX;
            let oy = (tile / TILE_PER_BARIS) * TILE_PX;
            for y in 0..TILE_PX {
                let tujuan = ((oy + y) * lebar + ox) * 4;
                let sumber = y * TILE_PX * 4;
                bytes[tujuan..tujuan + TILE_PX * 4]
                    .copy_from_slice(&rgba[sumber..sumber + TILE_PX * 4]);
            }
        }
    }
    raster_font_teks(&mut bytes, lebar);
    let gambar = Image {
        bytes,
        width: lebar as u16,
        height: tinggi as u16,
    };
    let tekstur = Texture2D::from_image(&gambar);
    tekstur.set_filter(FilterMode::Nearest);
    tekstur
}

#[cfg(test)]
mod uji {
    use super::*;

    fn dunia_kecil() -> VoxelWorld {
        // Tanpa atlas GPU: bangun manual untuk uji meshing murni.
        VoxelWorld::kosong_dengan_atlas(8, 8, 8, ivec3(0, 0, 0), false)
    }

    #[test]
    fn satu_blok_enam_muka_dua_blok_sepuluh() {
        let mut w = dunia_kecil();
        w.taruh(2, 2, 2, Block::Stone);
        w.bangun_mesh();
        assert_eq!(w.jumlah_muka, 6);
        // Blok bersebelahan: dua muka bersama ter-cull (face culling).
        w.taruh(3, 2, 2, Block::Stone);
        w.bangun_mesh();
        assert_eq!(w.jumlah_muka, 10);
    }

    #[test]
    fn pendaratan_cepat_mengeluarkan_kaki_yang_tertanam_di_blok() {
        // Bug laporan uji: "di ujung blok pasti glitch". Saat jatuh
        // cepat, gerak_vertikal berhenti TEPAT SEBELUM menabrak, jadi
        // kaki bisa berhenti dengan sebagian badan di dalam blok lantai
        // (mis. kaki 0,10 pada lantai yang permukaannya 1,0). Kode
        // pendaratan lama hanya menempel bila permukaan <= kaki+0,01,
        // sehingga kasus ini tidak diperbaiki: pemain tertanam, tidak
        // bisa bergerak, dan tampak "glitch".
        let mut w = dunia_kecil();
        // Lantai blok padat di y=0 (permukaannya 1,0).
        w.taruh(2, 0, 2, Block::Stone);
        let kaki_tertanam = vec3(2.5, 0.10, 2.5);
        // Prasyarat bug: posisi itu memang menabrak.
        assert!(
            w.menabrak(kaki_tertanam, 0.3, 1.8),
            "posisi uji harus benar-benar tertanam"
        );
        let hasil = w.tempelkan_permukaan(kaki_tertanam, 0.3, 1.8);
        assert!(
            !w.menabrak(hasil, 0.3, 1.8),
            "setelah ditempelkan, pemain masih menabrak: {hasil:?}"
        );
        assert!(
            (hasil.y - 1.0).abs() < 0.001,
            "kaki harus tepat di permukaan blok (1,0), dapat {}",
            hasil.y
        );
    }

    #[test]
    fn tempelkan_permukaan_tidak_merusak_pendaratan_normal() {
        // Kasus normal (kaki sudah tepat di permukaan) tidak berubah.
        let mut w = dunia_kecil();
        w.taruh(2, 0, 2, Block::Stone);
        let kaki = vec3(2.5, 1.0, 2.5);
        let hasil = w.tempelkan_permukaan(kaki, 0.3, 1.8);
        assert!((hasil.y - 1.0).abs() < 0.001, "y berubah: {}", hasil.y);
        // Tanpa lantai, kaki jatuh ke dasar dunia, bukan tertahan.
        let kosong = w.tempelkan_permukaan(vec3(5.5, 4.0, 5.5), 0.3, 1.8);
        assert!(kosong.y < 1.0, "tanpa lantai harus turun: {}", kosong.y);
    }
    #[test]
    fn daun_pintu_benar_benar_digambar_enam_muka() {
        // Keluhan pengguna: "bangunannya belum ada pintu".
        // Test ini memastikan Blok::Door BUKAN hanya data yang benar,
        // tetapi betul menghasilkan geometri mesh. Panel tipis punya
        // 6 muka (depan, belakang, 2 samping, atas, bawah), jadi
        // bila jumlah muka 0 berarti pintu tidak pernah tergambar.
        let mut w = dunia_kecil();
        w.taruh(2, 2, 2, Block::Door);
        w.bangun_mesh();
        assert_eq!(
            w.jumlah_muka, 6,
            "daun pintu tidak menghasilkan muka: {}",
            w.jumlah_muka
        );
        // Dua daun bertumpuk (tinggi pintu standar Minecraft 2 blok)
        // = 12 muka.
        w.taruh(2, 3, 2, Block::Door);
        w.bangun_mesh();
        assert_eq!(w.jumlah_muka, 12, "daun pintu 2 tinggi: {}", w.jumlah_muka);
        // Pintu tidak menutup jalur walau tergambar.
        assert!(!Block::Door.solid());
        assert!(!Block::Door.opaque());
        // Daun tertutup tetap tergambar sebagai panel (6 muka) dan
        // tidak menyembunyikan muka tetangganya.
        w.taruh(2, 2, 2, Block::DoorClosed);
        w.bangun_mesh();
        assert!(!Block::DoorClosed.opaque());
        assert!(w.jumlah_muka > 0, "daun pintu tertutup tidak tergambar");
    }

    #[test]
    fn pintu_terdekat_terdeteksi_dari_posisi_berdiri_di_depan_fasad() {
        // Harness bukti visual sempat gagal menemukan prompt pintu dari
        // posisi berdiri wajar, jadi deteksi diuji untuk SEMUA pintu.
        // Sebagian pintu berdiri di teras bertingkat, jadi tinggi kaki
        // diambil dari dasar pintunya sendiri (pemain yang berdiri di
        // depan pintu itu), bukan dari permukaan tanah jauh di depan.
        let w = VoxelWorld::plaza_dengan_atlas(false);
        let mut gagal = Vec::new();
        for &(px, pz) in w.daftar_pintu() {
            let y_dasar = (0..4)
                .find(|&y| w.blok_di(px, y, pz).daun_pintu())
                .expect("pintu tanpa daun");
            // Berdiri 2 blok di depan fasad, mata 1,62 di atas kaki.
            let mata = vec3(px as f32 + 1.0, y_dasar as f32 + 1.62, pz as f32 + 2.0);
            if w.pintu_terdekat(mata, 2.4).is_none() {
                gagal.push((px, pz, mata));
            }
        }
        assert!(
            gagal.is_empty(),
            "{} dari {} pintu tidak terdeteksi, contoh: {:?}",
            gagal.len(),
            w.daftar_pintu().len(),
            gagal.first()
        );
        // Regresi: pintu berjarak 2,5-2,8 blok masih dalam jangkauan dan
        // HARUS terdeteksi (dulu tidak, karena loop hanya +-2 sel).
        let (px, pz) = w.daftar_pintu()[0];
        let y_dasar = (0..4)
            .find(|&y| w.blok_di(px, y, pz).daun_pintu())
            .expect("pintu tanpa daun");
        let mata = vec3(px as f32 + 1.0, y_dasar as f32 + 1.62, pz as f32 + 2.6);
        assert_eq!(
            w.pintu_terdekat(mata, 2.8),
            Some((px, y_dasar, pz)),
            "pintu 2,6 blok di depan tidak terdeteksi"
        );
        // Di luar jangkauan harus tetap None (bukan asal tembak).
        let jauh = vec3(px as f32 + 1.0, y_dasar as f32 + 1.62, pz as f32 + 9.0);
        assert_eq!(w.pintu_terdekat(jauh, 2.8), None);
    }

    #[test]
    fn pintu_bisa_dibuka_dan_ditutup_dengan_f() {
        // Keluhan pengguna: "interaksi buka tutup pintu nggak ada".
        let mut w = dunia_kecil();
        // Kolom pintu 1x2 (standar Minecraft) di bidang fasad z=3.
        for y in 0..2 {
            w.taruh(2, y, 3, Block::DoorClosed);
        }
        w.bangun_mesh();
        // Pintu lahir tertutup: kolom pintu utuh & menahan pemain.
        for y in 0..2 {
            assert_eq!(w.blok_di(2, y, 3), Block::DoorClosed);
        }
        let tengah_panel = vec3(2.5, 0.0, 3.9);
        assert!(
            w.menabrak(tengah_panel, 0.3, 1.8),
            "pintu tertutup harus menahan pemain"
        );
        // `pintu_terdekat` menemukan kolom pintu dari posisi mata pemain
        // di depan pintu (bukan hanya blok daun yang ditatap).
        let kaki = w.pintu_terdekat(vec3(2.5, 1.2, 5.0), 2.4);
        assert_eq!(kaki, Some((2, 0, 3)), "pintu terdekat tidak terdeteksi");
        assert!(!w.pintu_terbuka(2, 0, 3), "pintu harus lahir tertutup");

        // Buka lewat API yang sama dengan tombol F.
        assert!(w.toggel_pintu(2, 0, 3), "toggel pertama harus membuka");
        for y in 0..2 {
            assert_eq!(w.blok_di(2, y, 3), Block::Door, "daun y={y} belum terbuka");
        }
        assert!(
            !w.menabrak(tengah_panel, 0.3, 1.8),
            "pintu terbuka masih menahan pemain"
        );
        assert!(w.pintu_terbuka(2, 0, 3));

        // Tutup lagi: kembali menahan, dan bolak-balik tetap stabil.
        assert!(!w.toggel_pintu(2, 0, 3), "toggel kedua harus menutup");
        assert!(
            w.menabrak(tengah_panel, 0.3, 1.8),
            "pintu yang ditutup kembali harus menahan"
        );
        for _ in 0..3 {
            w.toggel_pintu(2, 0, 3);
            w.toggel_pintu(2, 0, 3);
        }
        for y in 0..2 {
            assert_eq!(w.blok_di(2, y, 3), Block::DoorClosed, "status y={y} goyah");
        }

        // Blok bukan pintu tidak bisa di-toggle (tidak mengubah apa pun).
        assert!(!w.toggel_pintu(0, 0, 0));
    }

    #[test]
    fn pintu_facing_dan_engsel_mengikuti_minecraft() {
        // Blokstate pintu: hadap (facing) menentukan sisi panel
        // tertutup (muka depan rata dengan dinding), engsel (hinge)
        // menentukan sisi strip terbuka. Semua kombinasi 4 arah x
        // 2 engsel diuji terhadap kotak collision/meshing yang sama.
        let mut w = dunia_kecil();
        w.taruh(2, 0, 3, Block::DoorClosed);
        const T: f32 = 3.0 / 16.0;
        let kasus = [
            // (hadap, engsel, kotak tertutup, kotak terbuka)
            (
                ArahPintu::Selatan,
                EngselPintu::Kiri,
                [[2.0, 3.0], [0.0, 1.0], [4.0 - T, 4.0]],
                [[2.0, 2.0 + T], [0.0, 1.0], [3.0, 4.0]],
            ),
            (
                ArahPintu::Selatan,
                EngselPintu::Kanan,
                [[2.0, 3.0], [0.0, 1.0], [4.0 - T, 4.0]],
                [[3.0 - T, 3.0], [0.0, 1.0], [3.0, 4.0]],
            ),
            (
                ArahPintu::Utara,
                EngselPintu::Kiri,
                [[2.0, 3.0], [0.0, 1.0], [3.0, 3.0 + T]],
                [[3.0 - T, 3.0], [0.0, 1.0], [3.0, 4.0]],
            ),
            (
                ArahPintu::Utara,
                EngselPintu::Kanan,
                [[2.0, 3.0], [0.0, 1.0], [3.0, 3.0 + T]],
                [[2.0, 2.0 + T], [0.0, 1.0], [3.0, 4.0]],
            ),
            (
                ArahPintu::Timur,
                EngselPintu::Kiri,
                [[3.0 - T, 3.0], [0.0, 1.0], [3.0, 4.0]],
                [[2.0, 3.0], [0.0, 1.0], [4.0 - T, 4.0]],
            ),
            (
                ArahPintu::Timur,
                EngselPintu::Kanan,
                [[3.0 - T, 3.0], [0.0, 1.0], [3.0, 4.0]],
                [[2.0, 3.0], [0.0, 1.0], [3.0, 3.0 + T]],
            ),
            (
                ArahPintu::Barat,
                EngselPintu::Kiri,
                [[2.0, 2.0 + T], [0.0, 1.0], [3.0, 4.0]],
                [[2.0, 3.0], [0.0, 1.0], [3.0, 3.0 + T]],
            ),
            (
                ArahPintu::Barat,
                EngselPintu::Kanan,
                [[2.0, 2.0 + T], [0.0, 1.0], [3.0, 4.0]],
                [[2.0, 3.0], [0.0, 1.0], [4.0 - T, 4.0]],
            ),
        ];
        for (hadap, engsel, tertutup, terbuka) in kasus {
            w.set_state_pintu(2, 0, 3, StatePintu { hadap, engsel });
            let tutup = w.kotak_daun_pintu(2, 0, 3, false);
            let buka = w.kotak_daun_pintu(2, 0, 3, true);
            assert_eq!(tutup, tertutup, "tertutup {hadap:?}/{engsel:?}: {tutup:?}");
            assert_eq!(buka, terbuka, "terbuka {hadap:?}/{engsel:?}: {buka:?}");
            // Panel tertutup menghalangi titik di dalamnya, strip
            // terbuka tidak menutup tengah ambang.
            let pusat = match hadap {
                ArahPintu::Selatan => vec3(2.5, 0.0, 3.9),
                ArahPintu::Utara => vec3(2.5, 0.0, 3.1),
                ArahPintu::Timur => vec3(2.9, 0.0, 3.5),
                ArahPintu::Barat => vec3(2.1, 0.0, 3.5),
            };
            assert!(
                w.menabrak(pusat, 0.1, 1.8),
                "tertutup {hadap:?}/{engsel:?} tidak menahan di {pusat:?}"
            );
        }
        // Setelah dibuka, tengah kolom bebas lewat (strip hanya di
        // tepi engsel) — pakai state Selatan/Kiri sebagai contoh.
        w.set_state_pintu(
            2,
            0,
            3,
            StatePintu {
                hadap: ArahPintu::Selatan,
                engsel: EngselPintu::Kiri,
            },
        );
        w.taruh(2, 0, 3, Block::Door);
        assert!(
            !w.menabrak(vec3(2.5, 0.0, 3.5), 0.1, 1.8),
            "tengah ambang terbuka tidak boleh tertahan strip"
        );
        assert!(
            w.menabrak(vec3(2.1, 0.0, 3.5), 0.1, 1.8),
            "strip tepi engsel barat harus menahan"
        );
    }

    #[test]
    fn pemain_tertahan_pintu_tertutup_lalu_lewat_setelah_dibuka() {
        // Keluhan pengguna: pintu tidak bisa dibuka/ditutup, sehingga
        // jalur masuk bangunan terasa mati. Tes ini memakai fisika
        // gerak yang sama dengan gameplay, bukan hanya `menabrak`.
        let mut w = VoxelWorld::kosong_dengan_atlas(12, 8, 12, ivec3(0, 0, 0), false);
        // Lantai rata supaya step-assist tidak mengangkat pemain.
        for z in 0..12 {
            for x in 0..12 {
                w.taruh(x, 0, z, Block::Stone);
            }
        }
        // Dinding fasad di z=6 dengan bukaan 1 kolom x 2 tinggi
        // (standar Minecraft), pintu tertutup.
        for x in 0..12 {
            for y in 1..5 {
                w.taruh(x, y, 6, Block::Stone);
            }
        }
        for y in 1..3 {
            w.taruh(5, y, 6, Block::DoorClosed);
        }
        w.bangun_mesh();

        // Berjalan dari luar (+z) menuju pintu tertutup.
        let mut kaki = vec3(5.5, 1.0, 9.5);
        for _ in 0..120 {
            kaki = w.gerak_dengan_collision(kaki, vec3(0.0, 0.0, -0.1), 0.3, 1.8, true);
        }
        assert!(kaki.z > 7.0, "pemain menembus pintu tertutup, z={}", kaki.z);

        // Buka pintu lalu ulangi jalan yang sama: harus tembus ke dalam.
        assert!(w.toggel_pintu(5, 1, 6));
        let mut kaki = vec3(5.5, 1.0, 9.5);
        for _ in 0..120 {
            kaki = w.gerak_dengan_collision(kaki, vec3(0.0, 0.0, -0.1), 0.3, 1.8, true);
        }
        assert!(
            kaki.z < 5.5,
            "pintu terbuka tapi pemain tetap tertahan: z={}",
            kaki.z
        );
    }
    #[test]
    fn terrain_deterministik_dan_ada_air() {
        assert_eq!(tinggi_tanah(30, -20), tinggi_tanah(30, -20));
        // Kanal kota + sungai besar lebih rendah dari plaza.
        assert!(tinggi_tanah(0, 24) < tinggi_tanah(0, 0));
        assert!(tinggi_tanah(0, 84) <= -4);
        assert_eq!(tinggi_tanah(0, 8), 0);
        // Pad distrik & jalan rata y=0, gunung tepi jauh lebih tinggi.
        for (x, z) in [
            (-56, 5),
            (48, -36),
            (72, 40),
            (-52, 40),
            (64, -64),
            (-64, -64),
            (88, 5),
            (0, 68),
            (0, 106),
            (-64, 106),
            (64, 106),
        ] {
            assert_eq!(tinggi_tanah(x, z), 0, "pad/jalan ({x},{z}) harus rata");
        }
        assert!(tinggi_tanah(24, -122) >= 14, "punggungan utara");
        assert!(tinggi_tanah(-122, -40) >= 10, "punggungan barat");
        assert!(tinggi_tanah(122, -40) >= 8, "punggungan timur");
    }

    #[test]
    fn collision_blok_padat() {
        let mut w = dunia_kecil();
        w.taruh(2, 0, 2, Block::Stone);
        assert!(w.menabrak(vec3(2.5, 0.0, 2.5), 0.35, 1.8));
        assert!(!w.menabrak(vec3(2.5, 1.0, 2.5), 0.35, 1.8));
        assert_eq!(w.tinggi_permukaan(2.5, 2.5), 1.0);
    }

    #[test]
    fn dunia_plaza_besar_dan_berchunk() {
        let mulai = std::time::Instant::now();
        let w = VoxelWorld::plaza_dengan_atlas(false);
        println!(
            "plaza 512: generasi+mesh awal {:?}, {} / {} chunk termesh, {} muka, {} bangunan, {} distrik",
            mulai.elapsed(),
            w.jumlah_chunk_termesh(),
            w.jumlah_chunk_total(),
            w.jumlah_muka,
            w.jumlah_bangunan,
            VoxelWorld::jumlah_distrik()
        );
        // Ukuran dunia Milestone 12: 512x512.
        assert_eq!(UKURAN_DUNIA, 512);
        assert_eq!(w.ukuran(), (UKURAN_DUNIA, TINGGI_DUNIA, UKURAN_DUNIA));
        assert_eq!(w.jumlah_chunk_total(), CHUNK_TOTAL_DUNIA);
        assert!(VoxelWorld::jumlah_distrik() >= 28);
        assert!(w.jumlah_bangunan >= 140, "bangunan: {}", w.jumlah_bangunan);
        // Pintu/interior: mayoritas bangunan bisa dimasuki.
        assert!(w.jumlah_pintu >= 100, "pintu: {}", w.jumlah_pintu);
        assert_eq!(w.jumlah_interior, w.jumlah_pintu);
        assert_eq!(w.daftar_pintu().len(), w.jumlah_pintu);
        println!(
            "M12: {} bangunan, {} berpintu+interior, {} distrik",
            w.jumlah_bangunan,
            w.jumlah_pintu,
            VoxelWorld::jumlah_distrik()
        );
        // Streaming: awal hanya sekitar spawn, bukan semua 256 chunk.
        assert!(w.jumlah_chunk_termesh() >= 20);
        assert!(w.jumlah_chunk_termesh() < w.jumlah_chunk_total());
        assert!(w.chunks.contains_key(&(0, 0)), "chunk spawn termesh");
        assert!(w.chunks.contains_key(&(-1, 0)), "chunk barat spawn termesh");
        assert!(w.jumlah_muka > 20_000);
        // Kanal + sungai besar berisi air, bangunan lama tetap.
        assert_eq!(w.blok_di(0, -2, 24), Block::Water);
        assert_eq!(
            w.blok_di(20, -3, sungai_besar_z(20).round() as i32),
            Block::Water
        );
        assert!(w.blok_di(-10, 6, -10) == Block::Roof);
        // Semua distrik di dalam batas area main 512.
        for d in DISTRIK {
            assert!(
                d.pusat.x.abs() <= BATAS_AREA_MAIN && d.pusat.z.abs() <= BATAS_AREA_MAIN,
                "{}",
                d.nama
            );
        }
    }

    #[test]
    fn jarak_render_menambah_chunk_dan_fondasi_utuh() {
        let mut w = VoxelWorld::plaza_dengan_atlas(false);
        // Grid chunk dalam radius membesar dengan jarak render.
        let dekat = w.chunk_dalam_radius(TITIK_SPAWN, 30.0);
        let sedang = w.chunk_dalam_radius(TITIK_SPAWN, 50.0);
        let jauh = w.chunk_dalam_radius(TITIK_SPAWN, 96.0);
        assert!(dekat > 0 && dekat < sedang && sedang < jauh);
        // Setelah siapkan_area, chunk terlihat = chunk dalam radius.
        w.siapkan_area(TITIK_SPAWN, 50.0);
        assert_eq!(w.chunk_terlihat(TITIK_SPAWN, 50.0), sedang);
        // Fondasi Galeri Bisnis lama + bank baru penuh, bukan slab.
        for y in -5..=-2 {
            assert_eq!(w.blok_di(11, y, 5), Block::StoneBrick);
            assert_eq!(w.blok_di(44, y, -46), Block::StoneBrick);
            assert_eq!(w.blok_di(-72, y, -16), Block::StoneBrick);
            assert_eq!(w.blok_di(79, y, 33), Block::StoneBrick);
        }
        // Permukaan jembatan kanal lama/baru + sungai besar bisa dilalui.
        for (x, z) in [(0, 24), (-32, 24), (32, 24), (0, 84), (-64, 84), (64, 88)] {
            assert_eq!(w.blok_di(x, 0, z), Block::Planks, "jembatan ({x},{z})");
            assert_eq!(w.tinggi_permukaan(x as f32 + 0.5, z as f32 + 0.5), 1.0);
        }
        // Salju di puncak gunung utara.
        let h = tinggi_tanah(-56, -112);
        assert!(h >= 18, "puncak utara h={h}");
        assert_eq!(w.blok_di(-56, h - 1, -112), Block::Snow);
    }

    #[test]
    fn streaming_bertahap_dan_fast_travel() {
        let mut w = VoxelWorld::plaza_dengan_atlas(false);
        let awal = w.jumlah_chunk_termesh();
        // Bertahap: satu panggilan hanya memesh budget chunk.
        let titik_jauh = vec3(-64.0, 0.0, 106.0); // pertanian
        let baru = w.bangun_bertahap(titik_jauh, 50.0, MAKS_MESH_PER_FRAME);
        assert!(baru <= MAKS_MESH_PER_FRAME);
        // Fast travel: siapkan_area memesh area tujuan sinkron,
        // cache tetap di bawah batas (evict chunk spawn yang jauh).
        let disiapkan = w.siapkan_area(titik_jauh, 50.0);
        assert!(disiapkan > 0);
        assert!(w.chunks.contains_key(&(-4, 6)), "chunk pertanian termesh");
        assert_eq!(
            w.chunk_terlihat(titik_jauh, 50.0),
            w.chunk_dalam_radius(titik_jauh, 50.0)
        );
        assert!(w.jumlah_chunk_termesh() <= MAKS_CACHE_CHUNK);
        println!(
            "streaming: awal {awal} chunk, setelah fast travel {} chunk, {} muka",
            w.jumlah_chunk_termesh(),
            w.jumlah_muka
        );
        // Distrik datar punya blok padat/fondasi di sekitar pusatnya.
        for d in DISTRIK.iter().filter(|d| d.pusat.y == 0.0) {
            let (cx, cz) = (d.pusat.x as i32, d.pusat.z as i32);
            let mut padat = 0usize;
            for z in cz - 14..=cz + 14 {
                for x in cx - 14..=cx + 14 {
                    for y in 0..7 {
                        if w.blok_di(x, y, z).solid() {
                            padat += 1;
                        }
                    }
                }
            }
            assert!(padat > 100, "distrik {} terlalu kosong: {padat}", d.nama);
            // Titik tiba distrik datar: permukaan path 15/16 =
            // -0,0625 atau lantai penuh 0,0, tidak pernah melayang.
            let permukaan = w.tinggi_permukaan(d.pusat.x + 0.5, d.pusat.z + 0.5);
            assert!(
                permukaan == 0.0 || permukaan == -0.0625,
                "pusat {} permukaan {permukaan}",
                d.nama
            );
        }
    }

    #[test]
    fn posisi_rumput_sama_dengan_offset_minecraft() {
        // Offset short_grass: X/Z dalam ±0,25, Y hanya turun
        // 0..0,2, dan deterministik dari kolom X/Z (Y dipaksa 0).
        for x in -64..64 {
            for z in -64..64 {
                let offset = VoxelWorld::offset_tanaman_minecraft(x, z, 0.2);
                assert!((-0.25..=0.25).contains(&offset.x), "x={x} z={z} {offset:?}");
                assert!((-0.2..=0.0).contains(&offset.y), "x={x} z={z} {offset:?}");
                assert!((-0.25..=0.25).contains(&offset.z), "x={x} z={z} {offset:?}");
                assert_eq!(offset, VoxelWorld::offset_tanaman_minecraft(x, z, 0.2));
            }
        }

        // Geometri model cross: bidang diagonal masuk 0,05 dari
        // sudut blok (lebar proyeksi 0,9), tinggi tetap 1 blok, dan
        // seluruhnya digeser offset kolom yang sama.
        let mut w = dunia_kecil();
        w.taruh(2, 1, 3, Block::Plant);
        w.bangun_mesh();
        let offset = VoxelWorld::offset_tanaman_minecraft(2, 3, 0.2);
        let posisi: Vec<Vec3> = w
            .chunks
            .values()
            .flat_map(|chunk| chunk.opak.iter())
            .flat_map(|mesh| mesh.vertices.iter())
            .filter(|v| v.normal.w == 3.0)
            .map(|v| v.position)
            .collect();
        assert_eq!(posisi.len(), 16, "2 bidang x 2 sisi x 4 vertex");
        let min = posisi
            .iter()
            .fold(Vec3::splat(f32::INFINITY), |a, p| a.min(*p));
        let maks = posisi
            .iter()
            .fold(Vec3::splat(f32::NEG_INFINITY), |a, p| a.max(*p));
        let harap_min = vec3(2.05 + offset.x, 1.0 + offset.y, 3.05 + offset.z);
        let harap_maks = vec3(2.95 + offset.x, 2.0 + offset.y, 3.95 + offset.z);
        assert!(
            (min - harap_min).length() < 0.0001,
            "{min:?} != {harap_min:?}"
        );
        assert!(
            (maks - harap_maks).length() < 0.0001,
            "{maks:?} != {harap_maks:?}"
        );
        // Shader: goyangan tanaman berbobot V lokal agar pangkal diam;
        // cutout alpha-test tetap aktif untuk jenis tanaman.
        assert!(SHADER_VERTEX.contains("fract(texcoord.y * 10.5)"));
        assert!(SHADER_METAL.contains("fract(v.texcoord.y * 10.5)"));
        // Grid air harus memakai tinggi atlas total (336/32 = 10.5),
        // bukan jumlah baris blok semata, sejak region font ditambahkan.
        assert!(SHADER_FRAGMENT.contains("vec2(8.0, 10.5)"));
        assert!(SHADER_METAL.contains("float2(8.0, 10.5)"));
        assert_eq!(TINGGI_ATLAS_PX as f32 / TILE_PX as f32, 10.5);
        assert!(SHADER_FRAGMENT.contains("tex.a < 0.5 && !daun_jauh"));
        // Daun tidak ikut sway (hanya tanaman jenis 3) dan UV
        // mediump agar atlas tidak bleeding/jitter di jauh.
        assert!(SHADER_VERTEX.contains("normal.w > 2.5 && normal.w < 3.5"));
        assert!(!SHADER_VERTEX.contains("lowp"));
    }

    #[test]
    fn model_pagar_tiang_rel_koneksi_dan_collision_minecraft() {
        let mut w = dunia_kecil();
        w.taruh(2, 1, 2, Block::Fence);
        // Sendiri: hanya tiang 6..10/16, bukan kubus penuh.
        let sendiri = w.kotak_pagar(2, 1, 2);
        assert_eq!(sendiri.len(), 1);
        assert_eq!(sendiri[0][0], [2.375, 2.625]);
        assert_eq!(sendiri[0][2], [2.375, 2.625]);
        // Tetangga pagar timur + blok solid utara: tiang + 2 rel x2 arah.
        w.taruh(3, 1, 2, Block::Fence);
        w.taruh(2, 1, 1, Block::Stone);
        let terhubung = w.kotak_pagar(2, 1, 2);
        assert_eq!(terhubung.len(), 5);
        assert!(
            terhubung.iter().any(|k| k[0][1] == 3.0),
            "rel timur ke tepi blok"
        );
        assert!(
            terhubung.iter().any(|k| k[2][0] == 2.0),
            "rel utara ke tepi blok"
        );
        // Collision: celah sudut bebas, tiang/lengan menahan, dan
        // tinggi efektif 1,5 (kaki 1,2 di atas sel pagar tetap kena).
        assert!(!w.menabrak(vec3(2.15, 1.0, 2.15), 0.1, 1.8));
        assert!(w.menabrak(vec3(2.5, 1.0, 2.5), 0.1, 1.8));
        assert!(w.menabrak(vec3(2.85, 1.0, 2.5), 0.1, 1.8), "lengan timur");
        assert!(
            w.menabrak(vec3(2.5, 2.2, 2.5), 0.1, 1.8),
            "tinggi pagar 1,5"
        );
        assert!(!w.menabrak(vec3(2.5, 2.51, 2.5), 0.1, 1.8));
        assert_eq!(w.tinggi_permukaan(2.5, 2.5), 2.5);
    }

    #[test]
    fn path_15_per_16_dan_karpet_1_per_16_minecraft() {
        let mut w = VoxelWorld::kosong_dengan_atlas(12, 8, 12, ivec3(0, -2, 0), false);
        // Path di sel lantai y=-1: permukaan -1/16, bukan 0.
        w.taruh(2, -1, 2, Block::Path);
        // Karpet lapisan 1/16 di atas lantai penuh y=-1 (sel y=0).
        w.taruh(4, -1, 2, Block::Planks);
        w.taruh(4, 0, 2, Block::CarpetRed);
        assert_eq!(w.tinggi_permukaan(2.5, 2.5), -0.0625);
        assert_eq!(w.tinggi_permukaan(4.5, 2.5), 0.0625);
        assert_eq!(w.permukaan_bawah(2.5, 2.5, 0.5), -0.0625);
        assert_eq!(w.permukaan_bawah(4.5, 2.5, 0.5), 0.0625);
        // Kaki tepat di permukaan tidak menabrak; kaki tenggelam kena.
        assert!(!w.menabrak(vec3(2.5, -0.0625, 2.5), 0.3, 1.8));
        assert!(w.menabrak(vec3(2.5, -0.5, 2.5), 0.3, 1.8));
        assert!(!w.menabrak(vec3(4.5, 0.0625, 2.5), 0.3, 1.8));
        assert!(w.menabrak(vec3(4.5, 0.0, 2.5), 0.3, 1.8));
        // Geometri mesh: puncak path -0,0625, puncak karpet 0,0625.
        w.bangun_mesh();
        let puncak = |x_min: f32, x_maks: f32| {
            w.chunks
                .values()
                .flat_map(|c| c.opak.iter())
                .flat_map(|m| m.vertices.iter())
                .filter(|v| v.position.x >= x_min && v.position.x <= x_maks)
                .map(|v| v.position.y)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        assert_eq!(puncak(2.0, 3.0), -0.0625);
        assert_eq!(puncak(4.0, 5.0), 0.0625);
        // Step-assist dari path naik ke karpet menempel di 0,0625.
        for x in 0..8 {
            w.taruh(x, -1, 5, Block::Path);
        }
        w.taruh(4, 0, 5, Block::CarpetTeal);
        let hasil =
            w.gerak_dengan_collision(vec3(3.5, -0.0625, 5.5), vec3(0.6, 0.0, 0.0), 0.3, 1.8, true);
        assert_eq!(hasil.y, 0.0625, "naik karpet: {hasil:?}");
        assert!(hasil.x > 3.9, "maju ke karpet: {hasil:?}");
    }

    #[test]
    fn pintu_tile_atas_bawah_dan_uv_tidak_squeeze() {
        let mut w = dunia_kecil();
        for y in 1..=3 {
            w.taruh(2, y, 3, Block::DoorClosed);
        }
        w.bangun_mesh();
        let vertex: Vec<&Vertex> = w
            .chunks
            .values()
            .flat_map(|c| c.opak.iter())
            .flat_map(|m| m.vertices.iter())
            .collect();
        // Muka depan (z = 4) segmen bawah/tengah memakai tile 44,
        // segmen atas tile 64.
        let (u44, v44, _, _) = uv_tile(44);
        let (u64, v64, _, _) = uv_tile(64);
        let ada = |y: f32, u: f32, v: f32| {
            vertex.iter().any(|vt| {
                (vt.position.z - 4.0).abs() < 0.001
                    && (vt.position.y - y).abs() < 0.001
                    && (vt.uv.x - u).abs() < 0.001
                    && vt.uv.y >= v - 0.001
            })
        };
        assert!(ada(1.0, u44, v44), "segmen bawah tile 44");
        assert!(ada(3.0, u64, v64), "segmen atas tile 64");
        // UV muka samping panel (lebar 3/16) hanya sub-rect tile,
        // bukan tile penuh yang ter-squeeze: rentang u < 1/8 tile.
        let (tu0, _, tu1, _) = uv_tile(44);
        let u_samping: Vec<f32> = vertex
            .iter()
            .filter(|vt| vt.normal.x.abs() > 0.5 && vt.position.y < 2.0)
            .map(|vt| vt.uv.x)
            .collect();
        assert!(!u_samping.is_empty());
        let rentang = u_samping.iter().fold(f32::NEG_INFINITY, |a, b| a.max(*b))
            - u_samping.iter().fold(f32::INFINITY, |a, b| a.min(*b));
        assert!(
            rentang < (tu1 - tu0) / 4.0,
            "UV samping squeeze: rentang {rentang}"
        );
        // Fallback orisinal atas/bawah berbeda dan bukan magenta.
        assert_ne!(piksel_tile(44, 26, 18), piksel_tile(64, 26, 18));
        assert_ne!(piksel_tile(64, 16, 16), [255, 0, 255, 255]);
    }

    #[test]
    fn pagar_menyambung_ke_sisi_solid_bukan_hanya_opak() {
        let mut w = dunia_kecil();
        w.taruh(2, 1, 2, Block::Fence);
        w.taruh(3, 1, 2, Block::Glass); // kubus penuh: menyambung
        w.taruh(2, 1, 3, Block::Stone); // kubus opak: menyambung
        w.taruh(1, 1, 2, Block::Path); // 15/16: tidak menyambung
        w.taruh(2, 1, 1, Block::AwningRed); // slab: tidak menyambung
                                            // Tiang + rel timur (kaca) + rel selatan (batu) = 5 kotak.
        assert_eq!(w.kotak_pagar(2, 1, 2).len(), 5);
    }

    #[test]
    fn atap_tepi_jadi_tangga_minecraft() {
        let mut w = dunia_kecil();
        // Cincin atap 3x3 lapis bawah + 1 blok lapis atas di tengah.
        for x in 1..=3 {
            for z in 1..=3 {
                w.taruh(x, 2, z, Block::Roof);
            }
        }
        w.taruh(2, 3, 2, Block::Roof);
        // Tepi selatan (2,2,3): slab bawah + anak tangga sisi utara.
        let kotak = w.kotak_tangga_atap(2, 2, 3).expect("tepi atap tangga");
        assert_eq!(kotak.len(), 2);
        assert_eq!(kotak[0][1], [2.0, 2.5]);
        assert_eq!(kotak[1][1], [2.5, 3.0]);
        assert_eq!(kotak[1][2], [3.0, 3.5], "anak tangga sisi dalam");
        // Sudut (1,2,3): anak tangga hanya kuadran dalam.
        let sudut = w.kotak_tangga_atap(1, 2, 3).expect("sudut atap tangga");
        assert_eq!(sudut[1][0], [1.5, 2.0]);
        assert_eq!(sudut[1][2], [3.0, 3.5]);
        // Tengah lapis bawah & ridge tetap kubus penuh.
        assert!(w.kotak_tangga_atap(2, 2, 2).is_none());
        assert!(w.kotak_tangga_atap(2, 3, 2).is_none());
        // Collision: takik luar bebas di atas slab, anak tangga menahan.
        assert!(!w.menabrak(vec3(2.5, 2.5, 3.8), 0.1, 0.4));
        assert!(w.menabrak(vec3(2.5, 2.5, 3.2), 0.1, 0.4));
        assert!(!Block::Roof.opaque() && Block::Roof.menghalangi_ao());
    }

    #[test]
    fn model_papan_awning_dan_daun_fancy() {
        let mut w = dunia_kecil();
        w.taruh(2, 1, 2, Block::Sign);
        w.taruh(4, 1, 2, Block::AwningRed);
        assert!(!Block::Sign.solid() && !Block::Sign.opaque());
        assert!(
            !w.menabrak(vec3(2.5, 1.0, 2.5), 0.3, 1.8),
            "papan tanpa collision"
        );
        assert!(
            !w.menabrak(vec3(4.5, 0.0, 2.5), 0.3, 0.4),
            "di bawah slab awning bebas"
        );
        assert!(
            w.menabrak(vec3(4.5, 1.0, 2.5), 0.3, 1.8),
            "slab awning menahan"
        );
        // Daun fancy: dua daun bersebelahan menggambar muka internal
        // (12 muka), bukan 10 seperti culling fast/opaque lama.
        let mut daun = dunia_kecil();
        daun.taruh(2, 2, 2, Block::Leaves);
        daun.taruh(3, 2, 2, Block::Leaves);
        daun.bangun_mesh();
        assert_eq!(daun.jumlah_muka, 12);
        assert!(!Block::Leaves.opaque() && Block::Leaves.menghalangi_ao());
        // Kaca blok = cutout bucket opak jenis shader 4, bukan
        // translusen; dua kaca bersebelahan 10 muka (internal cull).
        let mut kaca = dunia_kecil();
        kaca.taruh(2, 2, 2, Block::Glass);
        kaca.taruh(3, 2, 2, Block::Glass);
        kaca.bangun_mesh();
        assert_eq!(kaca.jumlah_muka, 10);
        let chunk = kaca.chunks.values().next().expect("chunk kaca");
        assert!(chunk.tembus.is_empty() && chunk.air.is_empty());
        assert!(chunk
            .opak
            .iter()
            .flat_map(|m| &m.vertices)
            .all(|v| (v.normal.w - 4.0).abs() < 0.01));
        // Pintu terbuka tetap punya collision panel (Minecraft):
        // panel menekuk ke sel interior z-1 di tepi kolom.
        let mut pintu = dunia_kecil();
        pintu.taruh(2, 1, 3, Block::Door);
        pintu.taruh(3, 1, 3, Block::Door);
        assert!(
            pintu.menabrak(vec3(2.1, 1.0, 3.5), 0.3, 1.8),
            "panel pintu terbuka menahan"
        );
        assert!(
            !pintu.menabrak(vec3(2.5, 1.0, 3.5), 0.3, 1.8),
            "bukaan pintu bebas dilewati"
        );
    }

    #[test]
    fn indeks_mesh_chunk_tidak_membungkus_u16() {
        // >65.535 vertex dalam satu bucket chunk: indeks buffer u32,
        // pecah_mesh menurunkan ke u16 lokal tanpa wrap.
        let w = dunia_kecil();
        let jumlah_muka = 20_000usize;
        let vertices: Vec<Vertex> = (0..jumlah_muka * 4)
            .map(|i| Vertex {
                position: vec3(i as f32, 0.0, 0.0),
                uv: vec2(0.0, 0.0),
                color: [255, 255, 255, 255],
                normal: vec4(0.0, 1.0, 0.0, 0.0),
            })
            .collect();
        let indices: Vec<u32> = (0..jumlah_muka)
            .flat_map(|m| {
                let d = (m * 4) as u32;
                [d, d + 1, d + 2, d, d + 2, d + 3]
            })
            .collect();
        let sub = w.pecah_mesh(vertices, indices);
        assert!(sub.len() > 1);
        for mesh in &sub {
            assert!(mesh.vertices.len() <= 8000);
            assert!(mesh
                .indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len()));
        }
        assert_eq!(
            sub.iter().map(|m| m.vertices.len()).sum::<usize>(),
            jumlah_muka * 4
        );
    }

    #[test]
    fn mesh_tanaman_dan_semua_indeks_valid() {
        let mut w = dunia_kecil();
        w.taruh(2, 1, 2, Block::Plant);
        w.taruh(3, 1, 2, Block::Plant);
        w.taruh(4, 1, 2, Block::Stone);
        w.bangun_mesh();
        let mut muka_cutout = 0usize;
        for chunk in w.chunks.values() {
            for mesh in chunk
                .opak
                .iter()
                .chain(chunk.tembus.iter())
                .chain(chunk.air.iter())
            {
                assert_eq!(mesh.vertices.len() % 4, 0);
                assert_eq!(mesh.indices.len() % 6, 0);
                assert!(mesh
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < mesh.vertices.len()));
            }
            // Tanaman silang = cutout di bucket opak, jenis shader 3.
            muka_cutout += chunk
                .opak
                .iter()
                .flat_map(|m| m.vertices.iter())
                .filter(|v| v.normal.w == 3.0)
                .count()
                / 4;
            assert!(chunk.tembus.is_empty() && chunk.air.is_empty());
        }
        assert!(muka_cutout >= 8, "tanaman silang harus masuk bucket cutout");
        // Dunia plaza penuh juga tidak boleh punya indeks liar.
        let plaza = VoxelWorld::plaza_dengan_atlas(false);
        for chunk in plaza.chunks.values() {
            for mesh in chunk
                .opak
                .iter()
                .chain(chunk.tembus.iter())
                .chain(chunk.air.iter())
            {
                assert!(mesh
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < mesh.vertices.len()));
            }
        }
    }

    #[test]
    fn dekorasi_pasar_pohon_dan_atlas_m9() {
        let w = VoxelWorld::plaza_dengan_atlas(false);
        // Lapak pasar selatan: awning + papan tanda + peti/tong.
        assert_eq!(w.blok_di(-6, 3, 14), Block::AwningRed);
        assert_eq!(w.blok_di(6, 3, 15), Block::AwningTeal);
        assert_eq!(w.blok_di(-2, 2, -8), Block::Sign);
        // Pagar sungai + rel jembatan bukan blok penuh.
        assert_eq!(w.blok_di(-6, 0, 20), Block::Fence);
        assert_eq!(w.blok_di(-2, 1, 24), Block::Fence);
        // Fasad: alas bata batu + trim + jendela galeri.
        assert_eq!(w.blok_di(9, 0, 9), Block::StoneBrick);
        assert_eq!(w.blok_di(9, 3, 9), Block::TrimWood);
        // Atlas 64 tile: varian & tile baru terdefinisi (bukan magenta).
        for tile in [31, 32, 39, 40, 44, 45, 48, 52, 53, 59, 63] {
            assert_ne!(piksel_tile(tile, 16, 16), [255, 0, 255, 255], "tile {tile}");
        }
        assert_eq!(JUMLAH_TILE_ATLAS, 72);
        // Pagar transparan sebagian, semak silang tidak padat.
        assert!(!Block::Fence.opaque() && Block::Fence.solid());
        assert!(Block::Bush.cross() && !Block::Bush.solid());
        // Asset pack orisinal terdekode & terpetakan (>= 50 tile).
        assert!(tiles_pack().len() >= 50);
        assert!(tiles_pack()
            .iter()
            .all(|(_, rgba)| rgba.len() == TILE_PX * TILE_PX * 4));
    }

    /// Simulasi jalan lurus memakai gerak collision yang sama dengan
    /// pemain/NPC; kembalikan posisi akhir.
    fn jalan(w: &VoxelWorld, mut pos: Vec3, delta_total: Vec3, langkah: usize) -> Vec3 {
        // Radius 0,30 = lebar AABB pemain gameplay (0,6 blok, sama
        // seperti Minecraft); jangan dilebihkan supaya tes jalan
        // melalui pintu 1 blok (sisa ambang 13/16) identik dengan
        // yang dialami pemain sungguhan.
        for _ in 0..langkah {
            pos = w.gerak_dengan_collision(pos, delta_total / langkah as f32, 0.30, 1.8, true);
            // Gravitasi sederhana: turun ke permukaan bila melayang
            // tepat di atas tanah (step-assist naik 1 blok).
            let permukaan = w.permukaan_bawah(pos.x, pos.z, pos.y + 0.01);
            if pos.y - permukaan <= 1.05 && !w.menabrak(vec3(pos.x, permukaan, pos.z), 0.30, 1.8) {
                pos.y = permukaan;
            }
        }
        pos
    }

    #[test]
    fn font_papan_tanda_lengkap_dan_uv_valid() {
        use crate::font_teks;
        assert_eq!(font_teks::KUNCI.len(), font_teks::JUMLAH_GLYPH);
        assert_eq!(font_teks::FONT_GLYPH.len(), font_teks::JUMLAH_GLYPH);
        // Huruf A ada isinya; spasi kosong.
        let a = font_teks::KUNCI.iter().position(|&k| k == b'A').expect("A");
        assert!(font_teks::FONT_GLYPH[a].iter().any(|&b| b != 0));
        assert_eq!(font_teks::KUNCI[0], b' ');
        assert!(font_teks::FONT_GLYPH[0].iter().all(|&b| b == 0));
        // UV glif berada di region font (v >= tinggi baris blok) dan
        // selebar 5x7 texel.
        let v_font = (BARIS_ATLAS * TILE_PX) as f32 / TINGGI_ATLAS_PX as f32;
        for k in [0, a, font_teks::JUMLAH_GLYPH - 1] {
            let (u0, v0, u1, v1) = uv_glyph(k);
            assert!((0.0..=1.0).contains(&u0) && u0 < u1 && u1 <= 1.0, "u {k}");
            assert!(v0 >= v_font && v1 <= 1.0 && v0 < v1, "v {k}");
            assert!(((u1 - u0) * (TILE_PER_BARIS * TILE_PX) as f32 - 5.0).abs() < 0.01);
            assert!(((v1 - v0) * TINGGI_ATLAS_PX as f32 - 7.0).abs() < 0.01);
        }
        // UV tile blok terakhir tetap di bawah region font.
        let (_, tv0, _, tv1) = uv_tile(JUMLAH_TILE_ATLAS - 1);
        assert!(tv1 <= v_font + 0.01 && tv0 < tv1);
        // Konsistensi angka grid shader dengan tinggi atlas total.
        assert_eq!(TINGGI_ATLAS_PX, BARIS_ATLAS * TILE_PX + FONT_TINGGI_PX);
        assert_eq!(TINGGI_ATLAS_PX as f32 / TILE_PX as f32, 10.5);
    }

    #[test]
    fn raster_font_teks_hanya_mengisi_region_font() {
        let lebar = TILE_PER_BARIS * TILE_PX;
        let mut bytes = vec![0u8; lebar * TINGGI_ATLAS_PX * 4];
        raster_font_teks(&mut bytes, lebar);
        // Piksel pertama art 'A' (kolom 0x7E = bit1..6 nyala): sel A
        // di offset (1,1), baris art 1 -> piksel (gx+1, gy+1+1).
        let a = crate::font_teks::KUNCI
            .iter()
            .position(|&k| k == b'A')
            .unwrap();
        let gx = (a % FONT_KOLOM) * FONT_SEL;
        let gy = BARIS_ATLAS * TILE_PX + (a / FONT_KOLOM) * FONT_SEL;
        let idx = ((gy + 1 + 1) * lebar + gx + 1) * 4;
        assert_eq!(&bytes[idx..idx + 4], &[255, 255, 255, 255]);
        // Baris 0 art 'A' kolom 0 = '.' (bit0 mati).
        let idx0 = ((gy + 1) * lebar + gx + 1) * 4;
        assert_eq!(&bytes[idx0..idx0 + 4], &[0, 0, 0, 0]);
        // Region blok (0..288) tidak tersentuh.
        assert!(bytes[..BARIS_ATLAS * TILE_PX * lebar * 4]
            .iter()
            .all(|&b| b == 0));
        // Sisi kanan region font (px >= 16 kolom sel) kosong — dicek
        // per baris, karena byte setelah px128 baris 288 memuat kembali
        // px awal baris berikutnya (aturan run-byte tidak berlaku).
        for py in BARIS_ATLAS * TILE_PX..TINGGI_ATLAS_PX {
            let mulai = (py * lebar + FONT_KOLOM * FONT_SEL) * 4;
            let panjang = (lebar - FONT_KOLOM * FONT_SEL) * 4;
            assert!(
                bytes[mulai..mulai + panjang].iter().all(|&b| b == 0),
                "sisi kanan font baris {py} tidak bersih"
            );
        }
    }

    #[test]
    fn pecah_label_papan_tanda() {
        assert_eq!(pecah_label("Plaza Pusat"), ["PLAZA", "PUSAT"]);
        assert_eq!(pecah_label("Bank & Koperasi"), ["BANK &", "KOPERASI"]);
        assert_eq!(pecah_label("Gudang & Logistik"), ["GUDANG &", "LOGISTIK"]);
        assert_eq!(pecah_label("Sentra Kuliner"), ["SENTRA", "KULINER"]);
        assert_eq!(pecah_label("Kampus"), ["KAMPUS", ""]);
        assert_eq!(pecah_label("  kampus  "), ["KAMPUS", ""]);
        // Kata > 8 huruf: wrapping per karakter seperti tanda MC.
        assert_eq!(pecah_label("Pertanian"), ["PERTANIA", "N"]);
        assert_eq!(pecah_label("Permukiman Barat"), ["PERMUKIM", "AN BARAT"]);
        // Sisa kepanjangan: baris pertama tetap berhenti di spasi,
        // baris kedua ambil 8 karakter pertama sisa ("TEPI MAH").
        assert_eq!(pecah_label("Kampung Tepi Mahakam"), ["KAMPUNG", "TEPI MAH"]);
        // Bukan ASCII dibuang aman (tanpa panic slicing byte).
        assert_eq!(pecah_label("Kampus™"), ["KAMPUS", ""]);
    }

    #[test]
    fn teks_tanda_tergambar_dua_muka() {
        let mut w = dunia_kecil();
        w.taruh(2, 1, 2, Block::Sign);
        w.sisip_tanda(2, 1, 2, "Pasar Besar");
        w.bangun_mesh();
        let chunk = w
            .chunks
            .values()
            .find(|c| !c.opak.is_empty())
            .expect("chunk sign");
        let teks: Vec<&Vertex> = chunk
            .opak
            .iter()
            .flat_map(|m| &m.vertices)
            .filter(|v| v.normal.w == 4.0)
            .collect();
        // "PASAR" (5) + "BESAR" (5) = 10 glyph, 2 muka, 4 vertex.
        assert_eq!(teks.len(), 10 * 2 * 4, "jumlah vertex teks");
        let v_font = (BARIS_ATLAS * TILE_PX) as f32 / TINGGI_ATLAS_PX as f32;
        for v in &teks {
            assert!(v.uv.y >= v_font && v.uv.y <= 1.0, "uv {}", v.uv.y);
            assert!((0.0..=1.0).contains(&v.uv.x));
            assert_eq!(v.color, [255, 255, 255, 255]);
        }
        // Muka selatan (+z) dan utara (-z) sama-sama ada.
        assert!(teks.iter().any(|v| v.normal.z > 0.5));
        assert!(teks.iter().any(|v| v.normal.z < -0.5));
        // Tidak ada teks di dunia tanpa label.
        let mut kosong = dunia_kecil();
        kosong.taruh(2, 1, 2, Block::Sign);
        kosong.bangun_mesh();
        let c = kosong.chunks.values().find(|c| !c.opak.is_empty()).unwrap();
        assert!(!c
            .opak
            .iter()
            .flat_map(|m| &m.vertices)
            .any(|v| v.normal.w == 4.0));
    }

    #[test]
    fn jalan_bebas_dari_bangunan_terpotong() {
        // Audit "bangunan tepi jalan terpotong": material bangunan
        // (dinding/pintu/peti/tiang) yang dimakan pembersih koridor
        // jalan berarti tapak bangunan menabrak ruas jalan.
        let w = VoxelWorld::plaza_dengan_atlas(false);
        let contoh: Vec<String> = w
            .koridor_terpotong
            .iter()
            .take(60)
            .map(|&(x, y, z, b)| {
                // Sertakan kolom y-1..y+3 supaya asal-usul blok
                // (dinding, atap menjorok, apa pun) langsung terbaca
                // dari anotasi CI tanpa tebakan.
                let kolom: Vec<String> = (-1..=3)
                    .map(|dy| format!("y{}={:?}", y + dy, w.blok_di(x, y + dy, z)))
                    .collect();
                format!("({x},{y},{z}) {b:?} [{}]", kolom.join(" "))
            })
            .collect();
        let mut ringkas: std::collections::BTreeMap<String, usize> = Default::default();
        for &(_, _, _, b) in &w.koridor_terpotong {
            *ringkas.entry(format!("{b:?}")).or_default() += 1;
        }
        assert!(
            w.koridor_terpotong.is_empty(),
            "{} blok material bangunan terpotong koridor jalan; per blok: {ringkas:?}; contoh: {contoh:?}",
            w.koridor_terpotong.len()
        );
    }

    #[test]
    fn collision_celah_sempit_pintu_dan_sliding() {
        // Celah 1 blok di dinding: harus bisa lewat lurus.
        let mut w = VoxelWorld::kosong_dengan_atlas(16, 8, 16, ivec3(-8, -2, -8), false);
        for x in -8..8 {
            for z in -8..8 {
                w.taruh(x, -1, z, Block::Stone);
            }
        }
        for x in -8..8 {
            if x != 0 {
                for y in 0..3 {
                    w.taruh(x, y, 0, Block::Brick);
                }
            }
        }
        let akhir = jalan(&w, vec3(0.5, 0.0, 3.5), vec3(0.0, 0.0, -6.0), 60);
        assert!(akhir.z < -2.0, "celah 1 blok gagal dilewati: {akhir:?}");
        // Sliding: dorong diagonal ke dinding, sumbu bebas tetap jalan.
        let akhir2 = jalan(&w, vec3(-4.5, 0.0, 1.6), vec3(6.0, 0.0, -3.0), 60);
        assert!(akhir2.x > 0.5, "sliding dinding gagal: {akhir2:?}");
        // Posisi hasil jalan tadi dinilai dengan radius yang sama
        // dengan yang dipakai berjalan (0,30 = AABB pemain gameplay).
        assert!(!w.menabrak(akhir2, 0.30, 1.8));
        // Step-assist naik 1 blok, tidak naik 2 blok.
        w.taruh(3, 0, 4, Block::Stone);
        let naik = jalan(&w, vec3(3.5, 0.0, 6.5), vec3(0.0, 0.0, -2.0), 30);
        assert!(naik.z < 5.0, "step 1 blok gagal: {naik:?}");
        w.taruh(5, 0, 4, Block::Stone);
        w.taruh(5, 1, 4, Block::Stone);
        let mentok = jalan(&w, vec3(5.5, 0.0, 6.5), vec3(0.0, 0.0, -3.0), 30);
        assert!(mentok.z > 4.5, "tembok 2 blok tertembus: {mentok:?}");
        // Depenetration: posisi di dalam blok dikeluarkan ke bebas.
        let bebas = w
            .posisi_bebas_terdekat(vec3(5.5, 0.0, 4.5), 0.34, 1.8)
            .expect("unstuck harus menemukan posisi bebas");
        assert!(!w.menabrak(bebas, 0.34, 1.8));
    }

    #[test]
    fn pintu_interior_dan_jalur_masuk() {
        let mut w = VoxelWorld::plaza_dengan_atlas(false);
        // Setiap bukaan pintu: 1 kolom x 2 tinggi bebas setelah
        // dibuka, jalur depan bebas dekorasi padat setinggi pemain.
        let mut terperiksa = 0usize;
        for &(px, pz) in w.daftar_pintu().to_vec().iter() {
            // Pintu lahir tertutup (perilaku v0.13.0 terbaru), lalu
            // dibuka untuk memeriksa jalur masuk.
            w.toggel_pintu(px, 0, pz);
            for dx in [px] {
                for y in 0..2 {
                    // Bukaan pintu berisi daun pintu terbuka (tidak
                    // solid) supaya terlihat dari luar; yang wajib
                    // adalah jalurnya tidak padat.
                    let blok = w.blok_di(dx, y, pz);
                    assert!(
                        !blok.solid(),
                        "bukaan pintu ({dx},{y},{pz}) terblokir: {blok:?}"
                    );
                    assert!(
                        matches!(blok, Block::Air | Block::Door),
                        "bukaan pintu ({dx},{y},{pz}) berisi {blok:?}"
                    );
                }
                for dz in 1..=2 {
                    // Kaki di permukaan sebenarnya (keset karpet
                    // 0,0625 / path -0,0625), bukan y=0 mentah.
                    let kaki_y = w.permukaan_bawah(dx as f32 + 0.5, (pz + dz) as f32 + 0.5, 0.5);
                    assert!(
                        !w.menabrak(
                            vec3(dx as f32 + 0.5, kaki_y, (pz + dz) as f32 + 0.5),
                            0.34,
                            1.8
                        ),
                        "jalur masuk pintu ({px},{pz}) terblokir di dz={dz}: y0={:?} y1={:?}",
                        w.blok_di(dx, 0, pz + dz),
                        w.blok_di(dx, 1, pz + dz)
                    );
                }
            }
            terperiksa += 1;
        }
        assert!(terperiksa >= 100);
        // Simulasi masuk Galeri Bisnis (pintu x=11, fasad z=9)
        // dari plaza ke interior: harus sampai z<8 tanpa nyangkut.
        let masuk = jalan(&w, vec3(11.5, 0.0, 13.5), vec3(0.0, 0.0, -7.0), 90);
        assert!(masuk.z < 7.5, "masuk galeri gagal: {masuk:?}");
        // Interior galeri: counter belakang + rak + lampu ada.
        assert_eq!(w.blok_di(11, 0, 2), Block::Planks);
        assert!(matches!(
            w.blok_di(11, 1, 2),
            Block::Gold | Block::Bookshelf | Block::Screen | Block::Crate | Block::Lamp
        ));
        // Masuk bangunan distrik luar Kota Satelit: petaknya digeser
        // menjauhi jalan cincin selatan, jadi pintu dicari dari
        // daftar pintu terdekat ke petak barat laut lama.
        let &(spx, spz) = w
            .daftar_pintu()
            .iter()
            .min_by_key(|&&(px, pz)| (px + 22).abs() + (pz - 178).abs())
            .expect("pintu satelit");
        let satelit = jalan(
            &w,
            vec3(spx as f32 + 0.5, 0.0, spz as f32 + 5.5),
            vec3(0.0, 0.0, -8.0),
            90,
        );
        assert!(
            satelit.z < spz as f32 - 1.0,
            "masuk satelit gagal: {satelit:?} pintu ({spx},{spz})"
        );
        // Jembatan sungai cincin luar bisa dilalui.
        for (x, z) in [(-176, 84), (176, 84), (88, 84), (-88, 84)] {
            assert_eq!(w.blok_di(x, 0, z), Block::Planks, "jembatan luar ({x},{z})");
        }
        // Pusat distrik luar rata & bebas untuk fast travel/NPC.
        for d in &DISTRIK[18..] {
            assert!(
                !w.menabrak(vec3(d.pusat.x + 0.5, 0.0, d.pusat.z + 0.5), 0.34, 1.8),
                "pusat {} terblokir",
                d.nama
            );
        }
    }

    #[test]
    fn atlas_tile_berbeda_dan_daun_berlubang() {
        assert_ne!(piksel_tile(0, 3, 3), piksel_tile(3, 3, 3));
        let ada_lubang = (0..16).any(|y| (0..16).any(|x| piksel_tile(7, x, y)[3] == 0));
        assert!(ada_lubang);
        let ada_kaca_tembus = (0..16).any(|y| (0..16).any(|x| piksel_tile(9, x, y)[3] < 100));
        assert!(ada_kaca_tembus);
    }

    #[test]
    fn tile_rumput_atas_hijau_sisi_hijau_atas_tanah_bawah() {
        // Keluhan pengguna: "rumput masih ngebug". Tile rumput harus
        // terbaca seperti Minecraft: atas hijau merata, sisi rumput
        // hijau di bagian atas lalu tanah di bawahnya, dan bawah =
        // tanah (bukan rumput).
        let (0, 2, 1) = Block::Grass.tiles() else {
            panic!("pemetaan tile rumput berubah: {:?}", Block::Grass.tiles());
        };
        for tile in [0usize, 32, 33] {
            for y in [0usize, 15] {
                let p = piksel_tile(tile, 7, y);
                assert!(
                    p[1] > p[0] && p[1] > p[2],
                    "tile rumput atas {tile} baris {y} tidak hijau: {p:?}"
                );
            }
        }
        // Sisi: baris paling atas hijau, baris paling bawah tanah cokelat.
        let atas = piksel_tile(1, 7, 0);
        let bawah = piksel_tile(1, 7, 15);
        assert!(
            atas[1] > atas[0],
            "sisi rumput bagian atas harus hijau: {atas:?}"
        );
        assert!(
            bawah[0] > bawah[1],
            "sisi rumput bagian bawah harus tanah: {bawah:?}"
        );
        // Bawah blok = tanah, bukan hijau.
        let dasar = piksel_tile(2, 7, 7);
        assert!(
            dasar[0] > dasar[1],
            "bawah blok rumput harus tanah: {dasar:?}"
        );
    }

    #[test]
    fn lompat_naik_satu_blok_dari_path_dan_tangga_bisa_dinaiki() {
        // Apex lompat Minecraft (v0 8,4, gravitasi 32) harus >1 blok
        // di semua FPS, termasuk dt clamp 0,05 (20 FPS).
        for dt in [0.05f32, 1.0 / 30.0, 1.0 / 60.0, 1.0 / 120.0] {
            let (mut y, mut vy, mut apex) = (0.0f32, 8.4f32, 0.0f32);
            for _ in 0..240 {
                let (dy, baru) = VoxelWorld::langkah_lompat(vy, dt, 32.0);
                y += dy;
                vy = baru;
                apex = apex.max(y);
                if vy < 0.0 && y <= 0.0 {
                    break;
                }
            }
            assert!(apex > 1.05 && apex < 1.5, "apex dt={dt}: {apex}");
        }
        // Simulasi maju+lompat dari permukaan path 15/16 ke atas
        // blok penuh 1 blok, urutan gerak sama dengan main loop.
        let mut w = VoxelWorld::kosong_dengan_atlas(16, 12, 16, ivec3(-8, -2, -8), false);
        for x in -8..8 {
            for z in -8..8 {
                w.taruh(x, -1, z, Block::Path);
            }
        }
        w.taruh(2, 0, 0, Block::Stone);
        w.taruh(2, 0, 3, Block::Fence);
        w.taruh(5, 0, 0, Block::TanggaPapanTimur);
        w.taruh(6, 0, 0, Block::Planks);
        for dt in [0.05f32, 1.0 / 30.0, 1.0 / 60.0] {
            let mut kaki = vec3(0.5, -1.0 / 16.0, 0.5);
            let mut vy = 8.4f32;
            let mut mendarat = false;
            let mut y_di_atas_blok = f32::MIN;
            for _ in 0..120 {
                kaki = w.gerak_dengan_collision(kaki, vec3(4.317 * dt, 0.0, 0.0), 0.3, 1.8, false);
                if (2.0..3.0).contains(&kaki.x) {
                    y_di_atas_blok = y_di_atas_blok.max(kaki.y);
                }
                let (dy, baru) = VoxelWorld::langkah_lompat(vy, dt, 32.0);
                let (calon, terhenti) = w.gerak_vertikal(kaki, dy, 0.3, 1.8);
                if terhenti {
                    if vy < 0.0 && kaki.x > 2.0 {
                        kaki = w.tempelkan_permukaan(kaki, 0.3, 1.8);
                        mendarat = true;
                        break;
                    }
                    vy = 0.0;
                } else {
                    kaki = calon;
                    vy = baru;
                }
            }
            assert!(
                kaki.x > 2.0 && y_di_atas_blok >= 1.0,
                "lompat ke blok dt={dt}: {kaki:?} y_di_atas={y_di_atas_blok} mendarat={mendarat}"
            );
            // Pagar 1,5 tidak bisa dilompati.
            let mut kaki = vec3(0.5, -1.0 / 16.0, 3.5);
            let mut vy = 8.4f32;
            for _ in 0..120 {
                kaki = w.gerak_dengan_collision(kaki, vec3(4.317 * dt, 0.0, 0.0), 0.3, 1.8, false);
                let (dy, baru) = VoxelWorld::langkah_lompat(vy, dt, 32.0);
                let (calon, terhenti) = w.gerak_vertikal(kaki, dy, 0.3, 1.8);
                if terhenti {
                    if vy < 0.0 {
                        break;
                    }
                    vy = 0.0;
                } else {
                    kaki = calon;
                    vy = baru;
                }
            }
            assert!(kaki.x < 2.4, "pagar tertembus dt={dt}: {kaki:?}");
        }
        // Step-assist dari path ke blok penuh + naik tangga ke dek.
        let naik = w.gerak_dengan_collision(
            vec3(1.5, -1.0 / 16.0, 0.5),
            vec3(0.9, 0.0, 0.0),
            0.3,
            1.8,
            true,
        );
        assert!((naik.y - 1.0).abs() < 0.02, "step dari path: {naik:?}");
        let mut kaki = vec3(4.5, -1.0 / 16.0, 0.5);
        for _ in 0..40 {
            kaki = w.gerak_dengan_collision(kaki, vec3(0.1, 0.0, 0.0), 0.3, 1.8, true);
            let permukaan = w.permukaan_bawah(kaki.x, kaki.z, kaki.y + 0.6);
            if permukaan > kaki.y {
                kaki.y = permukaan;
            }
        }
        assert!(
            kaki.x > 6.0 && (kaki.y - 1.0).abs() < 0.02,
            "naik tangga: {kaki:?}"
        );
        // Tangga akses benar-benar terpasang di dunia plaza.
        let plaza = VoxelWorld::plaza_uji();
        assert_eq!(plaza.blok_di(0, 0, 19), Block::TanggaPapanSelatan);
        assert_eq!(plaza.blok_di(0, 0, 29), Block::TanggaPapanUtara);
        assert_eq!(plaza.blok_di(0, 0, 71), Block::TanggaPapanSelatan);
    }

    #[test]
    fn koridor_jalan_bersih_dari_blok_penghalang() {
        // Regresi keluhan v0.13.2 "banyak blok di jalan": sebelum
        // perbaikan ada 2.307 blok y0..2 di koridor jalan (bangunan
        // distrik tepi, Galeri/Kios, sawah/kebun, bunga, kanopi).
        // Sesudahnya hanya dek/rel jembatan + karpet tipis yang
        // memang disengaja.
        let w = VoxelWorld::plaza_uji();
        let mut penghalang = Vec::new();
        let mut vegetasi_trotoar = 0;
        for z in -BATAS_DUNIA..BATAS_DUNIA {
            for x in -BATAS_DUNIA..BATAS_DUNIA {
                if di_jalan(x, z) {
                    for y in 0..=2 {
                        let blok = w.blok_di(x, y, z);
                        let disengaja = blok == Block::Air
                            || blok.karpet()
                            || blok.keluarga_tangga()
                            || w.sel_jembatan.contains(&(x, y, z))
                            || (inti_air(x, z)
                                && matches!(
                                    blok,
                                    Block::Planks | Block::Fence | Block::Log | Block::Lamp
                                ));
                        if !disengaja && penghalang.len() < 20 {
                            penghalang.push(format!("{blok:?} ({x},{y},{z})"));
                        }
                    }
                    // Permukaan ruas datar harus Path, bukan lantai
                    // bangunan/sawah yang menimpa jalan.
                    if !inti_air(x, z) && tinggi_tanah(x, z) == 0 {
                        assert_eq!(
                            w.blok_di(x, -1, z),
                            Block::Path,
                            "permukaan jalan ({x},{z}) tertimpa"
                        );
                    }
                } else if di_trotoar(x, z) {
                    for y in 0..=1 {
                        if matches!(
                            w.blok_di(x, y, z),
                            Block::Plant
                                | Block::FlowerRed
                                | Block::FlowerYellow
                                | Block::FlowerPurple
                                | Block::Bush
                                | Block::Rock
                                | Block::Hay
                        ) {
                            vegetasi_trotoar += 1;
                        }
                    }
                }
            }
        }
        assert!(penghalang.is_empty(), "blok di jalan: {penghalang:?}");
        assert_eq!(vegetasi_trotoar, 0, "vegetasi liar di trotoar");
        // Yang disengaja tetap ada: dek jembatan kanal + sungai,
        // air mancur & pintu Galeri di inti plaza pejalan kaki.
        assert_eq!(w.blok_di(0, 0, 24), Block::Planks, "dek jembatan kanal");
        assert_eq!(w.blok_di(0, 0, 84), Block::Planks, "dek jembatan sungai");
        assert_eq!(w.blok_di(0, 3, -2), Block::Lamp, "air mancur plaza");
        assert_eq!(w.blok_di(11, 0, 9), Block::DoorClosed, "pintu Galeri");
        // Spawn + pusat distrik (SEMUA, termasuk3 distrik gunung
        // y>0) tetap bebas dan kering untuk fast travel/NPC.
        assert!(!w.menabrak(TITIK_SPAWN, RADIUS_PEMAIN, TINGGI_PEMAIN));
        assert!(w.posisi_aman(TITIK_SPAWN), "spawn plaza harus kering");
        for d in DISTRIK.iter() {
            let titik = w.titik_spawn_aman(d.pusat, 24.0);
            assert!(
                !w.menabrak(titik, RADIUS_PEMAIN, TINGGI_PEMAIN),
                "pusat {} terblokir",
                d.nama
            );
            assert!(
                w.posisi_aman(titik),
                "pusat {} mendarat tidak kering/bebas: {titik:?}",
                d.nama
            );
            // Pendaratan harus dekat tujuan — jatuh ke fallback
            // plaza berarti pencarian gunung/distrik gagal.
            assert!(
                titik.distance(d.pusat) < 60.0,
                "pusat {} jatuh terlalu jauh: {titik:?} (pusat {:?})",
                d.nama,
                d.pusat
            );
        }
    }

    #[test]
    fn audit_semua_varian_blok_tiles_model_solid() {
        // Audit menyeluruh seluruh varian enum Block: indeks tile
        // atlas tidak pernah melewati72, model tipis (path/karpet)
        // berada dalam (0,1], dan sifat solid/collision konsisten
        // dengan peran blok (lampu/layar/batu/dekor ikut teraudit).
        use Block::*;
        let semua = [
            Air,
            Grass,
            Dirt,
            Stone,
            Sand,
            Log,
            Leaves,
            Planks,
            Glass,
            Brick,
            Roof,
            Path,
            Water,
            Cobble,
            WhiteWall,
            PurpleWall,
            TealWall,
            Gold,
            Lamp,
            CarpetRed,
            CarpetPurple,
            CarpetTeal,
            Bookshelf,
            Screen,
            Plant,
            FlowerRed,
            FlowerYellow,
            Snow,
            Gravel,
            TrimWood,
            StoneBrick,
            Crate,
            Barrel,
            Sign,
            Door,
            DoorClosed,
            AwningRed,
            AwningTeal,
            AwningPurple,
            Fence,
            Bush,
            FlowerPurple,
            Rock,
            LeavesFlower,
            LeavesDark,
            RoofTeal,
            RoofSlate,
            Terracotta,
            CreamWall,
            Hay,
            TanggaPapanUtara,
            TanggaPapanSelatan,
            TanggaPapanTimur,
            TanggaPapanBarat,
        ];
        // Varian baru di enum Block wajib masuk daftar audit ini.
        assert_eq!(
            semua.len(),
            54,
            "daftar audit tidak sinkron dengan enum Block ({} varian)",
            semua.len()
        );
        for b in semua {
            let (atas, bawah, samping) = b.tiles();
            assert!(
                atas < JUMLAH_TILE_ATLAS
                    && bawah < JUMLAH_TILE_ATLAS
                    && samping < JUMLAH_TILE_ATLAS,
                "{b:?} tile di luar atlas: atas={atas} bawah={bawah} samping={samping}"
            );
            if let Some(h) = b.tinggi_model() {
                assert!(
                    h > 0.0 && h <= 1.0,
                    "{b:?} tinggi model tipis di luar (0,1]: {h}"
                );
            }
        }
        // Konsistensi collision: yang bisa dipijak ≠ yang menembus.
        for b in [
            Air,
            Water,
            Plant,
            FlowerRed,
            FlowerYellow,
            FlowerPurple,
            Bush,
            Sign,
            Door,
        ] {
            assert!(!b.solid(), "{b:?} seharusnya tanpa collision penuh");
        }
        for b in [
            Stone, Planks, Log, Lamp, Screen, Rock, Crate, Barrel, Hay, DoorClosed, Fence,
            Terracotta, StoneBrick, TrimWood,
        ] {
            assert!(b.solid(), "{b:?} seharusnya padat");
        }
        // Blok bertipis (path15/16, karpet1/16) tetap bisa dipijak.
        for b in [Path, CarpetRed, CarpetPurple, CarpetTeal] {
            assert!(
                b.solid() && b.tinggi_model().is_some(),
                "{b:?} tipis tapi harus pijak"
            );
        }
        // Karpet selalu lapisan1/16 seperti Minecraft.
        assert_eq!(CarpetRed.tinggi_model(), Some(1.0 / 16.0));
        assert_eq!(Path.tinggi_model(), Some(15.0 / 16.0));
    }
}

#[cfg(test)]
mod uji_distrik_shared {
    use super::*;

    /// `shared/distrik.csv` adalah salinan resmi tabel DISTRIK untuk
    /// server LMS (metaverse: chat/distrik/instance). Uji ini menjaga
    /// klien dan server memakai distrik yang sama persis.
    #[test]
    fn distrik_sama_dengan_shared() {
        let csv = include_str!("../../../shared/distrik.csv");
        let baris: Vec<&str> = csv.lines().filter(|b| !b.trim().is_empty()).collect();
        assert_eq!(
            baris.len(),
            DISTRIK.len(),
            "jumlah baris CSV != jumlah DISTRIK"
        );
        for (i, baris) in baris.iter().enumerate() {
            let f: Vec<&str> = baris.split('|').collect();
            assert_eq!(f.len(), 6, "format CSV baris {i}: {baris}");
            let d = &DISTRIK[i];
            assert_eq!(f[0], d.nama, "nama distrik {i}");
            let x: f32 = f[1].parse().expect("x");
            let y: f32 = f[2].parse().expect("y");
            let z: f32 = f[3].parse().expect("z");
            assert_eq!(
                (x, y, z),
                (d.pusat.x, d.pusat.y, d.pusat.z),
                "pusat distrik {i}"
            );
            let warna: Vec<&str> = f[4].split(',').collect();
            assert_eq!(warna.len(), 3, "warna distrik {i}");
            for (j, w) in warna.iter().enumerate() {
                let w: u8 = w.parse().expect("komponen warna");
                assert_eq!(w, d.warna[j], "warna distrik {i} komponen {j}");
            }
            let radius: f32 = f[5].parse().expect("radius");
            assert_eq!(radius, d.radius, "radius distrik {i}");
        }
    }
}
