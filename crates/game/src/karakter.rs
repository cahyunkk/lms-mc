//! Renderer karakter berbasis format skin Minecraft (Milestone 11).
//!
//! Modul ini hanya menggambar tekstur skin 64x64 yang sudah
//! dinormalisasi oleh `skin_lokal` (legacy 64x32 dan HD dikonversi di
//! sana). Geometri mengikuti proporsi karakter blok: kepala 8x8x8,
//! badan 8x12x4, lengan classic 4x12x4 / slim 3x12x4, kaki 4x12x4
//! (satuan piksel skin), lengkap dengan layer overlay yang sedikit
//! lebih besar dan transparan. Avatar pemain dan NPC memakai jalur
//! yang sama; tidak ada lagi kubus polos/wajah tempelan.
//!
//! Konvensi lokal: x ke timur (kiri karakter), y ke atas, z ke depan
//! karakter. `hadap` adalah vektor arah wajah di dunia.

use macroquad::prelude::*;

/// Model lengan skin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModelKarakter {
    Classic,
    Slim,
}

impl ModelKarakter {
    pub fn lebar_lengan(self) -> f32 {
        match self {
            ModelKarakter::Classic => 4.0,
            ModelKarakter::Slim => 3.0,
        }
    }
}

/// Dt frame maksimum yang boleh masuk fisika/animasi (detik).
/// Tab/app yang kehilangan fokus berhenti mengirim frame; saat
/// kembali `get_frame_time()` bisa bernilai detik-menit. Tanpa
/// clamp, satu frame raksasa itu melompatkan fase animasi dan
/// fisika sekaligus (pose membeku aneh mirip T-pose setelah AFK).
pub const DT_MAKS_FRAME: f32 = 0.05;

/// Dt aman untuk fisika/animasi: clamp 0..=DT_MAKS_FRAME, nilai
/// tak-hingga/NaN dianggap 0 (frame dibuang, pose tidak berubah).
pub fn dt_aman(dt_mentah: f32) -> f32 {
    if dt_mentah.is_finite() {
        dt_mentah.clamp(0.0, DT_MAKS_FRAME)
    } else {
        0.0
    }
}

/// Redam eksponensial `nilai` menuju `target` dengan laju per detik;
/// dt besar (AFK) di-clamp dulu agar tidak melompat seketika.
pub fn redam_ke(nilai: f32, target: f32, laju: f32, dt: f32) -> f32 {
    let t = 1.0 - (-laju.max(0.0) * dt_aman(dt)).exp();
    nilai + (target - nilai) * t
}

/// Luruhkan fase langkah ke kelipatan PI terdekat (sin = 0, kedua
/// kaki rapat, lengan di samping badan) saat karakter berhenti/AFK,
/// supaya pose tidak membeku di tengah langkah. Fase juga dibungkus
/// ke -PI..PI agar presisi sin tidak rusak setelah sesi panjang.
pub fn fase_menuju_idle(fase: f32, dt: f32) -> f32 {
    if !fase.is_finite() {
        return 0.0;
    }
    let terbungkus =
        (fase + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let target = (terbungkus / std::f32::consts::PI).round() * std::f32::consts::PI;
    let hasil = redam_ke(terbungkus, target, 10.0, dt);
    if (hasil - target).abs() < 0.001 {
        target
    } else {
        hasil
    }
}

/// Pose/animasi satu karakter pada satu frame.
#[derive(Clone, Copy, Debug)]
pub struct PoseKarakter {
    /// Fase langkah (radian), maju sebanding jarak tempuh.
    pub fase: f32,
    /// Kecepatan relatif: 0 diam, ~0,6 jalan, 1 lari.
    pub kecepatan: f32,
    /// 0..1 campuran pose udara (lengan terangkat menyamping).
    /// Pemanggil menghaluskannya antar-frame (lihat `redam_ke`)
    /// agar lengan naik/turun bertahap, bukan menyentak ke pose
    /// udara penuh saat status tanah berkedip satu frame.
    pub udara: f32,
    /// 0..1 kekuatan pose interaksi (lengan kanan terangkat).
    pub interaksi: f32,
    /// Waktu global untuk napas idle/ayunan halus.
    pub waktu: f32,
    /// Beda fase antar-NPC agar tidak bergerak serempak.
    pub benih: f32,
    /// Y tanah untuk bayangan; None = tanpa bayangan.
    pub bayangan_y: Option<f32>,
}

impl Default for PoseKarakter {
    fn default() -> Self {
        PoseKarakter {
            fase: 0.0,
            kecepatan: 0.0,
            udara: 0.0,
            interaksi: 0.0,
            waktu: 0.0,
            benih: 0.0,
            bayangan_y: None,
        }
    }
}

/// Skala piksel skin -> blok dunia. Tinggi total 32px = 1,8 blok.
const SKALA: f32 = 1.8 / 32.0;

/// Rect UV satu muka dalam piksel skin.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RectUv {
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
}

/// Enam muka box UV standar Minecraft untuk origin (u, v) dan dimensi
/// tekstur w (lebar), h (tinggi), d (kedalaman) dalam piksel.
/// Urutan: [depan, belakang, timur(kiri karakter), barat(kanan), atas, bawah].
fn muka_uv(u: f32, v: f32, w: f32, h: f32, d: f32) -> [RectUv; 6] {
    let rect = |x: f32, y: f32, lebar: f32, tinggi: f32| RectUv {
        u0: x / 64.0,
        v0: y / 64.0,
        u1: (x + lebar) / 64.0,
        v1: (y + tinggi) / 64.0,
    };
    [
        rect(u + d, v + d, w, h),         // depan
        rect(u + d + w + d, v + d, w, h), // belakang
        rect(u + d + w, v + d, d, h),     // timur
        rect(u, v + d, d, h),             // barat
        rect(u + d, v, w, d),             // atas
        rect(u + d + w, v, w, d),         // bawah
    ]
}

/// Transformasi satu bagian tubuh: rotasi terhadap pivot (piksel).
#[derive(Clone, Copy)]
struct Transformasi {
    pivot: Vec3,
    rot_x: f32,
    rot_y: f32,
    rot_z: f32,
}

impl Transformasi {
    fn terapkan(&self, titik: Vec3) -> Vec3 {
        let mut p = titik - self.pivot;
        // Rotasi X (ayun maju/mundur).
        let (s, c) = self.rot_x.sin_cos();
        p = vec3(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
        // Rotasi Z (ayun menyamping).
        let (s, c) = self.rot_z.sin_cos();
        p = vec3(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
        // Rotasi Y (menoleh).
        let (s, c) = self.rot_y.sin_cos();
        p = vec3(p.x * c + p.z * s, p.y, -p.x * s + p.z * c);
        p + self.pivot
    }
}

struct PembangunMesh {
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
    /// Basis dunia: kiri karakter, atas, depan.
    kiri: Vec3,
    depan: Vec3,
    asal: Vec3,
    bob: f32,
}

impl PembangunMesh {
    fn ke_dunia(&self, lokal: Vec3) -> Vec3 {
        self.asal
            + self.kiri * (lokal.x * SKALA)
            + vec3(0.0, (lokal.y + self.bob) * SKALA, 0.0)
            + self.depan * (lokal.z * SKALA)
    }

    /// Tambah satu box bertekstur. `pusat`/`ukuran` dalam piksel lokal,
    /// (u, v, w, h, d) region skin-nya, `transformasi` pose bagian.
    fn kotak(
        &mut self,
        pusat: Vec3,
        ukuran: Vec3,
        uv: (f32, f32, f32, f32, f32),
        transformasi: Transformasi,
    ) {
        let (u, v, w, h, d) = uv;
        let muka = muka_uv(u, v, w, h, d);
        let min = pusat - ukuran / 2.0;
        let maks = pusat + ukuran / 2.0;
        // Sudut per muka, urutan CCW dilihat dari luar, selaras muka_uv.
        let sudut: [[Vec3; 4]; 6] = [
            // depan (z maks)
            [
                vec3(min.x, min.y, maks.z),
                vec3(maks.x, min.y, maks.z),
                vec3(maks.x, maks.y, maks.z),
                vec3(min.x, maks.y, maks.z),
            ],
            // belakang (z min), u membesar ke barat
            [
                vec3(maks.x, min.y, min.z),
                vec3(min.x, min.y, min.z),
                vec3(min.x, maks.y, min.z),
                vec3(maks.x, maks.y, min.z),
            ],
            // timur (x maks), u membesar ke belakang
            [
                vec3(maks.x, min.y, maks.z),
                vec3(maks.x, min.y, min.z),
                vec3(maks.x, maks.y, min.z),
                vec3(maks.x, maks.y, maks.z),
            ],
            // barat (x min), u membesar ke depan
            [
                vec3(min.x, min.y, min.z),
                vec3(min.x, min.y, maks.z),
                vec3(min.x, maks.y, maks.z),
                vec3(min.x, maks.y, min.z),
            ],
            // atas (y maks), v membesar ke depan
            [
                vec3(min.x, maks.y, maks.z),
                vec3(maks.x, maks.y, maks.z),
                vec3(maks.x, maks.y, min.z),
                vec3(min.x, maks.y, min.z),
            ],
            // bawah (y min)
            [
                vec3(min.x, min.y, min.z),
                vec3(maks.x, min.y, min.z),
                vec3(maks.x, min.y, maks.z),
                vec3(min.x, min.y, maks.z),
            ],
        ];
        // Shading kardinal agar bentuk terbaca tanpa lighting dinamis.
        let terang = [1.0f32, 0.80, 0.90, 0.74, 1.0, 0.62];
        for (i, empat) in sudut.iter().enumerate() {
            let r = muka[i];
            let uvs = [
                vec2(r.u0, r.v1),
                vec2(r.u1, r.v1),
                vec2(r.u1, r.v0),
                vec2(r.u0, r.v0),
            ];
            // Muka atas/bawah: v membesar ke depan, jadi pasangan
            // sudut-uv dibalik terhadap muka tegak.
            let uvs = if i >= 4 {
                [
                    vec2(r.u0, r.v1),
                    vec2(r.u1, r.v1),
                    vec2(r.u1, r.v0),
                    vec2(r.u0, r.v0),
                ]
            } else {
                uvs
            };
            let dasar = self.vertices.len() as u16;
            let b = (terang[i] * 255.0) as u8;
            for (j, titik) in empat.iter().enumerate() {
                let lokal = transformasi.terapkan(*titik);
                self.vertices.push(Vertex {
                    position: self.ke_dunia(lokal),
                    uv: uvs[j],
                    color: [b, b, b, 255],
                    normal: vec4(0.0, 1.0, 0.0, 0.0),
                });
            }
            self.indices
                .extend([dasar, dasar + 1, dasar + 2, dasar, dasar + 2, dasar + 3]);
        }
    }
}

/// Bangun mesh karakter (tanpa menggambar) — dipakai gambar + test.
fn bangun_mesh(
    model: ModelKarakter,
    posisi_kaki: Vec3,
    hadap: Vec3,
    pose: PoseKarakter,
) -> (Vec<Vertex>, Vec<u16>) {
    let depan = vec3(hadap.x, 0.0, hadap.z).normalize_or_zero();
    let depan = if depan.length_squared() < 0.01 {
        vec3(0.0, 0.0, -1.0)
    } else {
        depan
    };
    // Kiri karakter = depan diputar +90 derajat dari atas.
    let kiri = vec3(-depan.z, 0.0, depan.x);
    let aman = |v: f32| if v.is_finite() { v } else { 0.0 };
    let kecepatan = aman(pose.kecepatan).clamp(0.0, 1.4);
    let gerak = (kecepatan / 0.55).clamp(0.0, 1.0);
    let ayun = (0.18 + 0.62 * kecepatan.min(1.0)) * gerak;
    let s = aman(pose.fase).sin();
    let napas = (aman(pose.waktu) * 1.7 + aman(pose.benih)).sin();
    // Campuran pose udara yang sudah dihaluskan pemanggil; nilai
    // rusak (NaN dari dt AFK dsb.) tidak boleh merusak mesh.
    let udara = if pose.udara.is_finite() {
        pose.udara.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bob = ((aman(pose.fase).cos().abs() * 0.55 * gerak) + napas * 0.06 * (1.0 - gerak))
        * (1.0 - udara);
    let interaksi = aman(pose.interaksi).clamp(0.0, 1.0);

    let mut b = PembangunMesh {
        vertices: Vec::with_capacity(12 * 24),
        indices: Vec::with_capacity(12 * 36),
        kiri,
        depan,
        asal: posisi_kaki,
        bob,
    };

    // Badan: sedikit condong saat lari, napas saat diam.
    let condong = 0.16 * kecepatan.min(1.0) * gerak + napas * 0.012 * (1.0 - gerak);
    let t_badan = Transformasi {
        pivot: vec3(0.0, 12.0, 0.0),
        rot_x: -condong,
        rot_y: s * 0.06 * gerak,
        rot_z: 0.0,
    };
    b.kotak(
        vec3(0.0, 18.0, 0.0),
        vec3(8.0, 12.0, 4.0),
        (16.0, 16.0, 8.0, 12.0, 4.0),
        t_badan,
    );
    b.kotak(
        vec3(0.0, 18.0, 0.0),
        vec3(8.5, 12.5, 4.5),
        (16.0, 32.0, 8.0, 12.0, 4.0),
        t_badan,
    );

    // Kepala: menoleh halus mengikuti langkah/napas.
    let t_kepala = Transformasi {
        pivot: vec3(0.0, 24.0, 0.0),
        rot_x: -condong * 0.55 + napas * 0.02 * (1.0 - gerak),
        rot_y: -s * 0.05 * gerak
            + (aman(pose.waktu) * 0.35 + aman(pose.benih) * 2.0).sin() * 0.05 * (1.0 - gerak),
        rot_z: 0.0,
    };
    b.kotak(
        vec3(0.0, 28.0, 0.0),
        vec3(8.0, 8.0, 8.0),
        (0.0, 0.0, 8.0, 8.0, 8.0),
        t_kepala,
    );
    b.kotak(
        vec3(0.0, 28.0, 0.0),
        vec3(8.5, 8.5, 8.5),
        (32.0, 0.0, 8.0, 8.0, 8.0),
        t_kepala,
    );

    // Lengan: pivot bahu y=22. Kanan di x negatif (barat).
    let lebar = model.lebar_lengan();
    let pusat_lengan = 4.0 + lebar / 2.0;
    let ayun_lengan = ayun * 0.85;
    // Pose tanah/idle: lengan di samping badan (rot_z kecil saja).
    let dasar_z = 0.06 + napas * 0.015 * (1.0 - gerak);
    let tanah = (
        ayun_lengan * s * (1.0 - interaksi) - 2.0 * interaksi,
        -dasar_z - (aman(pose.waktu) * 6.0).sin() * 0.35 * interaksi,
        -ayun_lengan * s,
        dasar_z,
    );
    // Lompat/jatuh: lengan terangkat menyamping, dicampur bertahap
    // lewat `udara` agar tidak menyentak/membeku mirip T-pose.
    let campur = |di_tanah: f32, di_udara: f32| di_tanah + (di_udara - di_tanah) * udara;
    let (rot_kanan_x, rot_kanan_z, rot_kiri_x, rot_kiri_z) = (
        campur(tanah.0, -0.55),
        campur(tanah.1, -0.85),
        campur(tanah.2, -0.55),
        campur(tanah.3, 0.85),
    );
    let t_lengan_kanan = Transformasi {
        pivot: vec3(-pusat_lengan, 22.0, 0.0),
        rot_x: rot_kanan_x - condong * 0.4,
        rot_y: 0.0,
        rot_z: rot_kanan_z,
    };
    let t_lengan_kiri = Transformasi {
        pivot: vec3(pusat_lengan, 22.0, 0.0),
        rot_x: rot_kiri_x - condong * 0.4,
        rot_y: 0.0,
        rot_z: rot_kiri_z,
    };
    b.kotak(
        vec3(-pusat_lengan, 18.0, 0.0),
        vec3(lebar, 12.0, 4.0),
        (40.0, 16.0, lebar, 12.0, 4.0),
        t_lengan_kanan,
    );
    b.kotak(
        vec3(-pusat_lengan, 18.0, 0.0),
        vec3(lebar + 0.5, 12.5, 4.5),
        (40.0, 32.0, lebar, 12.0, 4.0),
        t_lengan_kanan,
    );
    b.kotak(
        vec3(pusat_lengan, 18.0, 0.0),
        vec3(lebar, 12.0, 4.0),
        (32.0, 48.0, lebar, 12.0, 4.0),
        t_lengan_kiri,
    );
    b.kotak(
        vec3(pusat_lengan, 18.0, 0.0),
        vec3(lebar + 0.5, 12.5, 4.5),
        (48.0, 48.0, lebar, 12.0, 4.0),
        t_lengan_kiri,
    );

    // Kaki: pivot pinggul y=12. Kanan x=-2, kiri x=+2. Di udara
    // kaki menekuk, dicampur bertahap sama seperti lengan.
    let (rot_kaki_kanan, rot_kaki_kiri) = (campur(-ayun * s, -0.45), campur(ayun * s, 0.30));
    let t_kaki_kanan = Transformasi {
        pivot: vec3(-2.0, 12.0, 0.0),
        rot_x: rot_kaki_kanan,
        rot_y: 0.0,
        rot_z: 0.0,
    };
    let t_kaki_kiri = Transformasi {
        pivot: vec3(2.0, 12.0, 0.0),
        rot_x: rot_kaki_kiri,
        rot_y: 0.0,
        rot_z: 0.0,
    };
    b.kotak(
        vec3(-2.0, 6.0, 0.0),
        vec3(4.0, 12.0, 4.0),
        (0.0, 16.0, 4.0, 12.0, 4.0),
        t_kaki_kanan,
    );
    b.kotak(
        vec3(-2.0, 6.0, 0.0),
        vec3(4.5, 12.5, 4.5),
        (0.0, 32.0, 4.0, 12.0, 4.0),
        t_kaki_kanan,
    );
    b.kotak(
        vec3(2.0, 6.0, 0.0),
        vec3(4.0, 12.0, 4.0),
        (16.0, 48.0, 4.0, 12.0, 4.0),
        t_kaki_kiri,
    );
    b.kotak(
        vec3(2.0, 6.0, 0.0),
        vec3(4.5, 12.5, 4.5),
        (0.0, 48.0, 4.0, 12.0, 4.0),
        t_kaki_kiri,
    );

    (b.vertices, b.indices)
}

/// Gambar karakter bertekstur skin. `posisi_kaki` = titik tanah di
/// antara kedua kaki. Tekstur harus 64x64 (hasil normalisasi) dengan
/// filter Nearest agar piksel skin tajam.
pub fn gambar_karakter(
    tekstur: &Texture2D,
    model: ModelKarakter,
    posisi_kaki: Vec3,
    hadap: Vec3,
    pose: PoseKarakter,
) {
    if let Some(y_tanah) = pose.bayangan_y {
        gambar_bayangan(posisi_kaki, hadap, y_tanah);
    }
    let (vertices, indices) = bangun_mesh(model, posisi_kaki, hadap, pose);
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: Some(tekstur.clone()),
    });
}

/// Bayangan elips lembut di tanah mengikuti arah hadap.
fn gambar_bayangan(posisi: Vec3, hadap: Vec3, y_tanah: f32) {
    let depan = vec3(hadap.x, 0.0, hadap.z).normalize_or_zero();
    let depan = if depan.length_squared() < 0.01 {
        vec3(0.0, 0.0, -1.0)
    } else {
        depan
    };
    let kiri = vec3(-depan.z, 0.0, depan.x);
    let tinggi = (posisi.y - y_tanah).max(0.0);
    let alpha = (0.34 - tinggi * 0.09).clamp(0.08, 0.34);
    let segmen = 18usize;
    let mut vertices = Vec::with_capacity(segmen + 1);
    let mut indices = Vec::with_capacity(segmen * 3);
    vertices.push(Vertex {
        position: vec3(posisi.x, y_tanah + 0.03, posisi.z),
        uv: vec2(0.0, 0.0),
        color: [10, 18, 12, (alpha * 255.0) as u8],
        normal: vec4(0.0, 1.0, 0.0, 0.0),
    });
    for i in 0..=segmen {
        let sudut = i as f32 / segmen as f32 * std::f32::consts::TAU;
        let p = vec3(posisi.x, y_tanah + 0.03, posisi.z)
            + kiri * (sudut.cos() * 0.42)
            + depan * (sudut.sin() * 0.30);
        vertices.push(Vertex {
            position: p,
            uv: vec2(0.0, 0.0),
            color: [10, 18, 12, (alpha * 0.55 * 255.0) as u8],
            normal: vec4(0.0, 1.0, 0.0, 0.0),
        });
    }
    for i in 0..segmen {
        indices.extend([0u16, (i + 2) as u16, (i + 1) as u16]);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Arah pratinjau 2D panel AVATAR.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArahPratinjau {
    Depan,
    Samping,
    Belakang,
}

/// Gambar pratinjau skin 2D (depan/samping/belakang) dari region
/// tekstur yang sama, termasuk overlay. `area` = kotak tujuan;
/// karakter digambar setinggi area, terpusat horizontal.
pub fn gambar_pratinjau_skin(
    tekstur: &Texture2D,
    model: ModelKarakter,
    area: Rect,
    arah: ArahPratinjau,
) {
    let lebar_lengan = model.lebar_lengan();
    // Satuan piksel skin di layar: tinggi karakter 32px.
    let s = area.h / 32.0;
    let lebar_total = match arah {
        ArahPratinjau::Samping => 8.0,
        _ => 8.0 + lebar_lengan * 2.0,
    };
    let x0 = area.x + (area.w - lebar_total * s) / 2.0;
    let y0 = area.y;
    let bagian = |src: (f32, f32, f32, f32), dx: f32, dy: f32| {
        draw_texture_ex(
            tekstur,
            x0 + dx * s,
            y0 + dy * s,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(src.2 * s, src.3 * s)),
                source: Some(Rect::new(src.0, src.1, src.2, src.3)),
                ..Default::default()
            },
        );
    };
    match arah {
        ArahPratinjau::Depan | ArahPratinjau::Belakang => {
            let belakang = arah == ArahPratinjau::Belakang;
            let (kepala, topi, badan, jaket, lengan_kanan, lengan_kiri, kaki_kanan, kaki_kiri) =
                if belakang {
                    (
                        (24.0, 8.0),
                        (56.0, 8.0),
                        (32.0, 20.0),
                        (32.0, 36.0),
                        (48.0 + lebar_lengan, 20.0),
                        (40.0 + lebar_lengan, 52.0),
                        (12.0, 20.0),
                        (28.0, 52.0),
                    )
                } else {
                    (
                        (8.0, 8.0),
                        (40.0, 8.0),
                        (20.0, 20.0),
                        (20.0, 36.0),
                        (44.0, 20.0),
                        (36.0, 52.0),
                        (4.0, 20.0),
                        (20.0, 52.0),
                    )
                };
            let lengan_overlay_kanan = if belakang {
                (48.0 + lebar_lengan, 36.0)
            } else {
                (44.0, 36.0)
            };
            let lengan_overlay_kiri = if belakang {
                (56.0 + lebar_lengan, 52.0)
            } else {
                (52.0, 52.0)
            };
            let kaki_overlay_kanan = if belakang { (12.0, 36.0) } else { (4.0, 36.0) };
            let kaki_overlay_kiri = if belakang { (12.0, 52.0) } else { (4.0, 52.0) };
            let x_badan = lebar_lengan;
            // Kaki dulu, lalu badan/lengan, kepala terakhir.
            bagian((kaki_kanan.0, kaki_kanan.1, 4.0, 12.0), x_badan, 20.0);
            bagian((kaki_kiri.0, kaki_kiri.1, 4.0, 12.0), x_badan + 4.0, 20.0);
            bagian(
                (kaki_overlay_kanan.0, kaki_overlay_kanan.1, 4.0, 12.0),
                x_badan,
                20.0,
            );
            bagian(
                (kaki_overlay_kiri.0, kaki_overlay_kiri.1, 4.0, 12.0),
                x_badan + 4.0,
                20.0,
            );
            bagian((badan.0, badan.1, 8.0, 12.0), x_badan, 8.0);
            bagian((jaket.0, jaket.1, 8.0, 12.0), x_badan, 8.0);
            bagian(
                (lengan_kanan.0, lengan_kanan.1, lebar_lengan, 12.0),
                0.0,
                8.0,
            );
            bagian(
                (lengan_kiri.0, lengan_kiri.1, lebar_lengan, 12.0),
                x_badan + 8.0,
                8.0,
            );
            bagian(
                (
                    lengan_overlay_kanan.0,
                    lengan_overlay_kanan.1,
                    lebar_lengan,
                    12.0,
                ),
                0.0,
                8.0,
            );
            bagian(
                (
                    lengan_overlay_kiri.0,
                    lengan_overlay_kiri.1,
                    lebar_lengan,
                    12.0,
                ),
                x_badan + 8.0,
                8.0,
            );
            bagian((kepala.0, kepala.1, 8.0, 8.0), x_badan, 0.0);
            bagian((topi.0, topi.1, 8.0, 8.0), x_badan, 0.0);
        }
        ArahPratinjau::Samping => {
            // Sisi kanan karakter (barat): kepala, badan, lengan, kaki.
            bagian((0.0, 20.0, 4.0, 12.0), 2.0, 20.0); // kaki kanan barat
            bagian((0.0, 36.0, 4.0, 12.0), 2.0, 20.0); // overlay kaki
            bagian((16.0, 20.0, 4.0, 12.0), 2.0, 8.0); // badan barat
            bagian((16.0, 36.0, 4.0, 12.0), 2.0, 8.0); // jaket barat
            bagian((40.0, 20.0, 4.0, 12.0), 2.0, 8.0); // lengan kanan barat
            bagian((40.0, 36.0, 4.0, 12.0), 2.0, 8.0); // overlay lengan
            bagian((0.0, 8.0, 8.0, 8.0), 0.0, 0.0); // kepala barat
            bagian((32.0, 8.0, 8.0, 8.0), 0.0, 0.0); // topi barat
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uv_kepala_dan_badan_sesuai_format_modern() {
        let kepala = muka_uv(0.0, 0.0, 8.0, 8.0, 8.0);
        // Depan kepala: piksel (8,8)..(16,16).
        assert_eq!(
            kepala[0],
            RectUv {
                u0: 8.0 / 64.0,
                v0: 8.0 / 64.0,
                u1: 16.0 / 64.0,
                v1: 16.0 / 64.0
            }
        );
        let badan = muka_uv(16.0, 16.0, 8.0, 12.0, 4.0);
        // Depan badan: (20,20)..(28,32).
        assert_eq!(badan[0].u0, 20.0 / 64.0);
        assert_eq!(badan[0].v0, 20.0 / 64.0);
        assert_eq!(badan[0].u1, 28.0 / 64.0);
        assert_eq!(badan[0].v1, 32.0 / 64.0);
        // Overlay kaki kiri origin (0,48): depan (4,52)..(8,64).
        let kaki = muka_uv(0.0, 48.0, 4.0, 12.0, 4.0);
        assert_eq!(kaki[0].u0, 4.0 / 64.0);
        assert_eq!(kaki[0].v1, 1.0);
    }

    #[test]
    fn mesh_lengkap_dua_belas_kotak_dan_tinggi_1_8() {
        for model in [ModelKarakter::Classic, ModelKarakter::Slim] {
            let (vertices, indices) = bangun_mesh(
                model,
                vec3(0.0, 0.0, 0.0),
                vec3(0.0, 0.0, -1.0),
                PoseKarakter::default(),
            );
            // 6 bagian x (dasar + overlay) x 6 muka x 4 vertex.
            assert_eq!(vertices.len(), 12 * 24);
            assert_eq!(indices.len(), 12 * 36);
            assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
            let maks_y = vertices
                .iter()
                .map(|v| v.position.y)
                .fold(f32::MIN, f32::max);
            let min_y = vertices
                .iter()
                .map(|v| v.position.y)
                .fold(f32::MAX, f32::min);
            // Overlay kepala/kaki menambah ~0,03 blok di kedua ujung.
            assert!(
                (1.78..1.90).contains(&(maks_y - min_y)),
                "tinggi {}",
                maks_y - min_y
            );
            // Semua UV di dalam tekstur 64x64.
            assert!(vertices
                .iter()
                .all(|v| (0.0..=1.0).contains(&v.uv.x) && (0.0..=1.0).contains(&v.uv.y)));
        }
    }

    #[test]
    fn slim_lebih_ramping_dari_classic_dan_animasi_bergerak() {
        let lebar = |model| {
            let (vertices, _) = bangun_mesh(
                model,
                vec3(0.0, 0.0, 0.0),
                vec3(0.0, 0.0, -1.0),
                PoseKarakter::default(),
            );
            let maks = vertices
                .iter()
                .map(|v| v.position.x)
                .fold(f32::MIN, f32::max);
            let min = vertices
                .iter()
                .map(|v| v.position.x)
                .fold(f32::MAX, f32::min);
            maks - min
        };
        assert!(lebar(ModelKarakter::Slim) < lebar(ModelKarakter::Classic));

        let diam = bangun_mesh(
            ModelKarakter::Classic,
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, -1.0),
            PoseKarakter::default(),
        )
        .0;
        let jalan = bangun_mesh(
            ModelKarakter::Classic,
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 0.0, -1.0),
            PoseKarakter {
                fase: 1.2,
                kecepatan: 0.8,
                ..PoseKarakter::default()
            },
        )
        .0;
        let beda = diam
            .iter()
            .zip(jalan.iter())
            .map(|(a, b)| a.position.distance(b.position))
            .fold(0.0f32, f32::max);
        assert!(
            beda > 0.15,
            "animasi jalan harus menggerakkan anggota badan"
        );
    }

    #[test]
    fn dt_besar_setelah_afk_di_clamp_dan_pose_meluruh_ke_idle() {
        // Frame pertama setelah tab/app AFK bisa ber-dt menit-menit.
        assert_eq!(dt_aman(600.0), DT_MAKS_FRAME);
        assert_eq!(dt_aman(f32::INFINITY), 0.0);
        assert_eq!(dt_aman(f32::NAN), 0.0);
        assert_eq!(dt_aman(-1.0), 0.0);
        assert!((dt_aman(1.0 / 60.0) - 1.0 / 60.0).abs() < 1e-6);

        // Simulasi regresi screenshot Fajar: karakter membeku di
        // pose udara (lengan terbuka lebar) + tengah langkah, lalu
        // kembali dari AFK (dt raksasa) dan berhenti di tanah.
        // Dalam <1 detik pose wajib kembali idle natural: lengan
        // di samping badan, kaki rapat, tidak stuck T-pose.
        let lebar_mesh = |pose: PoseKarakter| {
            let (vertices, _) = bangun_mesh(
                ModelKarakter::Classic,
                vec3(0.0, 0.0, 0.0),
                vec3(0.0, 0.0, -1.0),
                pose,
            );
            assert!(vertices.iter().all(|v| v.position.is_finite()));
            let maks = vertices
                .iter()
                .map(|v| v.position.x)
                .fold(f32::MIN, f32::max);
            let min = vertices
                .iter()
                .map(|v| v.position.x)
                .fold(f32::MAX, f32::min);
            maks - min
        };
        let lebar_idle = lebar_mesh(PoseKarakter::default());
        let mut fase = 1.2_f32;
        let mut kecepatan = 0.8_f32;
        let mut udara = 1.0_f32;
        let lebar_udara = lebar_mesh(PoseKarakter {
            fase,
            kecepatan,
            udara,
            ..PoseKarakter::default()
        });
        assert!(
            lebar_udara > lebar_idle + 0.3,
            "pose udara memang lengan terbuka: {lebar_udara} vs idle {lebar_idle}"
        );
        // Satu frame dt raksasa tidak boleh melompatkan pose
        // seketika (clamp), frame berikutnya meluruh halus.
        udara = redam_ke(udara, 0.0, 7.0, 600.0);
        assert!(udara > 0.5, "dt AFK harus di-clamp, udara={udara}");
        for _ in 0..60 {
            let dt = 1.0 / 60.0;
            fase = fase_menuju_idle(fase, dt);
            kecepatan = redam_ke(kecepatan, 0.0, 9.0, dt);
            udara = redam_ke(udara, 0.0, 7.0, dt);
        }
        assert!(fase.sin().abs() < 0.01, "fase harus idle, fase={fase}");
        assert!(kecepatan < 0.01 && udara < 0.01);
        let lebar_akhir = lebar_mesh(PoseKarakter {
            fase,
            kecepatan,
            udara,
            ..PoseKarakter::default()
        });
        assert!(
            (lebar_akhir - lebar_idle).abs() < 0.03,
            "lengan harus kembali samping badan: {lebar_akhir} vs idle {lebar_idle}"
        );
        // Fase raksasa dari sesi panjang juga dibungkus ke idle.
        assert!(fase_menuju_idle(123_456.0, 600.0).sin().abs() < 1.0);
        assert_eq!(fase_menuju_idle(f32::NAN, 0.016), 0.0);
    }
}
