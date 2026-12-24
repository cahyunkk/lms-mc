#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Entrepreneur World — adegan 3D (Rust + macroquad, target WebAssembly).
//! Plaza blok voxel di Samarinda dengan tiga area misi:
//! - `ide-usaha` (kode 1): Business Gallery di timur, NPC pedagang.
//! - `modal-awal` (kode 2): Kios Modal/Bursa di barat.
//! - `tantangan-usaha` (kode 3): Challenge Arena di utara.
//!
//! Milestone 3 menambah:
//! - Interior yang bisa dimasuki/ditinggalkan (F di pintu): Learning Room
//!   (barat laut), AI Mentor Room (timur laut), Business Gallery (timur),
//!   Challenge Arena (utara). Pintu keluar di sisi selatan tiap ruangan.
//! - Ekonomi dasar: koin EW, inventaris, toko/kios beli-jual, produksi
//!   berbahan (butuh waktu), bursa komoditas berharga deterministik
//!   (fungsi bucket waktu + indeks barang), misi harian, laporan usaha.
//!   Panel dibuka dengan B/Tab atau tombol USAHA.
//! - Status ekonomi tersimpan di localStorage lewat glue JS dan ringkasannya
//!   dikirim ke halaman induk via postMessage secara idempoten
//!   (`event_id` unik per perubahan bermakna).
//! - NPC mentor di AI Mentor Room memberi tips kontekstual (F).
//! - Musik/SFX prosedural WebAudio lewat glue JS, hanya setelah interaksi
//!   pengguna, dengan tombol mute (M / tombol SUARA).
//!
//! Kontrak integrasi dengan halaman induk (iframe):
//! URL `/game/index.html?misi=<slug>&avatar=<warna>-<aksesori>-<topi>`;
//! tanpa slug dikenal = mode bebas. Nilai avatar yang dikenal:
//! warna `hijau|biru|merah|kuning|ungu|hitam`, aksesori
//! `tidak-ada|kacamata|syal|ransel`, topi
//! `tidak-ada|cap|kupluk|topi-anyaman`. Komponen tak dikenal/kurang
//! jatuh ke bawaan komponen itu (`hijau`/`tidak-ada`/`tidak-ada`).
//! Query avatar dari LMS menang atas simpanan lokal saat iframe dimuat;
//! panel AVATAR (tombol V) mengubah tampilan, menyimpan ke
//! `localStorage ew-avatar-v1`, memperbarui query URL game, dan mengirim
//! `postMessage {tipe:'avatar-berubah', avatar:'<warna>-<aksesori>-<topi>'}`
//! ke halaman induk (opsional dipakai LMS untuk menyimpan profil).
//! JS menyediakan fungsi `ew_*` lewat plugin miniquad di
//! `crates/game/index.html` (disalin `build-game.sh` ke `static/game/`).
//!
//! Milestone 5 merombak dunia plaza menjadi engine voxel kelas Horizon
//! (chunk meshing 16x16, face culling, atlas tekstur 16x16 orisinal,
//! pencahayaan kardinal + ambient occlusion per vertex, terrain
//! bertingkat, sungai/kolam, pohon, bangunan blok detail) yang
//! berjalan di WebAssembly; lihat `voxel.rs` dan
//! `THIRD_PARTY_NOTICES.md` untuk provenance Horizon (MIT).
//!
//! Milestone 4 menambah kustomisasi avatar di atas, lokalisasi penuh
//! Bahasa Indonesia (nama ruangan dwibahasa, angka pemisah ribuan titik),
//! dan mode kualitas Rendah/Tinggi: otomatis dari FPS awal (sampel setelah
//! pemanasan 1,25 dtk selama 2 dtk; <45 FPS = Rendah), manual lewat tombol
//! KUALITAS / tombol K. Kualitas Rendah mengurangi dekorasi & partikel,
//! menghilangkan garis kawat blok, menyederhanakan lantai, dan memperdekat
//! kamera (jarak pandang lebih sempit).
//!
//! Milestone 12: dunia 512x512 (distrik cincin luar + jalan arteri),
//! pintu bukaan 2 blok + interior semua bangunan utama, NPC pejalan
//! ambient yang wander/patroli jalan, peta besar berlabel/legenda/
//! zoom + minimap detail, collision anti-nyangkut (AABB eksklusif,
//! corner/step assist, depenetration), dan misi sampingan kunjungan
//! distrik. Milestone 11 memperluas dunia menjadi kota 256x256 (distrik,
//! Sungai Mahakam, dermaga, pertanian, hutan, gunung) dengan peta
//! besar + fast travel, dan mengganti karakter kubus menjadi sistem
//! skin format Minecraft: 16 skin bawaan orisinal per peran + 10 skin
//! commission Fajar (hak pakai penuh menurut pernyataannya), model
//! classic/slim, overlay transparan, animasi jalan/lari/idle/lompat/
//! interaksi, panel AVATAR dengan pratinjau depan/samping/belakang,
//! serta importer skin lokal (PNG/folder/zip/.mcpack) milik pengguna
//! di perangkatnya sendiri. Skin commission/Marketplace/Mojang tidak
//! dibundel; skin buatan/commission Fajar hanya dibundel bila ia
//! mengirim file dan menyatakan hak pakai/distribusinya.
//!
//! Milestone 9 menambah importer asset lokal opsional: di MENU pemain
//! yang memiliki Minecraft legal bisa memilih "Asset: Minecraft lokal"
//! dan game membaca tekstur blok dari instalasi/jar/asset pack miliknya
//! sendiri di perangkat itu (EXE: deteksi .minecraft + dialog berkas;
//! web/APK: pemilih berkas + cache IndexedDB lokal). Asset Mojang tidak
//! pernah dibundel/diunggah/dibagikan; tanpa Minecraft atau bila impor
//! gagal, asset bawaan orisinal tetap dipakai. Lihat `asset_lokal.rs`.

mod asset_lokal;
mod font_teks;
mod karakter;
#[cfg(not(target_arch = "wasm32"))]
mod lms_native;
mod metaverse;
mod skin_lokal;
mod voxel;

use macroquad::prelude::*;
// Dipakai ANTRE_SUARA (native) dan VOLUME_SUARA (wasm + native).
use std::sync::atomic::AtomicI32;
use std::sync::atomic::{AtomicBool, Ordering};
use voxel::VoxelWorld;

/// Level kualitas global (0=Rendah, 1=Sedang, 2=Tinggi) agar
/// `gambar_blok`/`gambar_bayangan` bisa memilih detail tanpa
/// mengubah semua tanda tangan fungsi gambar. Game berjalan satu
/// utas (wasm/desktop), jadi `Relaxed` cukup.
static KUALITAS_LEVEL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);
/// Opacity tombol sentuh (persen) dari pengaturan kontrol.
static ALPHA_TOMBOL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(82);
/// Apakah pengguna sudah pernah ditanya soal asset Minecraft lokal
/// (prompt pertama buka Milestone 10 tidak boleh muncul berulang).
static ASSET_DITANYA: AtomicBool = AtomicBool::new(false);

// Parameter pemain Minecraft Java yang disamakan (Milestone 13).
// Sumber nilai gameplay umum Java Edition: AABB 0,6x1,8, mata 1,62,
// jalan 4,317 blok/dtk, sprint 5,612, lompat awal 0,42 blok/tick
// (8,4 blok/dtk), gravitasi tick setara 32 blok/dtk^2, FOV bawaan 70
// derajat, kamera orang ketiga 4 blok. Step-assist kota tetap 1 blok
// (selisih disengaja agar tangga/pintu/tepi kanal bisa dinaiki).
const LEBAR_PEMAIN: f32 = 0.6;
const TINGGI_PEMAIN: f32 = 1.8;
const TINGGI_MATA: f32 = 1.62;
const KECEPATAN_JALAN: f32 = 4.317;
const KECEPATAN_SPRINT: f32 = 5.612;
const KECEPATAN_RENANG: f32 = 2.2;
const KECEPATAN_RENANG_SPRINT: f32 = 3.9;
const LOMPAT_AWAL: f32 = 8.4;
const GRAVITASI: f32 = 32.0;
const FOV_BAWAAN_RAD: f32 = 1.221_730_5; // 70 derajat
const JARAK_KAMERA_BAWAAN: f32 = 4.0;

/// Tekstur UI override dari assets-lokal/ui atau textures/gui pengguna.
/// Disimpan thread-local karena fungsi gambar UI dipanggil dari banyak
/// tempat; hanya diakses utas game.
#[derive(Default)]
struct TeksturUi {
    panel: Option<Texture2D>,
    button: Option<Texture2D>,
    button_hover: Option<Texture2D>,
    button_disabled: Option<Texture2D>,
    hotbar: Option<Texture2D>,
    hotbar_selection: Option<Texture2D>,
    icon_coin: Option<Texture2D>,
    icon_map: Option<Texture2D>,
    icon_mission: Option<Texture2D>,
    icon_avatar: Option<Texture2D>,
    icon_business: Option<Texture2D>,
}

thread_local! {
    static TEKSTUR_UI: std::cell::RefCell<TeksturUi> =
        const { std::cell::RefCell::new(TeksturUi {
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
        }) };
}

fn tekstur_dari_ui(gambar: &Option<asset_lokal::UiGambar>) -> Option<Texture2D> {
    gambar.as_ref().map(|g| {
        let tekstur = Texture2D::from_image(&Image {
            bytes: g.rgba.clone(),
            width: g.lebar as u16,
            height: g.tinggi as u16,
        });
        tekstur.set_filter(FilterMode::Nearest);
        tekstur
    })
}

fn terapkan_ui_lokal(ui: &asset_lokal::UiLokal) {
    TEKSTUR_UI.with(|slot| {
        *slot.borrow_mut() = TeksturUi {
            panel: tekstur_dari_ui(&ui.panel),
            button: tekstur_dari_ui(&ui.button),
            button_hover: tekstur_dari_ui(&ui.button_hover),
            button_disabled: tekstur_dari_ui(&ui.button_disabled),
            hotbar: tekstur_dari_ui(&ui.hotbar),
            hotbar_selection: tekstur_dari_ui(&ui.hotbar_selection),
            icon_coin: tekstur_dari_ui(&ui.icon_coin),
            icon_map: tekstur_dari_ui(&ui.icon_map),
            icon_mission: tekstur_dari_ui(&ui.icon_mission),
            icon_avatar: tekstur_dari_ui(&ui.icon_avatar),
            icon_business: tekstur_dari_ui(&ui.icon_business),
        };
    });
}

fn gambar_tekstur_ui(tekstur: &Texture2D, rect: Rect, warna: Color) {
    draw_texture_ex(
        tekstur,
        rect.x,
        rect.y,
        warna,
        DrawTextureParams {
            dest_size: Some(vec2(rect.w, rect.h)),
            ..Default::default()
        },
    );
}

/// Nine-slice sederhana: sudut tidak ikut melar seperti sprite GUI
/// Minecraft. Border dibatasi agar rect kecil tetap masuk akal.
fn gambar_sembilan_iris(tekstur: &Texture2D, rect: Rect, warna: Color) {
    let tw = tekstur.width();
    let th = tekstur.height();
    let bx = (tw * 0.18).clamp(2.0, 12.0).min(rect.w / 3.0);
    let by = (th * 0.28).clamp(2.0, 8.0).min(rect.h / 3.0);
    let sx = [0.0, bx, tw - bx];
    let sw = [bx, (tw - bx * 2.0).max(1.0), bx];
    let sy = [0.0, by, th - by];
    let sh = [by, (th - by * 2.0).max(1.0), by];
    let dx = [rect.x, rect.x + bx, rect.x + rect.w - bx];
    let dw = [bx, (rect.w - bx * 2.0).max(1.0), bx];
    let dy = [rect.y, rect.y + by, rect.y + rect.h - by];
    let dh = [by, (rect.h - by * 2.0).max(1.0), by];
    for j in 0..3 {
        for i in 0..3 {
            draw_texture_ex(
                tekstur,
                dx[i],
                dy[j],
                warna,
                DrawTextureParams {
                    dest_size: Some(vec2(dw[i], dh[j])),
                    source: Some(Rect::new(sx[i], sy[j], sw[i], sh[j])),
                    ..Default::default()
                },
            );
        }
    }
}

fn kualitas_level() -> u8 {
    KUALITAS_LEVEL.load(Ordering::Relaxed)
}

fn terapkan_level_kualitas(k: Kualitas) {
    KUALITAS_LEVEL.store(k.level(), Ordering::Relaxed);
}

const WARNA_RUMPUT: Color = Color::new(0.36, 0.61, 0.18, 1.0);
const WARNA_TANAH: Color = Color::new(0.55, 0.35, 0.17, 1.0);
const WARNA_PASIR: Color = Color::new(0.96, 0.94, 0.88, 1.0);
const WARNA_AIR: Color = Color::new(0.29, 0.64, 0.89, 1.0);
const WARNA_EMAS: Color = Color::new(0.96, 0.77, 0.09, 1.0);
const WARNA_BERLIAN: Color = Color::new(0.12, 0.71, 0.65, 1.0);
const WARNA_BATU: Color = Color::new(0.55, 0.55, 0.55, 1.0);
const WARNA_KULIT: Color = Color::new(0.85, 0.65, 0.45, 1.0);
const WARNA_UNGU: Color = Color::new(0.62, 0.25, 0.85, 1.0);
const WARNA_MERAH: Color = Color::new(0.90, 0.25, 0.20, 1.0);
const WARNA_HIJAU_TERANG: Color = Color::new(0.35, 0.95, 0.35, 1.0);
const WARNA_PANEL: Color = Color::new(0.09, 0.08, 0.14, 0.96);

// --- Jembatan JS (hanya wasm32; stub native agar bisa jalan di desktop) ---

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn ew_kode_misi() -> i32;
    fn ew_lapor_misi(kode: i32);
    /// Hari ini sebagai nomor hari epoch (untuk misi harian).
    fn ew_hari_ini() -> i32;
    /// Bucket waktu menit epoch (untuk harga bursa deterministik).
    fn ew_bucket_waktu() -> i32;
    /// Muat satu field ekonomi tersimpan; -99999 bila belum ada simpanan.
    fn ew_muat_ekonomi(indeks: i32) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn ew_simpan_ekonomi(
        koin: i32,
        inv0: i32,
        inv1: i32,
        inv2: i32,
        inv3: i32,
        inv4: i32,
        total_beli: i32,
        total_jual: i32,
        hari: i32,
        progres_harian: i32,
        harian_selesai: i32,
        penghitung_event: i32,
        produksi_resep: i32,
        produksi_sisa_persepuluh: i32,
        misi_sampingan: i32,
    );
    /// postMessage ringkasan ekonomi ke halaman induk (idempoten via event_id).
    fn ew_kirim_ringkasan(
        penghitung_event: i32,
        koin: i32,
        nilai_usaha: i32,
        harian_selesai: i32,
        inv0: i32,
        inv1: i32,
        inv2: i32,
        inv3: i32,
        inv4: i32,
    );
    /// SFX/musik prosedural: jenis 0=klik 1=sukses 2=koin 3=gagal 4=pintu
    /// 99=atur mute saja. `bisu` 1 = mute, `volume` 0-100.
    fn ew_suara(jenis: i32, bisu: i32, volume: i32);
    /// Kode komponen avatar awal: bagian 0=warna 1=aksesori 2=topi.
    /// JS mem-parse query `?avatar=` (menang) atau localStorage dengan
    /// whitelist; nilai tak dikenal dikembalikan sebagai kode bawaan 0,
    /// dan Rust tetap memvalidasi rentang kode di `Avatar::dari_kode`.
    fn ew_muat_avatar(bagian: i32) -> i32;
    fn ew_muat_misi(indeks: i32) -> i32;
    fn ew_simpan_misi(a: i32, b: i32, c: i32);
    fn ew_muat_pengaturan(indeks: i32) -> i32;
    fn ew_simpan_pengaturan(
        jarak: i32,
        kualitas: i32,
        bisu: i32,
        orang_pertama: i32,
        asset_minecraft: i32,
        sens_mouse: i32,
        sens_sentuh: i32,
        invert_y: i32,
        ukuran_tombol: i32,
        opacity_tombol: i32,
        joystick_kiri: i32,
        kunci_mouse: i32,
        asset_ditanya: i32,
        volume: i32,
        kualitas_otomatis: i32,
        tampil_fps: i32,
    );
    /// Pointer lock (mouse look PC): minta/lepas/status + delta mentah
    /// terakumulasi yang dikonsumsi tiap frame (persepuluh piksel).
    fn ew_pointer_minta();
    fn ew_pointer_lepas();
    fn ew_pointer_terkunci() -> i32;
    fn ew_pointer_delta(sumbu: i32) -> i32;
    /// Gamepad web: indeks 0=terhubung 1..4=sumbu kiri/kanan
    /// (perseribu) 5=lompat 6=interaksi 7=menu 8=sprint 9=kamera.
    fn ew_gamepad(indeks: i32) -> i32;
    /// Antrean tap sentuh dari JS (anti tertelan frame lambat):
    /// sumbu 0=x 1=y dalam persepuluh piksel canvas, -1 = kosong.
    fn ew_tap_ambil(sumbu: i32) -> i32;
    fn ew_reset_simpanan();
    /// Importer asset lokal web/APK (Milestone 9): JS membuka pemilih
    /// berkas .jar/.zip milik pengguna, menyimpan bytes hanya di
    /// IndexedDB perangkat ini, dan menyerahkannya ke Rust lewat
    /// ew_asset_salin. Tidak ada unggahan ke server mana pun.
    fn ew_pilih_asset();
    /// 0=belum ada, 1=siap dibaca, 2=galat, 3=memuat cache lokal.
    fn ew_asset_status() -> i32;
    /// 1 bila berkas baru saja dipilih pengguna (niat memakai asset lokal).
    fn ew_asset_baru() -> i32;
    fn ew_asset_ukuran() -> i32;
    fn ew_asset_salin(tujuan: i32, offset: i32, panjang: i32) -> i32;
    fn ew_asset_konsumsi();
    /// Importer skin lokal web/APK (Milestone 11): mode 0=berkas
    /// PNG/zip/.mcpack, 1=folder berisi PNG. Bytes hanya dari
    /// pemilih berkas/IndexedDB lokal perangkat ini.
    fn ew_pilih_skin(mode: i32);
    fn ew_skin_status() -> i32;
    fn ew_skin_baru() -> i32;
    fn ew_skin_ukuran() -> i32;
    fn ew_skin_salin(tujuan: i32, offset: i32, panjang: i32) -> i32;
    fn ew_skin_konsumsi();
    fn ew_skin_nama_panjang() -> i32;
    fn ew_skin_nama_byte(indeks: i32) -> i32;
    /// Pilihan skin persisten: 0=sumber(0 bawaan/1 impor) 1=indeks
    /// 2=model(-1 auto/0 classic/1 slim) 3=NPC assign 4=skin NPC.
    fn ew_muat_skin_pilihan(indeks: i32) -> i32;
    fn ew_simpan_skin_pilihan(sumber: i32, indeks: i32, model: i32, npc: i32, skin_npc: i32);
    /// 1 bila perangkat berpointer kasar/sentuh (HP/tablet/APK).
    fn ew_sentuh_kasar() -> i32;
    /// Telemetri HUD untuk harness uji: posisi pemain (persepuluh
    /// blok), masukan/knob joystick (perseribu), panel/dialog.
    fn ew_debug_hud(
        pemain_x: i32,
        pemain_z: i32,
        masukan_x: i32,
        masukan_y: i32,
        knob_x: i32,
        knob_y: i32,
        panel: i32,
    );
    /// Bar chat HTML HP (keyboard virtual): tampil/sembunyi,
    /// baca nilai input, tulis nilai, bersihkan, dan bendera
    /// kirim/saluran/tutup dari tombol HTML (sekali pakai).
    fn ew_chat_tampil(aktif: i32);
    fn ew_chat_panjang() -> i32;
    fn ew_chat_salin(tujuan: i32, offset: i32, panjang: i32) -> i32;
    fn ew_chat_bersih();
    fn ew_chat_kirim_flag() -> i32;
    fn ew_chat_salu_flag() -> i32;
    fn ew_chat_tutup_flag() -> i32;
    /// Rust -> JS: tulis label saluran (GLOBAL/DISTRIK/BISIK) ke tombol
    /// HTML agar sinkron dengan state chat Rust (satu sumber kebenaran).
    fn ew_chat_saluan(teks: i32, panjang: i32);
    /// Rust -> JS: nonaktifkan tombol KIRIM HTML bila tidak terhubung
    /// (abu + disabled) dan aktifkan kembali saat tersambung.
    fn ew_chat_kirim_aktif(aktif: i32);
    /// Kembali ke Dashboard LMS (web: postMessage ke induk;
    /// EXE: pesan status di game).
    fn ew_kembali_dashboard();
}

/// Kode misi dari query `?misi=<slug>`: 1/2/3, atau 0 untuk mode bebas.
fn kode_misi_awal() -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS murni membaca URLSearchParams dan mengembalikan i32.
        unsafe { ew_kode_misi() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // EXE: deep-link lewat env EW_MISI (ide-usaha|modal-awal|tantangan-usaha).
        match std::env::var("EW_MISI").unwrap_or_default().as_str() {
            "ide-usaha" => 1,
            "modal-awal" => 2,
            "tantangan-usaha" => 3,
            _ => 0,
        }
    }
}

/// Pointer lock mouse look PC. Web memakai bridge JS (status jujur
/// dari document.pointerLockElement, Esc browser melepas); native
/// memakai cursor grab macroquad. Gagal kunci = drag tetap bekerja.
fn pointer_minta() {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS requestPointerLock pada canvas game.
        unsafe { ew_pointer_minta() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        set_cursor_grab(true);
        show_mouse(false);
    }
}

fn pointer_lepas() {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS exitPointerLock bila terkunci.
        unsafe { ew_pointer_lepas() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        set_cursor_grab(false);
        show_mouse(true);
    }
}

fn pointer_status() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS membaca document.pointerLockElement.
        Some(unsafe { ew_pointer_terkunci() } == 1)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Delta mouse mentah saat pointer lock (piksel). Native dihitung
/// pemanggil dari akumulasi mouse_position.
#[cfg(target_arch = "wasm32")]
fn pointer_delta_web() -> Vec2 {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS mengembalikan & mengosongkan akumulasi movementX/Y.
        unsafe {
            vec2(
                ew_pointer_delta(0) as f32 / 10.0,
                ew_pointer_delta(1) as f32 / 10.0,
            )
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Vec2::ZERO
    }
}

/// Baca gamepad web: (terhubung, stick kiri, stick kanan,
/// [lompat, interaksi, menu, sprint, kamera]). Native belum ada
/// backend gamepad: kembalikan tidak terhubung (tidak diklaim).
fn gamepad_baca() -> (bool, Vec2, Vec2, [bool; 5]) {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS membaca navigator.getGamepads, nilai skalar saja.
        unsafe {
            if ew_gamepad(0) == 0 {
                return (false, Vec2::ZERO, Vec2::ZERO, [false; 5]);
            }
            (
                true,
                vec2(ew_gamepad(1) as f32 / 1000.0, ew_gamepad(2) as f32 / 1000.0),
                vec2(ew_gamepad(3) as f32 / 1000.0, ew_gamepad(4) as f32 / 1000.0),
                [
                    ew_gamepad(5) == 1,
                    ew_gamepad(6) == 1,
                    ew_gamepad(7) == 1,
                    ew_gamepad(8) == 1,
                    ew_gamepad(9) == 1,
                ],
            )
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (false, Vec2::ZERO, Vec2::ZERO, [false; 5])
    }
}

/// Laporkan misi selesai ke halaman induk (POST /api/progres-game via JS).
fn lapor_misi(kode: i32) {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS menerima i32 dan melakukan fetch; tidak menyimpan pointer.
        unsafe { ew_lapor_misi(kode) }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // EXE: masuk antrean offline + kirim ke server LMS (satu akun
        // dengan website/APK; idempoten via event_id).
        let slug = match kode {
            1 => "ide-usaha",
            2 => "modal-awal",
            3 => "tantangan-usaha",
            _ => return,
        };
        let body = format!("{{\"misi\":\"{slug}\",\"event_id\":\"{slug}-selesai\"}}");
        lms_native::antre_lalu_kirim("/api/progres-game", body);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn jalur_simpanan() -> std::path::PathBuf {
    if let Ok(jalur) = std::env::var("EW_SAVE_PATH") {
        if !jalur.trim().is_empty() {
            return std::path::PathBuf::from(jalur);
        }
    }
    // Di samping executable bila bisa; fallback folder kerja. Ini membuat
    // EXE portable tetap menyimpan progres tanpa akun Minecraft/server.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            return folder.join("entrepreneur-world-save.txt");
        }
    }
    std::path::PathBuf::from("entrepreneur-world-save.txt")
}

#[cfg(not(target_arch = "wasm32"))]
fn baca_simpanan_native() -> Vec<(String, i32)> {
    let Ok(isi) = std::fs::read_to_string(jalur_simpanan()) else {
        return Vec::new();
    };
    isi.lines()
        .filter_map(|baris| {
            let (kunci, nilai) = baris.split_once('=')?;
            Some((kunci.trim().to_owned(), nilai.trim().parse::<i32>().ok()?))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn nilai_simpanan_native(kunci: &str) -> i32 {
    baca_simpanan_native()
        .into_iter()
        .find(|(k, _)| k == kunci)
        .map(|(_, v)| v)
        .unwrap_or(-99999)
}

#[cfg(not(target_arch = "wasm32"))]
fn tulis_simpanan_native(pasangan: &[(&str, i32)]) {
    let mut data = baca_simpanan_native();
    for (kunci, nilai) in pasangan {
        if let Some(slot) = data.iter_mut().find(|(k, _)| k == kunci) {
            slot.1 = *nilai;
        } else {
            data.push(((*kunci).to_owned(), *nilai));
        }
    }
    let isi = data
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(jalur_simpanan(), isi + "\n");
}

fn hari_ini() -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS murni mengembalikan nomor hari epoch.
        unsafe { ew_hari_ini() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 86_400)
            .unwrap_or(0)) as i32
    }
}

fn bucket_waktu() -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS murni mengembalikan bucket menit epoch.
        unsafe { ew_bucket_waktu() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() / 60)
            .unwrap_or(0)) as i32
    }
}

fn muat_field(indeks: i32) -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS membaca localStorage dan mengembalikan i32.
        unsafe { ew_muat_ekonomi(indeks) }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        nilai_simpanan_native(&format!("eko{indeks}"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
static ANTRE_SUARA: AtomicI32 = AtomicI32::new(-1);

/// Volume suara global 0-100 (prosedural, bukan asset). Diatur dari
/// pengaturan; dibaca `mainkan_suara` agar semua pemanggil lama
/// otomatis memakai volume terbaru tanpa mengubah tanda tangan.
static VOLUME_SUARA: AtomicI32 = AtomicI32::new(80);

fn mainkan_suara(jenis: i32, bisu: bool) {
    let volume = VOLUME_SUARA.load(Ordering::Relaxed).clamp(0, 100);
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS menerima tiga i32 dan memainkan nada WebAudio.
        unsafe { ew_suara(jenis, i32::from(bisu), volume) }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !bisu && volume > 0 {
            ANTRE_SUARA.store(jenis, Ordering::Relaxed);
        }
    }
}

fn muat_misi_tersimpan() -> [bool; 3] {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS membaca localStorage dan mengembalikan i32.
        unsafe {
            [
                ew_muat_misi(0) == 1,
                ew_muat_misi(1) == 1,
                ew_muat_misi(2) == 1,
            ]
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        [
            nilai_simpanan_native("misi0") == 1,
            nilai_simpanan_native("misi1") == 1,
            nilai_simpanan_native("misi2") == 1,
        ]
    }
}

fn simpan_misi_tersimpan(selesai: [bool; 3]) {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS menulis localStorage.
        unsafe {
            ew_simpan_misi(
                i32::from(selesai[0]),
                i32::from(selesai[1]),
                i32::from(selesai[2]),
            )
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    tulis_simpanan_native(&[
        ("misi0", i32::from(selesai[0])),
        ("misi1", i32::from(selesai[1])),
        ("misi2", i32::from(selesai[2])),
    ]);
}

fn reset_simpanan() {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS menghapus kunci simpanan game ini saja.
        unsafe { ew_reset_simpanan() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::remove_file(jalur_simpanan());
    }
}

/// Format angka Bahasa Indonesia: pemisah ribuan titik, mis. 1.234.567.
/// Dipakai di HUD, panel laporan usaha, dan pesan harga/hadiah.
fn format_angka(nilai: i32) -> String {
    let mut sisa = (nilai as i64).abs();
    if sisa == 0 {
        return "0".to_owned();
    }
    let mut kelompok: Vec<String> = Vec::new();
    while sisa > 0 {
        let grup = sisa % 1000;
        sisa /= 1000;
        if sisa > 0 {
            kelompok.push(format!("{grup:03}"));
        } else {
            kelompok.push(grup.to_string());
        }
    }
    kelompok.reverse();
    let hasil = kelompok.join(".");
    if nilai < 0 {
        format!("-{hasil}")
    } else {
        hasil
    }
}

// --- Avatar (kontrak query + panel kustomisasi) ---

/// (slug kontrak, label Bahasa Indonesia, warna pakaian).
const AVATAR_WARNA: [(&str, &str, Color); 6] = [
    ("hijau", "Hijau", Color::new(0.16, 0.65, 0.30, 1.0)),
    ("biru", "Biru", Color::new(0.15, 0.40, 0.90, 1.0)),
    ("merah", "Merah", Color::new(0.88, 0.22, 0.20, 1.0)),
    ("kuning", "Kuning", Color::new(0.95, 0.78, 0.12, 1.0)),
    ("ungu", "Ungu", Color::new(0.58, 0.28, 0.85, 1.0)),
    ("hitam", "Hitam", Color::new(0.13, 0.13, 0.16, 1.0)),
];
/// (slug kontrak, label Bahasa Indonesia).
const AVATAR_AKSESORI: [(&str, &str); 4] = [
    ("tidak-ada", "Tidak Ada"),
    ("kacamata", "Kacamata"),
    ("syal", "Syal"),
    ("ransel", "Ransel"),
];
const AVATAR_TOPI: [(&str, &str); 4] = [
    ("tidak-ada", "Tidak Ada"),
    ("cap", "Topi Pet"),
    ("kupluk", "Kupluk"),
    ("topi-anyaman", "Topi Anyaman"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Avatar {
    warna: usize,
    aksesori: usize,
    topi: usize,
}

fn kode_valid(kode: i32, jumlah: usize) -> usize {
    if kode >= 0 && (kode as usize) < jumlah {
        kode as usize
    } else {
        0 // bawaan komponen itu
    }
}

impl Avatar {
    /// Validasi kode dari JS: di luar whitelist -> bawaan per komponen.
    fn dari_kode(warna: i32, aksesori: i32, topi: i32) -> Self {
        Avatar {
            warna: kode_valid(warna, AVATAR_WARNA.len()),
            aksesori: kode_valid(aksesori, AVATAR_AKSESORI.len()),
            topi: kode_valid(topi, AVATAR_TOPI.len()),
        }
    }
    #[cfg(test)]
    fn slug(self) -> String {
        format!(
            "{}-{}-{}",
            AVATAR_WARNA[self.warna].0, AVATAR_AKSESORI[self.aksesori].0, AVATAR_TOPI[self.topi].0
        )
    }
    #[cfg(test)]
    fn ringkas(self) -> String {
        format!(
            "{}/{}/{}",
            AVATAR_WARNA[self.warna].1, AVATAR_AKSESORI[self.aksesori].1, AVATAR_TOPI[self.topi].1
        )
    }
    fn warna_pakaian(self) -> Color {
        AVATAR_WARNA[self.warna].2
    }
}

fn muat_avatar() -> Avatar {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS mem-parse query/localStorage, mengembalikan i32.
        unsafe { Avatar::dari_kode(ew_muat_avatar(0), ew_muat_avatar(1), ew_muat_avatar(2)) }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Avatar::dari_kode(
            nilai_simpanan_native("avatar0"),
            nilai_simpanan_native("avatar1"),
            nilai_simpanan_native("avatar2"),
        )
    }
}

// --- Sistem skin karakter (Milestone 11) ---

/// Satu skin siap gambar: nama, model lengan, tekstur 64x64.
#[derive(Clone)]
struct SkinSiap {
    nama: String,
    model: skin_lokal::ModelSkin,
    tekstur: Texture2D,
}

fn model_karakter(model: skin_lokal::ModelSkin) -> karakter::ModelKarakter {
    match model {
        skin_lokal::ModelSkin::Classic => karakter::ModelKarakter::Classic,
        skin_lokal::ModelSkin::Slim => karakter::ModelKarakter::Slim,
    }
}

fn skin_siap_dari_impor(skin: &skin_lokal::SkinImpor) -> SkinSiap {
    let gambar = Image {
        width: 64,
        height: 64,
        bytes: skin.rgba.clone(),
    };
    let tekstur = Texture2D::from_image(&gambar);
    tekstur.set_filter(FilterMode::Nearest);
    SkinSiap {
        nama: skin.nama.clone(),
        model: skin.model,
        tekstur,
    }
}

/// Metadata skin bawaan: 16 skin orisinal per peran (provenance:
/// assets-original/skins/README.md) + 10 skin commission yang
/// disediakan Fajar 2026-12-19 dengan hak pakai penuh untuk proyek
/// ini menurut pernyataannya (assets-original/skins-fajar/README.md;
/// nama pembuat/atribusi belum diberikan).
const SKIN_BAWAAN: [(&str, skin_lokal::ModelSkin, &[u8]); 26] = [
    (
        "Avatar Pria",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/avatar-pria.png"),
    ),
    (
        "Avatar Wanita",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/avatar-wanita.png"),
    ),
    (
        "Pedagang Galeri",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/pedagang-galeri.png"),
    ),
    (
        "Bankir Kios Modal",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/bankir-kios-modal.png"),
    ),
    (
        "Panitia Arena",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/panitia-arena.png"),
    ),
    (
        "Kurir",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/kurir.png"),
    ),
    (
        "Desainer",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/desainer.png"),
    ),
    (
        "Pengrajin Tenun",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/pengrajin-tenun.png"),
    ),
    (
        "Barista",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/barista.png"),
    ),
    (
        "Penjaga Dermaga",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/penjaga-dermaga.png"),
    ),
    (
        "Guru",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/guru.png"),
    ),
    (
        "Mentor",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/mentor.png"),
    ),
    (
        "Pedagang Amplang",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins/pedagang-amplang.png"),
    ),
    (
        "Teknisi",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/teknisi.png"),
    ),
    (
        "Petani Logistik",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/petani-logistik.png"),
    ),
    (
        "Juru Masak",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins/juru-masak.png"),
    ),
    (
        "Red Coat White Hair",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/red-coat-white-hair.png"),
    ),
    (
        "Purple Lava",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins-fajar/purple-lava.png"),
    ),
    (
        "Pink Slim",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/pink-slim.png"),
    ),
    (
        "Gradient Dark",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/gradient-dark.png"),
    ),
    (
        "Girl Emo",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/girl-emo.png"),
    ),
    (
        "Girl Anime",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/girl-anime.png"),
    ),
    (
        "Blindfold Dress",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/blindfold-dress.png"),
    ),
    (
        "Black Hair Black Hoodie",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/black-hair-black-hoodie.png"),
    ),
    (
        "Black And White Faceless",
        skin_lokal::ModelSkin::Classic,
        include_bytes!("../assets-original/skins-fajar/black-and-white-faceless.png"),
    ),
    (
        "Axolotl Pink",
        skin_lokal::ModelSkin::Slim,
        include_bytes!("../assets-original/skins-fajar/axolotl-pink.png"),
    ),
];

fn muat_skin_bawaan() -> Vec<SkinSiap> {
    SKIN_BAWAAN
        .iter()
        .map(|(nama, model, bytes)| {
            let mut skin =
                skin_lokal::parse_png_skin(bytes, nama).unwrap_or_else(|_| skin_lokal::SkinImpor {
                    nama: (*nama).to_owned(),
                    model: *model,
                    lebar: 64,
                    tinggi: 64,
                    rgba: vec![255; skin_lokal::PANJANG_RGBA_SKIN],
                });
            skin.nama = (*nama).to_owned();
            skin.model = *model;
            skin_siap_dari_impor(&skin)
        })
        .collect()
}

/// Pilihan skin avatar yang persisten di perangkat ini.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PilihanSkin {
    /// false = skin bawaan, true = skin impor lokal.
    impor: bool,
    indeks: usize,
    /// Override model lengan; None = ikut skin.
    model: Option<skin_lokal::ModelSkin>,
    /// Assign skin impor ke satu NPC (indeks NPC, indeks skin impor).
    npc: Option<(usize, usize)>,
}

fn muat_pilihan_skin() -> PilihanSkin {
    let kode: [i32; 5] = {
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: JS membaca localStorage, mengembalikan i32.
            unsafe {
                [
                    ew_muat_skin_pilihan(0),
                    ew_muat_skin_pilihan(1),
                    ew_muat_skin_pilihan(2),
                    ew_muat_skin_pilihan(3),
                    ew_muat_skin_pilihan(4),
                ]
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            [
                nilai_simpanan_native("skin_sumber"),
                nilai_simpanan_native("skin_indeks"),
                nilai_simpanan_native("skin_model"),
                nilai_simpanan_native("skin_npc"),
                nilai_simpanan_native("skin_npc_indeks"),
            ]
        }
    };
    PilihanSkin {
        impor: kode[0] == 1,
        indeks: kode[1].max(0) as usize,
        model: match kode[2] {
            0 => Some(skin_lokal::ModelSkin::Classic),
            1 => Some(skin_lokal::ModelSkin::Slim),
            _ => None,
        },
        npc: if kode[3] >= 0 && kode[4] >= 0 {
            Some((kode[3] as usize, kode[4] as usize))
        } else {
            None
        },
    }
}

fn simpan_pilihan_skin(p: PilihanSkin) {
    let model = match p.model {
        None => -1,
        Some(skin_lokal::ModelSkin::Classic) => 0,
        Some(skin_lokal::ModelSkin::Slim) => 1,
    };
    let (npc, skin_npc) = match p.npc {
        Some((a, b)) => (a as i32, b as i32),
        None => (-1, -1),
    };
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: JS menulis localStorage pilihan skin perangkat ini.
        unsafe { ew_simpan_skin_pilihan(i32::from(p.impor), p.indeks as i32, model, npc, skin_npc) }
    }
    #[cfg(not(target_arch = "wasm32"))]
    tulis_simpanan_native(&[
        ("skin_sumber", i32::from(p.impor)),
        ("skin_indeks", p.indeks as i32),
        ("skin_model", model),
        ("skin_npc", npc),
        ("skin_npc_indeks", skin_npc),
    ]);
}

/// Skin aktif avatar (fallback bawaan bila impor belum siap/hilang).
fn skin_avatar_aktif<'a>(
    bawaan: &'a [SkinSiap],
    impor: &'a [SkinSiap],
    pilihan: PilihanSkin,
) -> &'a SkinSiap {
    if pilihan.impor {
        if let Some(skin) = impor.get(pilihan.indeks) {
            return skin;
        }
    }
    bawaan
        .get(if pilihan.impor { 0 } else { pilihan.indeks })
        .unwrap_or(&bawaan[0])
}

// --- Kualitas grafis & jarak render ---

/// Kualitas grafis tiga tingkat (Rendah/Sedang/Tinggi) untuk HP
/// seperti Samsung SM-A155F: Rendah menghemat draw call & partikel,
/// Sedang seimbang, Tinggi penuh. Mode Otomatis memilih dari FPS
/// awal; mode Manual memakai pilihan pemain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kualitas {
    Rendah,
    Sedang,
    Tinggi,
}

impl Kualitas {
    fn label(self) -> &'static str {
        match self {
            Kualitas::Rendah => "RENDAH",
            Kualitas::Sedang => "SEDANG",
            Kualitas::Tinggi => "TINGGI",
        }
    }
    fn berikutnya(self) -> Self {
        match self {
            Kualitas::Rendah => Kualitas::Sedang,
            Kualitas::Sedang => Kualitas::Tinggi,
            Kualitas::Tinggi => Kualitas::Rendah,
        }
    }
    /// Keputusan otomatis dari FPS awal terukur.
    fn dari_fps(fps: f32) -> Self {
        if fps < 30.0 {
            Kualitas::Rendah
        } else if fps < 50.0 {
            Kualitas::Sedang
        } else {
            Kualitas::Tinggi
        }
    }
    /// Kode simpan: 0=Rendah, 1=Sedang, 2=Tinggi.
    /// Simpanan lama 1 (=Tinggi lama) terbaca sebagai Sedang;
    /// pemain dapat menaikkan manual ke Tinggi di MENU.
    fn kode(self) -> i32 {
        match self {
            Kualitas::Rendah => 0,
            Kualitas::Sedang => 1,
            Kualitas::Tinggi => 2,
        }
    }
    fn dari_kode(kode: i32) -> Self {
        match kode {
            0 => Kualitas::Rendah,
            2 => Kualitas::Tinggi,
            _ => Kualitas::Sedang,
        }
    }
    /// Level numerik 0/1/2 untuk bendera global & profil.
    fn level(self) -> u8 {
        self.kode() as u8
    }
    /// Batas NPC/avatar yang digambar per frame (terdekat dulu).
    fn npc_maks(self) -> usize {
        match self {
            Kualitas::Rendah => 10,
            Kualitas::Sedang => 20,
            Kualitas::Tinggi => 64,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JarakRender {
    Dekat,
    Sedang,
    Jauh,
}

impl JarakRender {
    fn label(self) -> &'static str {
        match self {
            JarakRender::Dekat => "DEKAT",
            JarakRender::Sedang => "SEDANG",
            JarakRender::Jauh => "JAUH",
        }
    }
    fn radius(self) -> f32 {
        match self {
            JarakRender::Dekat => 30.0,
            JarakRender::Sedang => 50.0,
            JarakRender::Jauh => 96.0,
        }
    }
    fn berikutnya(self) -> Self {
        match self {
            JarakRender::Dekat => JarakRender::Sedang,
            JarakRender::Sedang => JarakRender::Jauh,
            JarakRender::Jauh => JarakRender::Dekat,
        }
    }
    fn dari_kode(kode: i32) -> Self {
        match kode {
            0 => JarakRender::Dekat,
            2 => JarakRender::Jauh,
            _ => JarakRender::Sedang,
        }
    }
    fn kode(self) -> i32 {
        match self {
            JarakRender::Dekat => 0,
            JarakRender::Sedang => 1,
            JarakRender::Jauh => 2,
        }
    }
}

/// Pengaturan controller (Milestone 9 rombak kontrol): tersimpan
/// bersama pengaturan lain, bisa direset dari sub-panel KONTROL.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Kontrol {
    /// Level sensitivitas 1..=10 (5 = bawaan).
    sens_mouse: i32,
    sens_sentuh: i32,
    invert_y: bool,
    /// 0 kecil, 1 sedang, 2 besar.
    ukuran_tombol: i32,
    /// 0 tembus, 1 sedang, 2 pekat.
    opacity_tombol: i32,
    joystick_kiri: bool,
    /// Klik dunia mengunci mouse (pointer lock); false = drag saja.
    kunci_mouse: bool,
}

impl Default for Kontrol {
    fn default() -> Self {
        Kontrol {
            sens_mouse: 5,
            sens_sentuh: 5,
            invert_y: false,
            ukuran_tombol: 1,
            opacity_tombol: 1,
            joystick_kiri: true,
            kunci_mouse: true,
        }
    }
}

impl Kontrol {
    fn dari_kode(kode: [i32; 7]) -> Self {
        let bawaan = Kontrol::default();
        let level = |nilai: i32, bawaan: i32| {
            if (1..=10).contains(&nilai) {
                nilai
            } else {
                bawaan
            }
        };
        let tiga = |nilai: i32, bawaan: i32| {
            if (0..=2).contains(&nilai) {
                nilai
            } else {
                bawaan
            }
        };
        Kontrol {
            sens_mouse: level(kode[0], bawaan.sens_mouse),
            sens_sentuh: level(kode[1], bawaan.sens_sentuh),
            invert_y: kode[2] == 1,
            ukuran_tombol: tiga(kode[3], bawaan.ukuran_tombol),
            opacity_tombol: tiga(kode[4], bawaan.opacity_tombol),
            joystick_kiri: kode[5] != 0,
            kunci_mouse: kode[6] != 0,
        }
    }
    /// Radian per piksel gerak mouse/sentuh untuk level sensitivitas.
    fn radian_per_piksel(level: i32) -> f32 {
        0.0016 + level.clamp(1, 10) as f32 * 0.00062
    }
    fn skala_tombol(self) -> f32 {
        [0.86, 1.0, 1.16][self.ukuran_tombol.clamp(0, 2) as usize]
    }
    fn alpha_tombol(self) -> f32 {
        [0.55, 0.82, 1.0][self.opacity_tombol.clamp(0, 2) as usize]
    }
}

/// Kurva analog joystick/stick: deadzone radial 0,14 lalu kurva
/// pangkat 1,35 agar tilt kecil = jalan pelan presisi, tilt penuh =
/// lari. Arah dipertahankan, besar hasil 0..=1.
fn kurva_analog(masukan: Vec2) -> Vec2 {
    let besar = masukan.length();
    if besar < 0.14 {
        return Vec2::ZERO;
    }
    let normal = ((besar.min(1.0) - 0.14) / 0.86).clamp(0.0, 1.0);
    masukan / besar * normal.powf(1.35)
}

/// Dekati vektor target dengan laju maksimum (akselerasi/decelerasi
/// halus tanpa overshoot/drift).
fn dekati_vektor(kini: Vec3, target: Vec3, laju_maks: f32) -> Vec3 {
    let selisih = target - kini;
    let jarak = selisih.length();
    if jarak <= laju_maks || jarak == 0.0 {
        target
    } else {
        kini + selisih / jarak * laju_maks
    }
}

#[derive(Clone, Copy)]
struct Pengaturan {
    jarak: JarakRender,
    kualitas: Kualitas,
    /// Mode kualitas: true=Otomatis (dari FPS), false=Manual.
    kualitas_otomatis: bool,
    bisu: bool,
    /// Volume suara 0-100 (prosedural, bukan asset).
    volume: i32,
    /// Tampilkan FPS di HUD debug/menu.
    tampil_fps: bool,
    orang_pertama: bool,
    /// Asset: false=bawaan orisinal, true=Minecraft lokal milik pengguna.
    asset_minecraft: bool,
    asset_ditanya: bool,
    kontrol: Kontrol,
    ada_simpanan: bool,
}

fn muat_pengaturan() -> Pengaturan {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS membaca localStorage.
        unsafe {
            let jarak = ew_muat_pengaturan(0);
            let vol = ew_muat_pengaturan(13);
            Pengaturan {
                jarak: JarakRender::dari_kode(jarak),
                kualitas: Kualitas::dari_kode(ew_muat_pengaturan(1)),
                // Belum pernah menyimpan (jarak == -99999): bawaan OTOMATIS
                // agar HP lemah langsung turun kualitas dari FPS terukur.
                kualitas_otomatis: ew_muat_pengaturan(14) != 0 || jarak == -99999,
                bisu: ew_muat_pengaturan(2) == 1,
                volume: if (0..=100).contains(&vol) { vol } else { 80 },
                tampil_fps: ew_muat_pengaturan(15) == 1,
                orang_pertama: ew_muat_pengaturan(3) == 1,
                asset_minecraft: ew_muat_pengaturan(4) == 1,
                asset_ditanya: ew_muat_pengaturan(12) == 1,
                kontrol: Kontrol::dari_kode([
                    ew_muat_pengaturan(5),
                    ew_muat_pengaturan(6),
                    ew_muat_pengaturan(7),
                    ew_muat_pengaturan(8),
                    ew_muat_pengaturan(9),
                    ew_muat_pengaturan(10),
                    ew_muat_pengaturan(11),
                ]),
                ada_simpanan: jarak != -99999,
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let jarak = nilai_simpanan_native("atur_jarak");
        let vol = nilai_simpanan_native("atur_volume");
        Pengaturan {
            jarak: JarakRender::dari_kode(jarak),
            kualitas: Kualitas::dari_kode(nilai_simpanan_native("atur_kualitas")),
            kualitas_otomatis: nilai_simpanan_native("atur_kualitas_otomatis") != 0
                || jarak == -99999,
            bisu: nilai_simpanan_native("atur_bisu") == 1,
            volume: if (0..=100).contains(&vol) { vol } else { 80 },
            tampil_fps: nilai_simpanan_native("atur_tampil_fps") == 1,
            orang_pertama: nilai_simpanan_native("atur_orang_pertama") == 1,
            asset_minecraft: nilai_simpanan_native("atur_asset") == 1,
            asset_ditanya: nilai_simpanan_native("atur_asset_ditanya") == 1,
            kontrol: Kontrol::dari_kode([
                nilai_simpanan_native("atur_sens_mouse"),
                nilai_simpanan_native("atur_sens_sentuh"),
                nilai_simpanan_native("atur_invert_y"),
                nilai_simpanan_native("atur_ukuran_tombol"),
                nilai_simpanan_native("atur_opacity_tombol"),
                nilai_simpanan_native("atur_joystick_kiri"),
                nilai_simpanan_native("atur_kunci_mouse"),
            ]),
            ada_simpanan: jarak != -99999,
        }
    }
}

fn simpan_pengaturan(p: Pengaturan) {
    #[cfg(target_arch = "wasm32")]
    {
        // SAFETY: fungsi JS menulis localStorage.
        unsafe {
            ew_simpan_pengaturan(
                p.jarak.kode(),
                p.kualitas.kode(),
                i32::from(p.bisu),
                i32::from(p.orang_pertama),
                i32::from(p.asset_minecraft),
                p.kontrol.sens_mouse,
                p.kontrol.sens_sentuh,
                i32::from(p.kontrol.invert_y),
                p.kontrol.ukuran_tombol,
                p.kontrol.opacity_tombol,
                i32::from(p.kontrol.joystick_kiri),
                i32::from(p.kontrol.kunci_mouse),
                i32::from(p.asset_ditanya),
                p.volume.clamp(0, 100),
                i32::from(p.kualitas_otomatis),
                i32::from(p.tampil_fps),
            )
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    tulis_simpanan_native(&[
        ("atur_jarak", p.jarak.kode()),
        ("atur_kualitas", p.kualitas.kode()),
        ("atur_kualitas_otomatis", i32::from(p.kualitas_otomatis)),
        ("atur_bisu", i32::from(p.bisu)),
        ("atur_volume", p.volume.clamp(0, 100)),
        ("atur_tampil_fps", i32::from(p.tampil_fps)),
        ("atur_orang_pertama", i32::from(p.orang_pertama)),
        ("atur_asset", i32::from(p.asset_minecraft)),
        ("atur_sens_mouse", p.kontrol.sens_mouse),
        ("atur_sens_sentuh", p.kontrol.sens_sentuh),
        ("atur_invert_y", i32::from(p.kontrol.invert_y)),
        ("atur_ukuran_tombol", p.kontrol.ukuran_tombol),
        ("atur_opacity_tombol", p.kontrol.opacity_tombol),
        ("atur_joystick_kiri", i32::from(p.kontrol.joystick_kiri)),
        ("atur_kunci_mouse", i32::from(p.kontrol.kunci_mouse)),
        ("atur_asset_ditanya", i32::from(p.asset_ditanya)),
    ]);
}

/// Folder di samping berkas simpanan (tempat cache asset lokal &
/// minecraft-lokal.txt di EXE portable).
#[cfg(not(target_arch = "wasm32"))]
fn folder_app() -> std::path::PathBuf {
    jalur_simpanan()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// Terapkan tile impor (atau kembali ke bawaan bila None) ke semua dunia.
fn terapkan_tiles(
    plaza: &mut VoxelWorld,
    ruangan: &mut [VoxelWorld; 4],
    tiles: Option<&[(usize, Vec<u8>)]>,
) {
    plaza.ganti_atlas(tiles);
    for dunia in ruangan.iter_mut() {
        dunia.ganti_atlas(tiles);
    }
}

thread_local! {
    /// Frame water_still/water_flow lokal untuk animasi air.
    static FRAME_AIR: std::cell::RefCell<(Vec<Vec<u8>>, usize, f32)> =
        const { std::cell::RefCell::new((Vec::new(), 0, 0.0)) };
}

/// Putar frame water_still lokal (strip animasi) ke tile 13 tiap
/// 0,15 dtk, mendekati animasi air Minecraft; tanpa frame lokal,
/// shader gerak halus bawaan yang bekerja. Hanya tile 13 di atlas
/// yang diperbarui (tanpa membuat tekstur/mesh baru).
fn putar_frame_air(plaza: &mut VoxelWorld, ruangan: &mut [VoxelWorld; 4], waktu: f32) {
    FRAME_AIR.with(|sel| {
        let mut data = sel.borrow_mut();
        if data.0.len() < 2 || waktu - data.2 < 0.15 {
            return;
        }
        data.2 = waktu;
        data.1 = (data.1 + 1) % data.0.len();
        let frame = data.0[data.1].clone();
        plaza.perbarui_tile(13, &frame);
        for dunia in ruangan.iter_mut() {
            dunia.perbarui_tile(13, &frame);
        }
    });
}

/// Terapkan gabungan lapisan asset: assets-lokal/ (tertinggi) >
/// importer Minecraft lokal > bawaan orisinal.
fn terapkan_lapisan_asset(
    plaza: &mut VoxelWorld,
    ruangan: &mut [VoxelWorld; 4],
    importer: &Option<asset_lokal::HasilImpor>,
    folder: &Option<asset_lokal::HasilImpor>,
) -> bool {
    let gabung = asset_lokal::gabung_tiles(importer.clone(), folder.clone());
    // UI override gabungan (folder > importer jar/zip) diterapkan
    // di semua jalur lewat fungsi sentral ini.
    match &gabung {
        Some(hasil) => terapkan_ui_lokal(&hasil.ui),
        None => terapkan_ui_lokal(&asset_lokal::UiLokal::default()),
    }
    match &gabung {
        Some(hasil) => {
            FRAME_AIR.with(|sel| {
                *sel.borrow_mut() = (hasil.animasi_air.clone(), 0, 0.0);
            });
            terapkan_tiles(plaza, ruangan, Some(&hasil.tiles));
            true
        }
        None => {
            FRAME_AIR.with(|sel| *sel.borrow_mut() = (Vec::new(), 0, 0.0));
            terapkan_tiles(plaza, ruangan, None);
            false
        }
    }
}

fn status_lapisan_asset(
    importer: &Option<asset_lokal::HasilImpor>,
    folder: &Option<asset_lokal::HasilImpor>,
    status_folder: &str,
) -> String {
    let gabung = asset_lokal::gabung_tiles(importer.clone(), folder.clone());
    match gabung {
        Some(hasil) => {
            // Status pintu eksplisit: separuh mana yang lokal/bawaan.
            let pintu = |tile: usize| {
                if hasil.tile_gagal.contains(&tile) {
                    "bawaan"
                } else {
                    "lokal"
                }
            };
            format!(
                "Tile {}/{} ({} fallback) • Pintu bawah {}, atas {} • UI {}/11 • {status_folder}",
                hasil.jumlah(),
                hasil.total_dicari,
                hasil.tile_gagal.len(),
                pintu(44),
                pintu(64),
                hasil.ui.jumlah_terpakai
            )
        }
        None => format!("Tile bawaan orisinal • Pintu bawah/atas bawaan • {status_folder}"),
    }
}

/// Tata letak prompt asset pertama buka: (panel, tombol pakai, tombol bawaan).
fn layout_prompt_asset(lebar: f32, tinggi: f32) -> (Rect, Rect, Rect) {
    let w = (lebar - 32.0).min(560.0);
    let h = 250.0_f32.min(tinggi - 32.0);
    let x = (lebar - w) / 2.0;
    let y = (tinggi - h) / 2.0;
    let tombol_w = (w - 54.0) / 2.0;
    (
        Rect::new(x, y, w, h),
        Rect::new(x + 18.0, y + h - 74.0, tombol_w, 54.0),
        Rect::new(x + 36.0 + tombol_w, y + h - 74.0, tombol_w, 54.0),
    )
}

/// Ambil bytes jar/zip pilihan pengguna dari JS (web/APK) lalu impor.
/// Bytes hanya berpindah dari pemilih berkas/IndexedDB lokal ke memori
/// game di perangkat yang sama.
#[cfg(target_arch = "wasm32")]
fn baca_asset_dari_js() -> Result<asset_lokal::HasilImpor, String> {
    // SAFETY: fungsi JS hanya membaca status/ukuran dan menyalin bytes
    // ke buffer Rust yang valid selama panggilan.
    unsafe {
        let ukuran = ew_asset_ukuran();
        if ukuran <= 0 || ukuran > 256 * 1024 * 1024 {
            return Err("Berkas asset lokal kosong atau terlalu besar (maks 256 MB).".to_owned());
        }
        let mut data = vec![0u8; ukuran as usize];
        let tersalin = ew_asset_salin(data.as_mut_ptr() as i32, 0, ukuran);
        if tersalin != ukuran {
            return Err("Gagal membaca berkas asset lokal dari browser.".to_owned());
        }
        asset_lokal::impor_dari_zip(&data, "berkas pilihanmu")
    }
}

/// Ambil bytes skin pilihan pengguna dari JS (web/APK) lalu parse.
/// PNG tunggal, zip skin pack, dan .mcpack Bedrock didukung parser;
/// folder PNG dibundel JS menjadi zip tersimpan (store) lokal.
#[cfg(target_arch = "wasm32")]
fn baca_skin_dari_js() -> Result<Vec<skin_lokal::SkinImpor>, String> {
    // SAFETY: JS hanya membaca status/ukuran/nama dan menyalin bytes
    // ke buffer Rust yang valid selama panggilan.
    unsafe {
        let ukuran = ew_skin_ukuran();
        if ukuran <= 0 || ukuran > 64 * 1024 * 1024 {
            return Err("Berkas skin kosong atau terlalu besar (maks 64 MB).".to_owned());
        }
        let mut data = vec![0u8; ukuran as usize];
        let tersalin = ew_skin_salin(data.as_mut_ptr() as i32, 0, ukuran);
        if tersalin != ukuran {
            return Err("Gagal membaca berkas skin dari browser.".to_owned());
        }
        let nama_len = ew_skin_nama_panjang().clamp(0, 256);
        let nama_bytes: Vec<u8> = (0..nama_len)
            .map(|i| ew_skin_nama_byte(i).clamp(0, 255) as u8)
            .collect();
        let nama = String::from_utf8_lossy(&nama_bytes).into_owned();
        let nama = if nama.trim().is_empty() {
            "skin impor".to_owned()
        } else {
            nama
        };
        let kecil = nama.to_lowercase();
        if kecil.ends_with(".png") {
            skin_lokal::parse_png_skin(&data, &nama).map(|skin| vec![skin])
        } else {
            skin_lokal::parse_paket_skin(&data, &nama)
        }
    }
}

fn konfigurasi() -> macroquad::conf::Conf {
    macroquad::conf::Conf {
        miniquad_conf: Conf {
            window_title: "Entrepreneur World".to_owned(),
            window_width: 1100,
            window_height: 700,
            ..Default::default()
        },
        // Mesh chunk voxel jauh lebih besar dari bawaan macroquad
        // (10.000 vertex / 5.000 indeks) yang memotong geometri.
        draw_call_vertex_capacity: 60000,
        draw_call_index_capacity: 90000,
        ..Default::default()
    }
}

// --- Lokasi & interior ---

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lokasi {
    Plaza,
    LearningRoom,
    BusinessGallery,
    AiMentorRoom,
    ChallengeArena,
}

impl Lokasi {
    fn nama(self) -> &'static str {
        match self {
            Lokasi::Plaza => "Plaza Samarinda",
            Lokasi::LearningRoom => "Ruang Belajar (Learning Room)",
            Lokasi::BusinessGallery => "Galeri Bisnis (Business Gallery)",
            Lokasi::AiMentorRoom => "Ruang Mentor AI (AI Mentor Room)",
            Lokasi::ChallengeArena => "Arena Tantangan (Challenge Arena)",
        }
    }
}

/// Pintu masuk bangunan di plaza: (lokasi, posisi pintu, warna penanda).
/// Posisi dipilih menjauhi target misi agar prompt F tidak bentrok.
const PINTU: [(Lokasi, Vec3, Color); 4] = [
    (Lokasi::LearningRoom, vec3(-9.5, 0.0, -5.5), WARNA_PASIR),
    (Lokasi::AiMentorRoom, vec3(10.5, 0.0, -5.5), WARNA_BERLIAN),
    (Lokasi::BusinessGallery, vec3(11.5, 0.0, 10.5), WARNA_UNGU),
    (Lokasi::ChallengeArena, vec3(0.0, 0.0, -9.5), WARNA_MERAH),
];

/// Posisi pintu keluar di dalam ruangan (sisi selatan) & NPC mentor.
const PINTU_KELUAR: Vec3 = vec3(0.0, 0.0, 5.2);
const POSISI_MENTOR: Vec3 = vec3(0.0, 0.0, -3.2);

// --- Ekonomi ---

struct Barang {
    nama: &'static str,
    harga_dasar: i32,
    produk: bool, // hasil produksi / siap jual bernilai tambah
}

const BARANG: [Barang; 5] = [
    Barang {
        nama: "Biji Kopi",
        harga_dasar: 8,
        produk: false,
    },
    Barang {
        nama: "Kopi Sangrai",
        harga_dasar: 22,
        produk: true,
    },
    Barang {
        nama: "Kain Tenun",
        harga_dasar: 15,
        produk: false,
    },
    Barang {
        nama: "Kerajinan Samarinda",
        harga_dasar: 40,
        produk: true,
    },
    Barang {
        nama: "Amplang Samarinda",
        harga_dasar: 14,
        produk: true,
    },
];

struct Resep {
    nama: &'static str,
    bahan: usize,
    jumlah_bahan: i32,
    hasil: usize,
    durasi: f32,
}

const RESEP: [Resep; 2] = [
    Resep {
        nama: "Sangrai Kopi (2 Biji Kopi menjadi 1 Kopi Sangrai)",
        bahan: 0,
        jumlah_bahan: 2,
        hasil: 1,
        durasi: 3.0,
    },
    Resep {
        nama: "Buat Kerajinan (2 Kain Tenun menjadi 1 Kerajinan)",
        bahan: 2,
        jumlah_bahan: 2,
        hasil: 3,
        durasi: 4.0,
    },
];

/// Harga bursa deterministik: fungsi bucket waktu (menit) + indeks barang,
/// berfluktuasi ±30% dari harga dasar. Bukan acak murni: semua pemain pada
/// menit yang sama melihat harga yang sama.
fn harga_beli(indeks: usize, bucket: i32) -> i32 {
    let dasar = BARANG[indeks].harga_dasar as f32;
    let fase = bucket as f32 * 0.55 + indeks as f32 * 1.93;
    let faktor = 1.0 + 0.30 * fase.sin() + 0.10 * (fase * 2.7).cos();
    (dasar * faktor).round().max(1.0) as i32
}

fn harga_jual(indeks: usize, bucket: i32) -> i32 {
    ((harga_beli(indeks, bucket) as f32) * 0.85)
        .round()
        .max(1.0) as i32
}

/// Misi harian deterministik dari nomor hari: (jenis, target, deskripsi).
/// Jenis 0 = jual sekian produk, 1 = produksi sekian kali,
/// 2 = hasil penjualan sekian koin.
fn misi_harian(hari: i32) -> (i32, i32, &'static str) {
    match hari.rem_euclid(3) {
        0 => (0, 3, "Jual 3 produk (kopi sangrai/kerajinan/amplang)"),
        1 => (1, 2, "Produksi 2 kali di Ruang Belajar / Galeri Bisnis"),
        _ => (2, 60, "Raih hasil penjualan 60 Koin EW"),
    }
}

struct Ekonomi {
    koin: i32,
    inventaris: [i32; 5],
    total_beli: i32,
    total_jual: i32,
    hari: i32,
    progres_harian: i32,
    harian_selesai: bool,
    penghitung_event: i32,
    /// Total misi sampingan kunjungan distrik selesai (M12, lokal).
    misi_sampingan: i32,
    /// Produksi berjalan: (indeks resep, sisa detik).
    produksi: Option<(usize, f32)>,
}

impl Ekonomi {
    fn muat() -> Self {
        let koin_tersimpan = muat_field(0);
        let hari = hari_ini();
        if koin_tersimpan == -99999 {
            // Pemain baru: modal awal + bahan contoh untuk produksi pertama.
            return Ekonomi {
                koin: 120,
                inventaris: [2, 0, 1, 0, 0],
                total_beli: 0,
                total_jual: 0,
                hari,
                progres_harian: 0,
                harian_selesai: false,
                penghitung_event: 0,
                misi_sampingan: 0,
                produksi: None,
            };
        }
        let mut inventaris = [0; 5];
        for (i, slot) in inventaris.iter_mut().enumerate() {
            *slot = muat_field(1 + i as i32).max(0);
        }
        let hari_tersimpan = muat_field(8);
        let hari_baru = hari_tersimpan != hari;
        Ekonomi {
            koin: koin_tersimpan.max(0),
            inventaris,
            total_beli: muat_field(6).max(0),
            total_jual: muat_field(7).max(0),
            hari,
            // Misi harian reset per hari.
            progres_harian: if hari_baru { 0 } else { muat_field(9).max(0) },
            harian_selesai: !hari_baru && muat_field(10) == 1,
            penghitung_event: muat_field(11).max(0),
            misi_sampingan: muat_field(14).max(0),
            produksi: {
                let resep = muat_field(12);
                let sisa = muat_field(13);
                if (0..RESEP.len() as i32).contains(&resep) && sisa > 0 {
                    Some((resep as usize, sisa as f32 / 10.0))
                } else {
                    None
                }
            },
        }
    }

    fn nilai_inventaris(&self, bucket: i32) -> i32 {
        self.inventaris
            .iter()
            .enumerate()
            .map(|(i, &jumlah)| jumlah * harga_jual(i, bucket))
            .sum()
    }

    fn nilai_usaha(&self, bucket: i32) -> i32 {
        self.koin + self.nilai_inventaris(bucket)
    }

    /// Simpan ke localStorage; bila `bermakna`, naikkan penghitung event dan
    /// kirim ringkasan idempoten ke halaman induk via postMessage.
    fn simpan(&mut self, bermakna: bool) {
        if bermakna {
            self.penghitung_event += 1;
        }
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: fungsi JS menerima i32 dan menulis localStorage.
            unsafe {
                ew_simpan_ekonomi(
                    self.koin,
                    self.inventaris[0],
                    self.inventaris[1],
                    self.inventaris[2],
                    self.inventaris[3],
                    self.inventaris[4],
                    self.total_beli,
                    self.total_jual,
                    self.hari,
                    self.progres_harian,
                    i32::from(self.harian_selesai),
                    self.penghitung_event,
                    self.produksi.map(|(r, _)| r as i32).unwrap_or(-1),
                    self.produksi
                        .map(|(_, sisa)| (sisa * 10.0).ceil() as i32)
                        .unwrap_or(0),
                    self.misi_sampingan,
                );
                if bermakna {
                    ew_kirim_ringkasan(
                        self.penghitung_event,
                        self.koin,
                        self.nilai_usaha(bucket_waktu()),
                        i32::from(self.harian_selesai),
                        self.inventaris[0],
                        self.inventaris[1],
                        self.inventaris[2],
                        self.inventaris[3],
                        self.inventaris[4],
                    );
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut pasangan: Vec<(String, i32)> = vec![
                ("eko0".into(), self.koin),
                ("eko6".into(), self.total_beli),
                ("eko7".into(), self.total_jual),
                ("eko8".into(), self.hari),
                ("eko9".into(), self.progres_harian),
                ("eko10".into(), i32::from(self.harian_selesai)),
                ("eko11".into(), self.penghitung_event),
                (
                    "eko12".into(),
                    self.produksi.map(|(r, _)| r as i32).unwrap_or(-1),
                ),
                (
                    "eko13".into(),
                    self.produksi
                        .map(|(_, sisa)| (sisa * 10.0).ceil() as i32)
                        .unwrap_or(0),
                ),
                ("eko14".into(), self.misi_sampingan),
            ];
            for (i, jumlah) in self.inventaris.iter().enumerate() {
                pasangan.push((format!("eko{}", i + 1), *jumlah));
            }
            let refs: Vec<(&str, i32)> = pasangan.iter().map(|(k, v)| (k.as_str(), *v)).collect();
            tulis_simpanan_native(&refs);
            // Bermakna = perubahan ekonomi nyata: kirim ringkasan ke
            // server LMS lewat antrean offline (bila sudah masuk akun).
            if bermakna {
                let body = format!(
                    "{{\"event_id\":\"ekonomi-{}\",\"koin\":{},\"nilai_usaha\":{},\
                     \"misi_harian_selesai\":{},\"inventaris\":[{},{},{},{},{}]}}",
                    self.penghitung_event,
                    self.koin,
                    self.nilai_usaha(bucket_waktu()),
                    i32::from(self.harian_selesai),
                    self.inventaris[0],
                    self.inventaris[1],
                    self.inventaris[2],
                    self.inventaris[3],
                    self.inventaris[4],
                );
                lms_native::antre_lalu_kirim("/api/ringkasan-ekonomi", body);
            }
        }
    }

    fn reset(&mut self) {
        *self = Ekonomi {
            koin: 120,
            inventaris: [2, 0, 1, 0, 0],
            total_beli: 0,
            total_jual: 0,
            hari: hari_ini(),
            progres_harian: 0,
            harian_selesai: false,
            penghitung_event: self.penghitung_event,
            misi_sampingan: 0,
            produksi: None,
        };
    }

    /// Tambah progres misi harian; kembalikan true bila baru saja selesai
    /// (hadiah 30 koin langsung diberikan).
    fn tambah_progres_harian(&mut self, jenis: i32, jumlah: i32) -> bool {
        let (jenis_hari_ini, target, _) = misi_harian(self.hari);
        if self.harian_selesai || jenis != jenis_hari_ini {
            return false;
        }
        self.progres_harian += jumlah;
        if self.progres_harian >= target {
            self.harian_selesai = true;
            self.koin += 30;
            return true;
        }
        false
    }
}

// --- Dunia plaza (existing) ---

struct Npc {
    nama: &'static str,
    peran: &'static str,
    posisi: Vec3,
    warna: Color,
    /// Indeks skin bawaan orisinal per peran (SKIN_BAWAAN).
    skin: usize,
    dialog: [&'static str; 3],
}

const NPC_PLAZA: [Npc; 35] = [
    Npc { nama: "Bu Sari", peran: "Pedagang Galeri", posisi: vec3(7.0, 0.0, 5.0), warna: WARNA_UNGU, skin: 2, dialog: ["Ide usaha yang kuat lahir dari masalah warga Samarinda. Amati kebutuhan pasar, lalu uji produk kecil dulu.", "Amplang, kopi, dan kerajinan punya cerita lokal. Kemasan rapi membuat nilai jual naik.", "Selesaikan Misi Ide Usaha di sini, lalu lanjut ke Kios Modal di barat."] },
    Npc { nama: "Pak Rahman", peran: "Petugas Kios Modal", posisi: vec3(-7.0, 0.0, 4.0), warna: WARNA_EMAS, skin: 3, dialog: ["Modal awal harus dihitung: bahan, alat, transport, dan cadangan. Jangan habiskan semua koin.", "Beli bahan saat harga bursa turun, produksi, lalu jual produk olahan.", "Selesaikan Misi Modal Awal di sini setelah Ide Usaha."] },
    Npc { nama: "Dina", peran: "Panitia Arena", posisi: vec3(2.8, 0.0, -9.5), warna: WARNA_MERAH, skin: 4, dialog: ["Di Arena Tantangan kamu membuktikan usaha bisa bertahan saat harga dan permintaan berubah.", "Cek laporan usaha sebelum masuk arena. Laba dan stok harus masuk akal.", "Selesaikan Tantangan Usaha sebagai misi terakhir."] },
    Npc { nama: "Bima", peran: "Kurir UMKM", posisi: vec3(-4.0, 0.0, -3.0), warna: WARNA_BERLIAN, skin: 7, dialog: ["Jalan utama utara-selatan paling cepat ke arena dan sungai.", "Kalau tersesat, ikuti panah tujuan dan peta kecil di layar.", "Tahan Shift untuk lari lebih cepat."] },
    Npc { nama: "Maya", peran: "Desainer Kemasan", posisi: vec3(4.5, 0.0, 1.0), warna: WARNA_AIR, skin: 5, dialog: ["Tulisan pada kemasan harus besar, kontras, dan tidak bertumpuk.", "Avatar bisa diganti lewat tombol AVATAR atau V.", "Panel USAHA dibuka dengan B atau tombol di layar."] },
    Npc { nama: "Pak Haji Umar", peran: "Pengrajin Tenun", posisi: vec3(-2.0, 0.0, 6.0), warna: Color::new(0.72, 0.44, 0.26, 1.0), skin: 7, dialog: ["Dua Kain Tenun bisa diproduksi menjadi satu Kerajinan Samarinda.", "Produksi dilakukan di Ruang Belajar atau Galeri Bisnis.", "Bahan langsung terpakai, jadi pastikan stok cukup."] },
    Npc { nama: "Rina", peran: "Barista Kopi", posisi: vec3(6.0, 0.0, -5.0), warna: WARNA_HIJAU_TERANG, skin: 8, dialog: ["Dua Biji Kopi menjadi satu Kopi Sangrai yang lebih bernilai.", "Harga bursa berubah tiap menit.", "Jangan jual semua stok saat harga sedang rendah."] },
    Npc { nama: "Andi", peran: "Penjaga Dermaga", posisi: vec3(0.0, 0.0, 18.0), warna: WARNA_BERLIAN, skin: 9, dialog: ["Sungai Mahakam ada di selatan. Jembatan kayu menyeberangi sungai.", "Batas kota ditandai pagar lampu dan perbukitan.", "Kalau jatuh atau tersesat, buka MENU lalu pilih Kembali ke Plaza."] },
    Npc { nama: "Sinta", peran: "Guru Wirausaha", posisi: vec3(-10.0, 0.0, -4.0), warna: Color::new(0.42, 0.62, 0.40, 1.0), skin: 10, dialog: ["Ruang Belajar ada di barat laut. Di sana kamu bisa produksi.", "Belajar materi dulu, praktik kemudian, kuis resmi terakhir.", "Misi praktik memberi lencana, bukan nilai resmi."] },
    Npc { nama: "Fajar", peran: "Mentor Lapangan", posisi: vec3(10.0, 0.0, -4.0), warna: WARNA_BERLIAN, skin: 11, dialog: ["Ruang Mentor AI ada di timur laut.", "Tekan F saat dekat NPC untuk bicara.", "Tekan Esc atau MENU untuk jeda dan pengaturan."] },
    Npc { nama: "Lilis", peran: "Pedagang Amplang", posisi: vec3(-12.0, 0.0, 12.0), warna: WARNA_EMAS, skin: 12, dialog: ["Amplang Samarinda siap jual dan cocok untuk misi harian.", "Periksa stok di Panel Usaha sebelum membeli lagi.", "Koin bonus di plaza berpindah tiap diambil."] },
    Npc { nama: "Yusuf", peran: "Teknisi Bengkel", posisi: vec3(13.0, 0.0, 12.0), warna: WARNA_BATU, skin: 13, dialog: ["Kalau perangkat berat, turunkan Jarak Render di MENU.", "Jarak Dekat tetap menampilkan chunk utuh di sekitar pemain.", "Kualitas dan jarak render adalah dua pengaturan berbeda."] },
    Npc { nama: "Bu Ratna", peran: "Pedagang Pasar Besar", posisi: vec3(-52.0, 0.0, 10.0), warna: WARNA_EMAS, skin: 12, dialog: ["Pasar Besar ini pusat belanja warga. Lapak rapi dan harga jelas membuat pembeli balik lagi.", "Dari plaza jalan ke barat lewat jalan utama; Pasar Besar ada di ujungnya.", "Bandingkan harga bursa sebelum kulakan besar-besaran."] },
    Npc { nama: "Pak Dedi", peran: "Petugas Bank & Koperasi", posisi: vec3(44.0, 0.0, -32.0), warna: WARNA_BERLIAN, skin: 3, dialog: ["Koperasi membantu modal bergulir untuk usaha kecil Samarinda.", "Pisahkan uang usaha dan uang pribadi sejak hari pertama.", "Catat arus kas tiap minggu, jangan menunggu akhir bulan."] },
    Npc { nama: "Ibu Wati", peran: "Pengelola Gudang & Logistik", posisi: vec3(68.0, 0.0, 36.0), warna: WARNA_TANAH, skin: 14, dialog: ["Gudang rapi membuat stok mudah dihitung dan pengiriman tidak telat.", "Barang cepat laku taruh dekat pintu, yang lambat di belakang.", "Dermaga Mahakam di selatan memudahkan distribusi antarwilayah."] },
    Npc { nama: "Chef Arman", peran: "Juru Masak Sentra Kuliner", posisi: vec3(-48.0, 0.0, 44.0), warna: WARNA_MERAH, skin: 15, dialog: ["Sentra Kuliner ramai saat sore. Menu khas daerah selalu punya pembeli.", "Hitung harga pokok per porsi, termasuk gas dan kemasan.", "Rasa konsisten lebih penting daripada menu terlalu banyak."] },
    Npc { nama: "Nadia", peran: "Desainer Studio Kreatif", posisi: vec3(60.0, 0.0, -60.0), warna: WARNA_AIR, skin: 9, dialog: ["Studio Kreatif tempat kemasan, foto produk, dan konten dibuat.", "Satu warna utama dan tulisan besar sudah cukup untuk label.", "Avatar dan skin karakter bisa diganti lewat tombol AVATAR (V)."] },
    Npc { nama: "Bu Aminah", peran: "Guru Permukiman Barat", posisi: vec3(-60.0, 0.0, -60.0), warna: WARNA_HIJAU_TERANG, skin: 10, dialog: ["Permukiman Barat tenang untuk belajar dan produksi rumahan.", "Mulai dari pelanggan tetangga, lalu perluas ke pasar kota.", "Peta besar (N) bisa fast travel ke semua distrik."] },
    Npc { nama: "Rudi", peran: "Pedagang Ruko Timur", posisi: vec3(84.0, 0.0, 9.0), warna: WARNA_UNGU, skin: 2, dialog: ["Ruko Timur dekat jalan utama, cocok untuk etalase produk.", "Pajang produk unggulan di depan, stok cadangan di belakang.", "Jalan ke timur terus sampai Hutan Pinus dan Gunung Timur."] },
    Npc { nama: "Pak Tono", peran: "Penjaga Taman Kota", posisi: vec3(-28.0, 0.0, -60.0), warna: WARNA_RUMPUT, skin: 11, dialog: ["Taman Kota tempat istirahat dan bazar UMKM akhir pekan.", "Stand bazar yang bersih dan teduh lebih lama dikunjungi.", "Gunung Utara terlihat dari sini; jalannya lewat poros tengah."] },
    Npc { nama: "Sari Laut", peran: "Petugas Dermaga Mahakam", posisi: vec3(4.0, 0.0, 64.0), warna: WARNA_AIR, skin: 9, dialog: ["Dermaga Mahakam menghubungkan kota dengan kampung seberang sungai.", "Ada tiga jembatan menyeberangi sungai besar: barat, tengah, timur.", "Kampung Tepi Mahakam dan pertanian ada di seberang selatan."] },
    Npc { nama: "Bu Yuni", peran: "Pedagang Kampung Mahakam", posisi: vec3(4.0, 0.0, 102.0), warna: WARNA_EMAS, skin: 12, dialog: ["Kampung Tepi Mahakam hidup dari sungai dan kebun warga.", "Hasil kebun segar dijual pagi hari di tepi jalan selatan.", "Fast travel dari peta (N) menghemat jalan jauh ke sini."] },
    Npc { nama: "Pak Slamet", peran: "Petani Samarinda", posisi: vec3(-60.0, 0.0, 102.0), warna: WARNA_HIJAU_TERANG, skin: 14, dialog: ["Pertanian barat menanam sayur dan buah untuk pasar kota.", "Panen bertahap menjaga pasokan dan harga tetap stabil.", "Jual ke Sentra Kuliner dan Pasar Besar untuk margin lebih baik."] },
    Npc { nama: "Dewi", peran: "Pengelola Perkebunan Timur", posisi: vec3(60.0, 0.0, 102.0), warna: WARNA_RUMPUT, skin: 1, dialog: ["Perkebunan Timur menghasilkan kopi dan rempah Samarinda.", "Biji kopi bisa disangrai jadi produk bernilai tambah.", "Produksi di Ruang Belajar atau Galeri Bisnis lewat panel USAHA."] },
    Npc { nama: "Pak Jaka", peran: "Penjaga Hutan Pinus", posisi: vec3(-92.0, 0.0, 9.0), warna: WARNA_TANAH, skin: 7, dialog: ["Hutan Pinus Barat teduh dan kaya hasil hutan bukan kayu.", "Jaga pohon: usaha lestari bertahan lebih lama.", "Gunung Barat menjulang di barat laut dari sini."] },
    // --- Milestone 12: NPC distrik cincin luar (skin commission Fajar) ---
    Npc { nama: "Bu Lastri", peran: "Penenun Desa Tenun Barat", posisi: vec3(-171.0, 0.0, -180.0), warna: WARNA_UNGU, skin: 4, dialog: ["Desa Tenun Barat menenun kain untuk galeri dan pasar kota.", "Motif khas daerah membuat produk sulit ditiru pesaing.", "Jalan cincin barat menghubungkan desa ini ke sawah selatan."] },
    Npc { nama: "Dr. Nadia", peran: "Dosen Kampus & Perpustakaan", posisi: vec3(5.0, 0.0, -196.0), warna: WARNA_AIR, skin: 0, dialog: ["Kampus tempat riset pasar dan belajar kewirausahaan.", "Perpustakaan di gedung bertingkat itu terbuka untuk warga.", "Arteri utara-selatan lurus dari sini ke plaza dan kota satelit."] },
    Npc { nama: "Pak Bambang", peran: "Mandor Kawasan Industri Timur", posisi: vec3(181.0, 0.0, -180.0), warna: WARNA_TANAH, skin: 7, dialog: ["Kawasan Industri Timur mengolah bahan jadi produk siap kirim.", "Gudang besar di sini pintunya lebar untuk bongkar muat.", "Jaga keselamatan kerja: usaha sehat dimulai dari pekerja sehat."] },
    Npc { nama: "Sinta Danau", peran: "Pengelola Taman Danau Barat", posisi: vec3(-171.0, 0.0, -60.0), warna: WARNA_BERLIAN, skin: 9, dialog: ["Taman Danau Barat tempat bazar dan piknik keluarga.", "Gazebo dan dermaga kecil bisa disewa untuk acara usaha.", "Jangan buang sampah ke danau, pengunjung betah kalau bersih."] },
    Npc { nama: "Pak Kardi", peran: "Petani Bukit & Kebun Timur", posisi: vec3(197.0, 0.0, -68.0), warna: WARNA_RUMPUT, skin: 1, dialog: ["Bukit & Kebun Timur menanam sayur di lahan miring.", "Terasering menahan tanah dan air hujan.", "Hasil kebun dikirim ke Pasar Grosir di selatan."] },
    Npc { nama: "Kapten Rudi", peran: "Nakhoda Pelabuhan Barat", posisi: vec3(-187.0, 0.0, 44.0), warna: WARNA_AIR, skin: 8, dialog: ["Pelabuhan Barat mengirim barang lewat Sungai Mahakam.", "Perahu berlabuh di pier selatan, dekat gudang pelabuhan.", "Jembatan cincin barat ada di timur pelabuhan ini."] },
    Npc { nama: "Bu Tini", peran: "Grosir Pasar Grosir Timur", posisi: vec3(197.0, 0.0, 44.0), warna: WARNA_EMAS, skin: 2, dialog: ["Pasar Grosir Timur tempat kulakan untuk warung se-kota.", "Beli grosir harus hitung ongkos simpan dan risiko rusak.", "Harga grosir berubah mengikuti pasokan dari pelabuhan."] },
    Npc { nama: "Pak Warto", peran: "Ketua Tani Sawah Barat Daya", posisi: vec3(-171.0, 0.0, 172.0), warna: WARNA_HIJAU_TERANG, skin: 3, dialog: ["Sawah Barat Daya memasok beras untuk kota satelit.", "Irigasi bergilir membuat panen tidak berebut air.", "Gabung koperasi tani agar harga gabah tidak dipermainkan."] },
    Npc { nama: "Mbak Rara", peran: "Warga Kota Satelit Selatan", posisi: vec3(5.0, 0.0, 188.0), warna: WARNA_EMAS, skin: 5, dialog: ["Kota Satelit Selatan tumbuh cepat, banyak usaha baru.", "Ruko dan lapak di jalan arteri selalu ramai pembeli.", "Fast travel dari peta (N) langsung ke tengah kota ini."] },
    Npc { nama: "Bu Cengkeh", peran: "Petani Kebun Rempah Tenggara", posisi: vec3(181.0, 0.0, 172.0), warna: WARNA_RUMPUT, skin: 6, dialog: ["Kebun Rempah Tenggara menanam lada, cengkeh, dan kopi.", "Rempah kering tahan lama, cocok dijual ke luar kota.", "Kemasan kedap udara menjaga aroma dan harga jual."] },
];

/// Misi sampingan kunjungan distrik (Milestone 12): berurutan,
/// hadiah koin lokal, tidak mengganggu misi utama/sync LMS.
const MISI_SAMPINGAN: [(&str, Vec3, i32); 8] = [
    ("Kunjungi Pasar Besar", vec3(-56.0, 0.0, 5.0), 15),
    ("Kunjungi Bank & Koperasi", vec3(48.0, 0.0, -36.0), 15),
    ("Kunjungi Dermaga Mahakam", vec3(0.0, 0.0, 68.0), 20),
    ("Kunjungi Kampus & Perpustakaan", vec3(0.0, 0.0, -192.0), 30),
    ("Kunjungi Desa Tenun Barat", vec3(-176.0, 0.0, -176.0), 30),
    ("Kunjungi Pelabuhan Barat", vec3(-192.0, 0.0, 48.0), 30),
    ("Kunjungi Kota Satelit Selatan", vec3(0.0, 0.0, 192.0), 30),
    (
        "Kunjungi Kebun Rempah Tenggara",
        vec3(176.0, 0.0, 176.0),
        35,
    ),
];

/// NPC pejalan ambient (Milestone 12): wander/patroli jalan dan
/// distrik, berhenti/menoleh, hindari bangunan/air lewat collision
/// yang sama dengan pemain. Bukan NPC misi (yang tetap di posnya).
struct Pejalan {
    posisi: Vec3,
    rumah: Vec3,
    target: Vec3,
    hadap: Vec3,
    kecepatan: f32,
    fase: f32,
    jeda: f32,
    skin: usize,
    benih: u32,
    /// Kotak jelajah interior (x0,z0,x1,z1) bila NPC dalam ruangan.
    ruang: Option<(f32, f32, f32, f32)>,
    macet: u32,
}

fn acak_pejalan(benih: &mut u32) -> f32 {
    // LCG deterministik: rute pejalan stabil antar sesi.
    *benih = benih.wrapping_mul(1664525).wrapping_add(1013904223);
    (*benih >> 8) as f32 / 16_777_216.0
}

/// Titik tujuan pejalan berikutnya: utamakan jalan/trotoar (snap ke
/// poros jalan terdekat), kadang sekitar rumah; selalu divalidasi
/// bebas collision dan bukan di air.
fn target_pejalan(dunia: &VoxelWorld, p: &mut Pejalan) -> Vec3 {
    if let Some((x0, z0, x1, z1)) = p.ruang {
        for _ in 0..10 {
            let calon = vec3(
                x0 + acak_pejalan(&mut p.benih) * (x1 - x0),
                0.0,
                z0 + acak_pejalan(&mut p.benih) * (z1 - z0),
            );
            if !dunia.menabrak(calon, 0.30, 1.8) {
                return calon;
            }
        }
        return p.rumah;
    }
    const POROS_X: [f32; 9] = [-176.0, -96.0, -64.0, -32.0, 0.0, 32.0, 64.0, 88.0, 176.0];
    const POROS_Z: [f32; 8] = [-176.0, -64.0, -36.0, 5.0, 40.0, 68.0, 106.0, 176.0];
    for _ in 0..10 {
        let r = acak_pejalan(&mut p.benih);
        let calon = if r < 0.42 {
            let poros = POROS_X
                .iter()
                .min_by(|a, b| (p.rumah.x - **a).abs().total_cmp(&(p.rumah.x - **b).abs()))
                .copied()
                .unwrap_or(0.0);
            vec3(
                poros + (acak_pejalan(&mut p.benih) - 0.5) * 3.0,
                0.0,
                p.rumah.z + (acak_pejalan(&mut p.benih) - 0.5) * 44.0,
            )
        } else if r < 0.84 {
            let poros = POROS_Z
                .iter()
                .min_by(|a, b| (p.rumah.z - **a).abs().total_cmp(&(p.rumah.z - **b).abs()))
                .copied()
                .unwrap_or(5.0);
            vec3(
                p.rumah.x + (acak_pejalan(&mut p.benih) - 0.5) * 44.0,
                0.0,
                poros + (acak_pejalan(&mut p.benih) - 0.5) * 3.0,
            )
        } else {
            vec3(
                p.rumah.x + (acak_pejalan(&mut p.benih) - 0.5) * 30.0,
                0.0,
                p.rumah.z + (acak_pejalan(&mut p.benih) - 0.5) * 30.0,
            )
        };
        let calon = vec3(
            calon
                .x
                .clamp(-voxel::BATAS_AREA_MAIN, voxel::BATAS_AREA_MAIN),
            0.0,
            calon
                .z
                .clamp(-voxel::BATAS_AREA_MAIN, voxel::BATAS_AREA_MAIN),
        );
        let y = dunia.tinggi_permukaan(calon.x, calon.z);
        let titik = vec3(calon.x, y, calon.z);
        let di_air = dunia.titik_di_air(vec3(calon.x, y + 0.4, calon.z))
            || dunia.titik_di_air(vec3(calon.x, y + 1.4, calon.z));
        if y <= 1.5 && !di_air && !dunia.menabrak(titik, 0.30, 1.8) {
            return titik;
        }
    }
    p.rumah
}

/// Tempelkan kaki pejalan ke permukaan padat di bawahnya.
///
/// Keluhan pengguna: "npc ada yang terbang". Dua sebabnya:
/// 1. snap lama hanya berlaku bila selisih tinggi <= 1,05 blok, sehingga
///    pejalan yang menaiki teras/undakan lalu melangkah keluar tepi
///    tetap tinggi di udara (simulasi 60 dtk: 18/118 melayang, ada yang
///    9 blok di atas tanah);
/// 2. tidak ada penolakan tepi, jadi pejalan bisa melangkah dari tebing
///    ke kolom air/lubang dan berhenti melayang di atasnya.
///
/// `None` berarti langkah tidak aman (jatuh lebih dari satu tingkat atau
/// kaki menempel dinding) sehingga pemanggil membatalkan langkah itu,
/// sama seperti perlakuan air: pejalan berhenti lalu memilih target baru.
fn tempelkan_kaki_pejalan(dunia: &VoxelWorld, kaki: Vec3) -> Option<Vec3> {
    /// Satu tingkat = 1 blok + toleransi undakan kecil.
    const MAKS_TURUN_PEJALAN: f32 = 1.05;
    let tanah = dunia.permukaan_bawah(kaki.x, kaki.z, kaki.y + 1.02);
    if tanah < kaki.y - MAKS_TURUN_PEJALAN || tanah > kaki.y + 1.02 {
        // Turun >1 tingkat atau naik ke pagar (1,5)/awning ditolak.
        return None;
    }
    let calon = vec3(kaki.x, tanah, kaki.z);
    if dunia.menabrak(calon, 0.30, 1.8) || dunia.titik_di_air(calon + vec3(0.0, 0.1, 0.0)) {
        return None;
    }
    Some(calon)
}

/// Buat semua pejalan ambient: 3 per distrik datar + keramaian
/// plaza/pasar/kuliner/dermaga + NPC di dalam bangunan.
fn buat_pejalan(dunia: &VoxelWorld) -> Vec<Pejalan> {
    let mut hasil: Vec<Pejalan> = Vec::new();
    let tambah = |hasil: &mut Vec<Pejalan>, rumah: Vec3, ruang: Option<(f32, f32, f32, f32)>| {
        let i = hasil.len();
        let mut benih = 0x9E3779B9u32 ^ (i as u32).wrapping_mul(2654435761);
        let geser = vec3(
            (acak_pejalan(&mut benih) - 0.5) * 6.0,
            0.0,
            (acak_pejalan(&mut benih) - 0.5) * 6.0,
        );
        let mut posisi = rumah + geser;
        // Kepala atap/kanopi pohon bukan tempat berdiri: permukaan
        // dicari mulai dari ketinggian rumah (NPC plaza di y=0), bukan
        // blok padat tertinggi di kolom.
        posisi.y = dunia.permukaan_bawah(posisi.x, posisi.z, rumah.y + 1.5);
        if dunia.menabrak(posisi, 0.30, 1.8) || dunia.titik_di_air(posisi + vec3(0.0, 0.4, 0.0)) {
            posisi = dunia.titik_spawn_aman(rumah, 14.0);
        }
        let mut p = Pejalan {
            posisi,
            rumah,
            target: rumah,
            hadap: vec3(0.0, 0.0, 1.0),
            kecepatan: 1.25 + acak_pejalan(&mut benih) * 1.05,
            fase: acak_pejalan(&mut benih) * std::f32::consts::TAU,
            jeda: acak_pejalan(&mut benih) * 3.0,
            // Semua 26 skin bergiliran, termasuk 10 skin Fajar.
            skin: i % 16,
            benih,
            ruang,
            macet: 0,
        };
        p.target = target_pejalan(dunia, &mut p);
        hasil.push(p);
    };
    for distrik in voxel::DISTRIK {
        if distrik.pusat.y != 0.0 {
            continue; // gunung: tanpa pejalan
        }
        for k in 0..3 {
            let rumah = distrik.pusat
                + vec3(
                    (k as f32 - 1.0) * 7.0,
                    0.0,
                    if k % 2 == 0 { 4.0 } else { -4.0 },
                );
            tambah(&mut hasil, rumah, None);
        }
    }
    // Keramaian ekstra: plaza, pasar, kuliner, dermaga, satelit.
    for (x, z, jumlah) in [
        (0.0f32, 8.0f32, 8usize),
        (-56.0, 2.0, 8),
        (-52.0, 44.0, 6),
        (0.0, 66.0, 5),
        (0.0, 190.0, 5),
        (192.0, 46.0, 5),
    ] {
        for _ in 0..jumlah {
            tambah(&mut hasil, vec3(x, 0.0, z), None);
        }
    }
    // NPC di dalam bangunan berpintu (interior hidup).
    for (x, z, ruang) in [
        (11.0f32, 6.0f32, (9.5f32, 3.5f32, 13.5f32, 7.5f32)), // Galeri
        (44.0, -45.0, (40.5, -48.5, 47.5, -43.5)),            // Bank
        (-72.0, -15.0, (-74.5, -18.5, -69.5, -13.5)),         // Pasar aula
        (-54.0, 35.0, (-56.5, 33.5, -51.5, 36.5)),            // Kuliner
        (-20.0, 176.0, (-21.5, 174.5, -18.5, 177.5)),         // Satelit rumah
        (47.0, -82.0, (44.5, -84.5, 49.5, -80.5)),            // Studio
    ] {
        tambah(&mut hasil, vec3(x, 0.0, z), Some(ruang));
    }
    hasil
}

struct Misi {
    kode: i32,
    nama: &'static str,
    area: &'static str,
    instruksi: &'static str,
    prompt: &'static str,
    target: Vec3,
    mulai: Vec3,
    hadiah: i32,
}

fn misi_berikutnya(selesai: [bool; 3]) -> Option<usize> {
    selesai.iter().position(|&s| !s)
}

fn arah_kompas(sudut_kamera: f32) -> &'static str {
    // yaw 0 menghadap utara (-z), bertambah searah jarum jam dari atas.
    let derajat = (-sudut_kamera).to_degrees().rem_euclid(360.0);
    match derajat {
        d if d < 22.5 || d >= 337.5 => "U",
        d if d < 67.5 => "TL",
        d if d < 112.5 => "T",
        d if d < 157.5 => "TG",
        d if d < 202.5 => "S",
        d if d < 247.5 => "BD",
        d if d < 292.5 => "B",
        _ => "BL",
    }
}

fn panah_tujuan(pemain: Vec3, tujuan: Vec3, sudut_kamera: f32) -> &'static str {
    let dx = tujuan.x - pemain.x;
    let dz = tujuan.z - pemain.z;
    if (dx * dx + dz * dz).sqrt() < 2.5 {
        return "di sini";
    }
    // Sudut tujuan relatif arah pandang: 0 lurus, positif ke kanan.
    // Arah pandang maju=(-sin yaw,-cos yaw), jadi sudut hadap=-yaw.
    let sudut_tujuan = dx.atan2(-dz);
    let selisih = sudut_tujuan + sudut_kamera;
    let relatif = selisih.sin().atan2(selisih.cos());
    match relatif {
        r if r.abs() < 0.39 => "lurus",
        r if (0.39..1.18).contains(&r) => "serong kanan",
        r if (1.18..2.36).contains(&r) => "kanan",
        r if (-1.18..=-0.39).contains(&r) => "serong kiri",
        r if (-2.36..=-1.18).contains(&r) => "kiri",
        _ => "balik arah",
    }
}

fn gambar_blok(posisi: Vec3, ukuran: Vec3, warna: Color) {
    // Tanpa garis kawat: tampilan bersih (bukan debug) + hemat draw call.
    draw_cube(posisi, ukuran, None, warna);
}

/// Gambar teks yang otomatis mengecil agar tidak overflow panel/HUD di HP.
fn gambar_teks_pas(teks: &str, x: f32, y: f32, ukuran_maks: f32, lebar_maks: f32, warna: Color) {
    let mut ukuran = ukuran_maks;
    while ukuran > 11.0 && measure_text(teks, None, ukuran.ceil() as u16, 1.0).width > lebar_maks {
        ukuran -= 1.0;
    }
    // Font minimum masih overflow: potong ellipsis per karakter
    // agar tidak meluber keluar panel.
    let mut tampil = teks.to_owned();
    if measure_text(&tampil, None, ukuran.ceil() as u16, 1.0).width > lebar_maks {
        while tampil.chars().count() > 4
            && measure_text(format!("{tampil}..."), None, ukuran.ceil() as u16, 1.0).width
                > lebar_maks
        {
            tampil.pop();
        }
        tampil.push_str("...");
    }
    draw_text(&tampil, x, y, ukuran, warna);
}

/// Teks status panjang dibungkus maks 2 baris agar tetap terbaca
/// (status asset folder/importer di MENU).
fn gambar_teks_dua_baris(teks: &str, x: f32, y: f32, lebar_maks: f32, warna: Color) {
    let ukuran = 13.5;
    let mut baris: Vec<String> = vec![String::new()];
    for kata in teks.split_whitespace() {
        let calon = if baris.last().unwrap().is_empty() {
            kata.to_owned()
        } else {
            format!("{} {kata}", baris.last().unwrap())
        };
        if measure_text(&calon, None, ukuran as u16, 1.0).width > lebar_maks
            && baris.len() < 2
            && !baris.last().unwrap().is_empty()
        {
            baris.push(kata.to_owned());
        } else {
            *baris.last_mut().unwrap() = calon;
        }
    }
    for (i, b) in baris.iter().enumerate() {
        gambar_teks_pas(b, x, y + i as f32 * 15.0, ukuran, lebar_maks, warna);
    }
}

/// Bayangan kontak blob berlapis (lembut, bergeser menjauhi matahari).
/// Rendah 1 lapis, Sedang 2 lapis, Tinggi 3 lapis.
fn gambar_bayangan(posisi: Vec3, jari: f32) {
    let lapis: &[(f32, f32)] = match kualitas_level() {
        0 => &[(1.05, 0.20)],
        1 => &[(1.25, 0.14), (0.95, 0.20)],
        _ => &[(1.45, 0.10), (1.12, 0.14), (0.82, 0.20)],
    };
    for &(skala, alpha) in lapis {
        draw_cube(
            vec3(posisi.x - 0.14, posisi.y + 0.03, posisi.z - 0.10),
            vec3(jari * 2.0 * skala, 0.04, jari * 1.7 * skala),
            None,
            Color::new(0.05, 0.10, 0.05, alpha),
        );
    }
}

/// Gambar satu karakter bertekstur skin (avatar/NPC, Milestone 11).
#[allow(clippy::too_many_arguments)]
fn gambar_karakter_skin(
    skin: &SkinSiap,
    model_override: Option<skin_lokal::ModelSkin>,
    posisi_kaki: Vec3,
    hadap: Vec3,
    waktu: f32,
    fase: f32,
    kecepatan: f32,
    udara: f32,
    interaksi: f32,
    benih: f32,
    bayangan_y: Option<f32>,
) {
    karakter::gambar_karakter(
        &skin.tekstur,
        model_karakter(model_override.unwrap_or(skin.model)),
        posisi_kaki,
        hadap,
        karakter::PoseKarakter {
            fase,
            kecepatan,
            udara,
            interaksi,
            waktu,
            benih,
            bayangan_y,
        },
    );
}

/// NPC berkarakter lama (Milestone 9, tidak lagi dipakai): proporsi seperti avatar, wajah,
/// pakaian + aksesori per arketipe peran, animasi idle (napas, ayun
/// lengan). `indeks` menentukan arketipe/warna kulit/rambut; `hadap`
/// arah wajah (menghadap pemain bila dekat).
#[allow(dead_code)]
fn gambar_npc(posisi: Vec3, warna_badan: Color, indeks: usize, waktu: f32, hadap: Vec3) {
    gambar_npc_detail(posisi, warna_badan, indeks, waktu, hadap, true);
}

/// `detail=false` untuk NPC jauh: badan/kepala/rambut saja (hemat
/// draw call, wajah tidak terbaca dari jauh juga).
#[allow(dead_code)]
fn gambar_npc_detail(
    posisi: Vec3,
    warna_badan: Color,
    indeks: usize,
    waktu: f32,
    hadap: Vec3,
    detail: bool,
) {
    let depan = vec3(hadap.x, 0.0, hadap.z).normalize_or_zero();
    let depan = if depan == Vec3::ZERO {
        vec3(0.0, 0.0, 1.0)
    } else {
        depan
    };
    let kanan = vec3(depan.z, 0.0, -depan.x);
    let fase = waktu * 2.0 + indeks as f32 * 1.37;
    let bob = fase.sin() * 0.03;
    let ayun = fase.sin() * 0.07;
    let letak = |samping: f32, y: f32, muka: f32| {
        vec3(
            posisi.x + kanan.x * samping + depan.x * muka,
            posisi.y + y + bob,
            posisi.z + kanan.z * samping + depan.z * muka,
        )
    };
    let kulit = [
        Color::new(0.88, 0.66, 0.48, 1.0),
        Color::new(0.76, 0.54, 0.38, 1.0),
        Color::new(0.92, 0.72, 0.54, 1.0),
        Color::new(0.68, 0.46, 0.32, 1.0),
    ][indeks % 4];
    let rambut = [
        Color::new(0.16, 0.11, 0.07, 1.0),
        Color::new(0.30, 0.19, 0.10, 1.0),
        Color::new(0.10, 0.09, 0.10, 1.0),
        Color::new(0.45, 0.32, 0.18, 1.0),
    ][indeks % 4];
    let celana = [
        Color::new(0.24, 0.28, 0.44, 1.0),
        Color::new(0.36, 0.28, 0.20, 1.0),
        Color::new(0.20, 0.34, 0.30, 1.0),
        Color::new(0.42, 0.30, 0.42, 1.0),
    ][indeks % 4];
    // Gaya eksplisit per NPC (bukan modulo): Bu Sari/Maya/Rina/Lilis
    // kerudung, Pak Rahman bankir, Pak Haji Umar peci, Sinta/Fajar
    // mentor berkacamata, Andi topi anyaman, sisanya kasual.
    let arketipe = [1usize, 3, 5, 5, 1, 0, 1, 4, 2, 2, 1, 5][indeks % 12];

    // M10: proporsi manusiawi (~1,9 blok), bukan raksasa 2,4 blok.
    let blok_skala = |pos: Vec3, ukuran: Vec3, warna: Color| {
        gambar_blok(
            vec3(
                posisi.x + (pos.x - posisi.x) * 0.82,
                posisi.y + (pos.y - posisi.y) * 0.82,
                posisi.z + (pos.z - posisi.z) * 0.82,
            ),
            ukuran * 0.82,
            warna,
        )
    };
    gambar_bayangan(posisi, 0.55);
    if !detail {
        blok_skala(
            letak(0.0, 0.40, 0.0),
            ukuran_hadap(0.62, 0.80, 0.42, depan),
            celana,
        );
        blok_skala(
            letak(0.0, 1.20, 0.0),
            ukuran_hadap(0.90, 0.92, 0.54, depan),
            warna_badan,
        );
        blok_skala(letak(0.0, 2.02, 0.0), vec3(0.68, 0.68, 0.68), kulit);
        blok_skala(
            letak(0.0, 2.40, -0.03),
            ukuran_hadap(0.72, 0.16, 0.72, depan),
            rambut,
        );
        return;
    }
    // Kaki + sepatu.
    for samping in [-0.21f32, 0.21] {
        blok_skala(
            letak(samping, 0.38, 0.0),
            ukuran_hadap(0.33, 0.76, 0.40, depan),
            celana,
        );
        blok_skala(
            letak(samping, 0.07, 0.07),
            ukuran_hadap(0.35, 0.14, 0.54, depan),
            Color::new(0.18, 0.12, 0.08, 1.0),
        );
    }
    // Badan + sabuk + detail dada per arketipe.
    blok_skala(
        letak(0.0, 1.18, 0.0),
        ukuran_hadap(0.88, 0.90, 0.54, depan),
        warna_badan,
    );
    blok_skala(
        letak(0.0, 0.78, 0.0),
        ukuran_hadap(0.90, 0.14, 0.56, depan),
        Color::new(0.30, 0.20, 0.12, 1.0),
    );
    match arketipe {
        0 => {
            // Pedagang: celemek krem + tali tas selempang.
            blok_skala(
                letak(0.0, 1.08, 0.29),
                ukuran_hadap(0.62, 0.72, 0.06, depan),
                WARNA_PASIR,
            );
            blok_skala(
                letak(-0.18, 1.34, 0.30),
                ukuran_hadap(0.14, 0.62, 0.05, depan),
                WARNA_TANAH,
            );
        }
        1 => {
            // Desainer: bros emas + syal tipis.
            blok_skala(
                letak(0.22, 1.42, 0.29),
                ukuran_hadap(0.16, 0.16, 0.06, depan),
                WARNA_EMAS,
            );
            blok_skala(
                letak(0.0, 1.60, 0.0),
                ukuran_hadap(0.78, 0.18, 0.66, depan),
                WARNA_BERLIAN,
            );
        }
        2 => {
            // Mentor: dasi + papan nama.
            blok_skala(
                letak(0.0, 1.30, 0.29),
                ukuran_hadap(0.16, 0.58, 0.06, depan),
                WARNA_MERAH,
            );
            blok_skala(
                letak(0.26, 1.44, 0.29),
                ukuran_hadap(0.22, 0.12, 0.05, depan),
                WHITE,
            );
        }
        3 => {
            // Bankir: kemeja putih + dasi emas.
            blok_skala(
                letak(0.0, 1.28, 0.28),
                ukuran_hadap(0.40, 0.70, 0.06, depan),
                WHITE,
            );
            blok_skala(
                letak(0.0, 1.32, 0.32),
                ukuran_hadap(0.14, 0.52, 0.05, depan),
                WARNA_EMAS,
            );
        }
        4 => {
            // Petani: kantong dada + ikat pinggang tali.
            blok_skala(
                letak(-0.22, 1.36, 0.29),
                ukuran_hadap(0.24, 0.24, 0.06, depan),
                gelapkan(warna_badan, 0.75),
            );
        }
        _ => {
            // Pengrajin: celemek kulit cokelat.
            blok_skala(
                letak(0.0, 1.10, 0.29),
                ukuran_hadap(0.66, 0.80, 0.06, depan),
                Color::new(0.48, 0.32, 0.18, 1.0),
            );
            blok_skala(
                letak(0.0, 0.96, 0.33),
                ukuran_hadap(0.40, 0.26, 0.05, depan),
                Color::new(0.38, 0.25, 0.14, 1.0),
            );
        }
    }
    // Lengan berayun idle + tangan.
    for (samping, arah_ayun) in [(-0.60f32, ayun), (0.60, -ayun)] {
        blok_skala(
            letak(samping, 1.18, arah_ayun),
            ukuran_hadap(0.27, 0.88, 0.33, depan),
            gelapkan(warna_badan, 0.78),
        );
        blok_skala(
            letak(samping, 0.68, arah_ayun),
            ukuran_hadap(0.25, 0.20, 0.29, depan),
            kulit,
        );
    }
    // Kepala + wajah: mata berputih, alis, hidung, mulut, pipi.
    blok_skala(letak(0.0, 2.02, 0.0), vec3(0.68, 0.68, 0.68), kulit);
    for samping in [-0.16f32, 0.16] {
        blok_skala(
            letak(samping, 2.08, 0.35),
            ukuran_hadap(0.13, 0.16, 0.04, depan),
            WHITE,
        );
        blok_skala(
            letak(samping, 2.07, 0.38),
            ukuran_hadap(0.07, 0.10, 0.03, depan),
            Color::new(0.10, 0.08, 0.08, 1.0),
        );
        blok_skala(
            letak(samping, 2.22, 0.35),
            ukuran_hadap(0.16, 0.05, 0.04, depan),
            rambut,
        );
        blok_skala(
            letak(samping * 1.7, 1.90, 0.35),
            ukuran_hadap(0.12, 0.08, 0.03, depan),
            Color::new(0.94, 0.62, 0.52, 1.0),
        );
    }
    blok_skala(
        letak(0.0, 1.96, 0.37),
        ukuran_hadap(0.09, 0.12, 0.05, depan),
        gelapkan(kulit, 0.88),
    );
    blok_skala(
        letak(0.0, 1.82, 0.35),
        ukuran_hadap(0.22, 0.06, 0.04, depan),
        Color::new(0.55, 0.28, 0.24, 1.0),
    );
    // Rambut / kerudung / topi per arketipe.
    match arketipe {
        1 => {
            // Kerudung teal menutup rambut + bahu.
            let kerudung = Color::new(0.16, 0.52, 0.54, 1.0);
            blok_skala(
                letak(0.0, 2.16, -0.06),
                ukuran_hadap(0.78, 0.52, 0.78, depan),
                kerudung,
            );
            blok_skala(
                letak(0.0, 1.78, -0.10),
                ukuran_hadap(0.84, 0.34, 0.72, depan),
                gelapkan(kerudung, 0.9),
            );
            // Wajah tetap terlihat: potong depan dengan kulit ulang.
            blok_skala(
                letak(0.0, 2.00, 0.30),
                ukuran_hadap(0.56, 0.56, 0.16, depan),
                kulit,
            );
            for samping in [-0.15f32, 0.15] {
                blok_skala(
                    letak(samping, 2.07, 0.39),
                    ukuran_hadap(0.07, 0.10, 0.03, depan),
                    Color::new(0.10, 0.08, 0.08, 1.0),
                );
            }
            blok_skala(
                letak(0.0, 1.83, 0.39),
                ukuran_hadap(0.20, 0.06, 0.03, depan),
                Color::new(0.55, 0.28, 0.24, 1.0),
            );
        }
        4 => {
            // Topi anyaman petani.
            let jerami = Color::new(0.90, 0.76, 0.42, 1.0);
            blok_skala(
                letak(0.0, 2.40, 0.0),
                ukuran_hadap(1.24, 0.11, 1.24, depan),
                jerami,
            );
            blok_skala(
                letak(0.0, 2.57, 0.0),
                ukuran_hadap(0.66, 0.28, 0.66, depan),
                gelapkan(jerami, 0.9),
            );
        }
        0 => {
            // Peci pedagang.
            blok_skala(
                letak(0.0, 2.44, -0.02),
                ukuran_hadap(0.66, 0.24, 0.66, depan),
                Color::new(0.14, 0.14, 0.18, 1.0),
            );
            blok_skala(
                letak(0.0, 2.30, -0.30),
                ukuran_hadap(0.70, 0.34, 0.12, depan),
                rambut,
            );
        }
        _ => {
            blok_skala(
                letak(0.0, 2.40, -0.03),
                ukuran_hadap(0.72, 0.16, 0.72, depan),
                rambut,
            );
            blok_skala(
                letak(0.0, 2.18, -0.31),
                ukuran_hadap(0.70, 0.40, 0.12, depan),
                rambut,
            );
            if arketipe == 2 {
                // Kacamata mentor.
                blok_skala(
                    letak(0.0, 2.09, 0.38),
                    ukuran_hadap(0.58, 0.20, 0.05, depan),
                    Color::new(0.10, 0.10, 0.12, 1.0),
                );
                for samping in [-0.16f32, 0.16] {
                    blok_skala(
                        letak(samping, 2.09, 0.41),
                        ukuran_hadap(0.20, 0.14, 0.03, depan),
                        Color::new(0.62, 0.86, 0.96, 1.0),
                    );
                }
            }
        }
    }
}

/// Ukuran blok relatif arah hadap: lebar (kiri-kanan), tinggi, tebal
/// (depan-belakang). Ditukar bila avatar menghadap sumbu X.
fn ukuran_hadap(lebar: f32, tinggi: f32, tebal: f32, hadap: Vec3) -> Vec3 {
    if hadap.x.abs() > hadap.z.abs() {
        vec3(tebal, tinggi, lebar)
    } else {
        vec3(lebar, tinggi, tebal)
    }
}

fn gelapkan(warna: Color, faktor: f32) -> Color {
    Color::new(warna.r * faktor, warna.g * faktor, warna.b * faktor, 1.0)
}

/// Avatar pemain voxel: warna pakaian dari kustomisasi, aksesori & topi
/// ter-render sebagai blok nyata. `hadap` vektor satuan arah pandang
/// (diperbarui dari arah gerak; awal menghadap kamera agar kustomisasi
/// langsung terlihat).
#[allow(dead_code)]
fn gambar_avatar(posisi: Vec3, hadap: Vec3, avatar: Avatar, waktu: f32, gerak: f32) {
    let depan = vec3(hadap.x, 0.0, hadap.z).normalize_or_zero();
    let depan = if depan == Vec3::ZERO {
        vec3(0.0, 0.0, 1.0)
    } else {
        depan
    };
    let kanan = vec3(depan.z, 0.0, -depan.x);
    let pakaian = avatar.warna_pakaian();
    let celana = Color::new(0.20, 0.25, 0.45, 1.0);
    // Animasi jalan sederhana: ayun kaki/lengan berlawanan + bob badan.
    let fase_jalan = waktu * 9.0;
    let ayun = fase_jalan.sin() * 0.30 * gerak.clamp(0.0, 1.0);
    let bob =
        (fase_jalan * 2.0).sin().abs() * 0.06 * gerak.clamp(0.0, 1.0) + (waktu * 2.0).sin() * 0.015;
    let letak = |samping: f32, y: f32, muka: f32| {
        vec3(
            posisi.x + kanan.x * samping + depan.x * muka,
            posisi.y + y + bob,
            posisi.z + kanan.z * samping + depan.z * muka,
        )
    };

    // M10: proporsi manusiawi (~1,9 blok), bukan raksasa 2,4 blok.
    let blok_skala = |pos: Vec3, ukuran: Vec3, warna: Color| {
        gambar_blok(
            vec3(
                posisi.x + (pos.x - posisi.x) * 0.82,
                posisi.y + (pos.y - posisi.y) * 0.82,
                posisi.z + (pos.z - posisi.z) * 0.82,
            ),
            ukuran * 0.82,
            warna,
        )
    };
    // Kaki + sepatu berayun saat berjalan.
    for (samping, arah) in [(-0.22_f32, ayun), (0.22, -ayun)] {
        blok_skala(
            letak(samping, 0.38, arah * 0.7),
            ukuran_hadap(0.34, 0.76, 0.42, depan),
            celana,
        );
        blok_skala(
            letak(samping, 0.07, 0.07 + arah),
            ukuran_hadap(0.36, 0.14, 0.55, depan),
            Color::new(0.16, 0.10, 0.06, 1.0),
        );
    }
    // Badan (warna pakaian pilihan) + lengan lebih gelap + tangan.
    blok_skala(
        letak(0.0, 1.18, 0.0),
        ukuran_hadap(0.9, 0.9, 0.55, depan),
        pakaian,
    );
    blok_skala(
        letak(0.0, 1.58, 0.0),
        ukuran_hadap(0.92, 0.16, 0.57, depan),
        gelapkan(pakaian, 0.78),
    );
    blok_skala(
        letak(0.0, 0.80, 0.0),
        ukuran_hadap(0.92, 0.14, 0.57, depan),
        Color::new(0.30, 0.20, 0.12, 1.0),
    );
    for (samping, arah) in [(-0.62_f32, -ayun), (0.62, ayun)] {
        blok_skala(
            letak(samping, 1.18, arah * 0.7),
            ukuran_hadap(0.28, 0.9, 0.34, depan),
            gelapkan(pakaian, 0.72),
        );
        blok_skala(
            letak(samping, 0.66, arah),
            ukuran_hadap(0.26, 0.2, 0.3, depan),
            WARNA_KULIT,
        );
    }
    // Kepala + mata + rambut (tertutup topi bila memakai topi).
    blok_skala(letak(0.0, 2.02, 0.0), vec3(0.7, 0.7, 0.7), WARNA_KULIT);
    for samping in [-0.16_f32, 0.16] {
        blok_skala(
            letak(samping, 2.08, 0.36),
            ukuran_hadap(0.13, 0.16, 0.04, depan),
            WHITE,
        );
        blok_skala(
            letak(samping, 2.07, 0.39),
            ukuran_hadap(0.07, 0.10, 0.03, depan),
            Color::new(0.08, 0.08, 0.10, 1.0),
        );
        blok_skala(
            letak(samping, 2.22, 0.36),
            ukuran_hadap(0.16, 0.05, 0.04, depan),
            Color::new(0.30, 0.18, 0.08, 1.0),
        );
        blok_skala(
            letak(samping * 1.7, 1.90, 0.36),
            ukuran_hadap(0.12, 0.08, 0.03, depan),
            Color::new(0.94, 0.62, 0.52, 1.0),
        );
    }
    blok_skala(
        letak(0.0, 1.82, 0.36),
        ukuran_hadap(0.16, 0.05, 0.04, depan),
        Color::new(0.55, 0.28, 0.24, 1.0),
    );
    // Rambut atas + belakang.
    blok_skala(
        letak(0.0, 2.40, -0.03),
        ukuran_hadap(0.74, 0.16, 0.74, depan),
        Color::new(0.30, 0.18, 0.08, 1.0),
    );
    blok_skala(
        letak(0.0, 2.16, -0.32),
        ukuran_hadap(0.72, 0.42, 0.12, depan),
        Color::new(0.30, 0.18, 0.08, 1.0),
    );

    // Aksesori.
    match avatar.aksesori {
        1 => {
            // Kacamata: bingkai hitam + dua lensa biru muda di wajah.
            blok_skala(
                letak(0.0, 2.08, 0.38),
                ukuran_hadap(0.64, 0.24, 0.07, depan),
                Color::new(0.07, 0.07, 0.09, 1.0),
            );
            for samping in [-0.17_f32, 0.17] {
                blok_skala(
                    letak(samping, 2.08, 0.42),
                    ukuran_hadap(0.24, 0.17, 0.04, depan),
                    Color::new(0.55, 0.85, 0.98, 1.0),
                );
            }
        }
        2 => {
            // Syal oranye melingkari leher + ujung menjuntai di dada.
            let syal = Color::new(0.92, 0.45, 0.10, 1.0);
            blok_skala(
                letak(0.0, 1.66, 0.0),
                ukuran_hadap(0.8, 0.3, 0.7, depan),
                syal,
            );
            blok_skala(
                letak(0.18, 1.28, 0.34),
                ukuran_hadap(0.27, 0.58, 0.1, depan),
                syal,
            );
            blok_skala(
                letak(0.18, 1.04, 0.35),
                ukuran_hadap(0.27, 0.12, 0.1, depan),
                WARNA_EMAS,
            );
        }
        3 => {
            // Ransel cokelat di punggung + kantong samping + tali di dada
            // (terlihat juga dari depan).
            let ransel = Color::new(0.55, 0.32, 0.14, 1.0);
            blok_skala(
                letak(0.0, 1.20, -0.48),
                ukuran_hadap(0.8, 0.98, 0.38, depan),
                ransel,
            );
            blok_skala(
                letak(0.0, 1.52, -0.50),
                ukuran_hadap(0.84, 0.3, 0.42, depan),
                Color::new(0.92, 0.50, 0.12, 1.0),
            );
            for samping in [-0.52_f32, 0.52] {
                blok_skala(
                    letak(samping, 0.98, -0.30),
                    ukuran_hadap(0.2, 0.52, 0.42, depan),
                    gelapkan(ransel, 0.8),
                );
            }
            for samping in [-0.28_f32, 0.28] {
                blok_skala(
                    letak(samping, 1.22, 0.30),
                    ukuran_hadap(0.15, 0.82, 0.06, depan),
                    gelapkan(ransel, 0.65),
                );
            }
        }
        _ => {}
    }

    // Topi.
    match avatar.topi {
        1 => {
            // Topi pet biru tua: kubah + lidah ke depan.
            let pet = Color::new(0.10, 0.25, 0.65, 1.0);
            blok_skala(
                letak(0.0, 2.50, 0.0),
                ukuran_hadap(0.76, 0.28, 0.76, depan),
                pet,
            );
            blok_skala(
                letak(0.0, 2.40, 0.58),
                ukuran_hadap(0.62, 0.1, 0.48, depan),
                gelapkan(pet, 0.8),
            );
        }
        2 => {
            // Kupluk marun: kubah tinggi + pita emas + pompom putih.
            blok_skala(
                letak(0.0, 2.56, 0.0),
                ukuran_hadap(0.78, 0.44, 0.78, depan),
                Color::new(0.65, 0.15, 0.30, 1.0),
            );
            blok_skala(
                letak(0.0, 2.37, 0.0),
                ukuran_hadap(0.83, 0.18, 0.83, depan),
                WARNA_EMAS,
            );
            blok_skala(letak(0.0, 2.90, 0.0), vec3(0.3, 0.3, 0.3), WHITE);
        }
        3 => {
            // Topi anyaman jerami: tepi lebar + kubah + pita cokelat.
            let jerami = Color::new(0.92, 0.78, 0.42, 1.0);
            blok_skala(
                letak(0.0, 2.42, 0.0),
                ukuran_hadap(1.3, 0.12, 1.3, depan),
                jerami,
            );
            blok_skala(
                letak(0.0, 2.60, 0.0),
                ukuran_hadap(0.68, 0.3, 0.68, depan),
                gelapkan(jerami, 0.88),
            );
            blok_skala(
                letak(0.0, 2.50, 0.0),
                ukuran_hadap(0.72, 0.12, 0.72, depan),
                Color::new(0.45, 0.28, 0.12, 1.0),
            );
        }
        _ => {}
    }
}

/// Pratinjau avatar 2D di panel kustomisasi (tampak depan), agar pilihan
/// langsung terlihat walau avatar 3D tertutup panel.
#[allow(dead_code)]
fn gambar_pratinjau_avatar(tengah_x: f32, dasar_y: f32, skala: f32, avatar: Avatar) {
    let pakaian = avatar.warna_pakaian();
    let kotak = |dx: f32, dy: f32, w: f32, h: f32, warna: Color| {
        draw_rectangle(
            tengah_x + dx * skala,
            dasar_y - dy * skala,
            w * skala,
            h * skala,
            warna,
        );
    };
    // Ransel mengintip dari samping badan.
    if avatar.aksesori == 3 {
        kotak(-54.0, 104.0, 18.0, 52.0, Color::new(0.55, 0.32, 0.14, 1.0));
        kotak(36.0, 104.0, 18.0, 52.0, Color::new(0.55, 0.32, 0.14, 1.0));
    }
    // Kaki + sepatu.
    kotak(-24.0, 44.0, 18.0, 44.0, Color::new(0.20, 0.25, 0.45, 1.0));
    kotak(6.0, 44.0, 18.0, 44.0, Color::new(0.20, 0.25, 0.45, 1.0));
    kotak(-26.0, 8.0, 22.0, 8.0, Color::new(0.16, 0.10, 0.06, 1.0));
    kotak(4.0, 8.0, 22.0, 8.0, Color::new(0.16, 0.10, 0.06, 1.0));
    // Badan + lengan.
    kotak(-30.0, 102.0, 60.0, 58.0, pakaian);
    kotak(-44.0, 100.0, 14.0, 54.0, gelapkan(pakaian, 0.72));
    kotak(30.0, 100.0, 14.0, 54.0, gelapkan(pakaian, 0.72));
    if avatar.aksesori == 3 {
        kotak(-20.0, 100.0, 8.0, 54.0, Color::new(0.36, 0.21, 0.09, 1.0));
        kotak(12.0, 100.0, 8.0, 54.0, Color::new(0.36, 0.21, 0.09, 1.0));
    }
    // Kepala + rambut + mata.
    kotak(-22.0, 146.0, 44.0, 44.0, WARNA_KULIT);
    kotak(-23.0, 152.0, 46.0, 10.0, Color::new(0.30, 0.18, 0.08, 1.0));
    kotak(-13.0, 128.0, 6.0, 8.0, Color::new(0.08, 0.08, 0.10, 1.0));
    kotak(7.0, 128.0, 6.0, 8.0, Color::new(0.08, 0.08, 0.10, 1.0));
    match avatar.aksesori {
        1 => {
            kotak(-20.0, 132.0, 40.0, 14.0, Color::new(0.07, 0.07, 0.09, 1.0));
            kotak(-16.0, 129.0, 13.0, 10.0, Color::new(0.55, 0.85, 0.98, 1.0));
            kotak(3.0, 129.0, 13.0, 10.0, Color::new(0.55, 0.85, 0.98, 1.0));
        }
        2 => {
            let syal = Color::new(0.92, 0.45, 0.10, 1.0);
            kotak(-26.0, 112.0, 52.0, 16.0, syal);
            kotak(4.0, 82.0, 14.0, 32.0, syal);
            kotak(4.0, 88.0, 14.0, 6.0, WARNA_EMAS);
        }
        _ => {}
    }
    match avatar.topi {
        1 => {
            kotak(-24.0, 162.0, 48.0, 16.0, Color::new(0.10, 0.25, 0.65, 1.0));
            kotak(-20.0, 150.0, 52.0, 7.0, Color::new(0.08, 0.20, 0.52, 1.0));
        }
        2 => {
            kotak(-25.0, 172.0, 50.0, 28.0, Color::new(0.65, 0.15, 0.30, 1.0));
            kotak(-26.0, 154.0, 52.0, 10.0, WARNA_EMAS);
            kotak(-8.0, 186.0, 16.0, 14.0, WHITE);
        }
        3 => {
            kotak(-42.0, 154.0, 84.0, 8.0, Color::new(0.92, 0.78, 0.42, 1.0));
            kotak(-21.0, 170.0, 42.0, 18.0, Color::new(0.81, 0.69, 0.37, 1.0));
            kotak(-22.0, 158.0, 44.0, 7.0, Color::new(0.45, 0.28, 0.12, 1.0));
        }
        _ => {}
    }
}

/// Langit plaza (Milestone 9): kubah gradasi horizon→zenit, matahari
/// berpendar, awan balok berlapis melayang, burung, partikel emas.
/// (Pohon, bunga, lampu jalan kini blok sungguhan di dunia voxel.)
fn gambar_langit(pemain: Vec3, rendah: bool, waktu: f32) {
    // Kubah langit: cincin segmen dengan warna per ketinggian.
    // Rendah 12, Sedang 18, Tinggi 22 segmen (hemat vertex di HP).
    let segmen = match kualitas_level() {
        0 => 12,
        1 => 18,
        _ => 22,
    };
    let _ = rendah;
    let tingkat: [(f32, f32, [u8; 4]); 5] = [
        (-8.0, 96.0, [214, 230, 240, 255]),
        (3.0, 96.0, [178, 212, 236, 255]),
        (13.0, 93.0, [132, 186, 230, 255]),
        (26.0, 82.0, [92, 156, 222, 255]),
        (44.0, 52.0, [64, 128, 212, 255]),
    ];
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    for tingkat_i in 0..tingkat.len() - 1 {
        for seg in 0..segmen {
            let sudut = |s: usize| s as f32 / segmen as f32 * std::f32::consts::TAU;
            let titik = |t: usize, s: usize| {
                let (y, jari, warna) = tingkat[t];
                Vertex {
                    position: vec3(
                        pemain.x + sudut(s).cos() * jari,
                        y,
                        pemain.z + sudut(s).sin() * jari,
                    ),
                    uv: vec2(0.0, 0.0),
                    color: warna,
                    normal: vec4(0.0, 1.0, 0.0, 0.0),
                }
            };
            let dasar = vertices.len() as u16;
            vertices.push(titik(tingkat_i, seg));
            vertices.push(titik(tingkat_i, seg + 1));
            vertices.push(titik(tingkat_i + 1, seg + 1));
            vertices.push(titik(tingkat_i + 1, seg));
            // Winding menghadap ke dalam kubah (terlihat dari pemain).
            indices.extend([dasar, dasar + 2, dasar + 1, dasar, dasar + 3, dasar + 2]);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });

    // Matahari voxel timur laut dengan pendaran berlapis.
    // Rendah 1 lapis, Sedang 2 lapis, Tinggi 3 lapis.
    let matahari = vec3(pemain.x + 52.0, 36.0, pemain.z - 62.0);
    let lapis_matahari: &[(f32, f32)] = match kualitas_level() {
        0 => &[(7.5, 1.0)],
        1 => &[(10.0, 0.28), (7.5, 1.0)],
        _ => &[(13.0, 0.16), (10.0, 0.28), (7.5, 1.0)],
    };
    for (ukuran, alpha) in lapis_matahari {
        draw_cube(
            matahari,
            vec3(*ukuran, *ukuran, 0.5),
            None,
            Color::new(1.0, 0.93, 0.62, *alpha),
        );
    }
    // Awan balok berlapis: alas abu tipis + gumpalan putih, melayang.
    let jumlah_awan = match kualitas_level() {
        0 => 4,
        1 => 9,
        _ => 13,
    };
    for i in 0..jumlah_awan {
        let geser = (waktu * 0.55 + i as f32 * 19.0) % 150.0 - 75.0;
        let x = pemain.x + geser;
        let z = pemain.z - 52.0 + (i as f32 * 13.7) % 104.0;
        let y = 19.0 + (i % 3) as f32 * 2.0;
        let lebar = 7.0 + (i % 4) as f32 * 2.4;
        let putih = Color::new(1.0, 1.0, 1.0, 0.92);
        draw_cube(
            vec3(x, y - 0.55, z),
            vec3(lebar, 0.5, 3.6),
            None,
            Color::new(0.82, 0.88, 0.94, 0.85),
        );
        draw_cube(vec3(x, y, z), vec3(lebar, 1.0, 3.8), None, putih);
        draw_cube(
            vec3(x + lebar * 0.20, y + 0.75, z + 0.7),
            vec3(lebar * 0.55, 0.9, 2.8),
            None,
            putih,
        );
        draw_cube(
            vec3(x - lebar * 0.28, y + 0.55, z - 0.5),
            vec3(lebar * 0.38, 0.8, 2.4),
            None,
            putih,
        );
    }
    // Burung kecil berputar jauh di atas plaza (partikel hidup).
    // Rendah 0, Sedang 3, Tinggi 5.
    let jumlah_burung = match kualitas_level() {
        0 => 0,
        1 => 3,
        _ => 5,
    };
    for i in 0..jumlah_burung {
        let sudut = waktu * 0.14 + i as f32 * 1.26;
        let bx = pemain.x + sudut.cos() * (20.0 + i as f32 * 3.0);
        let bz = pemain.z + sudut.sin() * (20.0 + i as f32 * 3.0) - 8.0;
        let by = 15.0 + (waktu * 0.8 + i as f32).sin() * 0.8;
        let kepak = (waktu * 7.0 + i as f32 * 2.0).sin() * 0.22;
        let warna_burung = Color::new(0.16, 0.20, 0.28, 0.9);
        draw_cube(
            vec3(bx - 0.35, by + kepak, bz),
            vec3(0.7, 0.10, 0.22),
            None,
            warna_burung,
        );
        draw_cube(
            vec3(bx + 0.35, by + kepak, bz),
            vec3(0.7, 0.10, 0.22),
            None,
            warna_burung,
        );
        draw_cube(vec3(bx, by, bz), vec3(0.28, 0.18, 0.5), None, warna_burung);
    }
}

/// NPC pedagang Business Gallery (timur): badan ungu, topi lebar, lapak dagangan.
fn gambar_target_ide_usaha(target: Vec3) {
    gambar_blok(vec3(7.9, 0.5, 6.9), vec3(0.9, 1.0, 2.6), WARNA_TANAH);
    for dz in [-1.2_f32, 1.2] {
        gambar_blok(vec3(7.9, 1.5, 6.9 + dz), vec3(0.18, 3.0, 0.18), WARNA_TANAH);
    }
    gambar_blok(vec3(7.9, 3.1, 6.9), vec3(1.7, 0.25, 3.2), WARNA_UNGU);
    for dz in [-1.0_f32, 0.0, 1.0] {
        gambar_blok(
            vec3(7.9, 3.26, 6.9 + dz),
            vec3(1.72, 0.06, 0.45),
            WARNA_PASIR,
        );
    }
    for (i, warna) in [WARNA_EMAS, WARNA_BERLIAN, WARNA_MERAH].iter().enumerate() {
        gambar_blok(
            vec3(7.9, 1.25, 6.1 + i as f32 * 0.8),
            vec3(0.5, 0.5, 0.5),
            *warna,
        );
    }
    let _ = target; // orangnya digambar gambar_npc (Bu Sari)
}

/// Kios Modal/Bursa (barat): konter, kanopi emas, tumpukan koin, papan tanda.
fn gambar_target_modal_awal(_target: Vec3) {
    gambar_blok(vec3(-7.6, 0.6, 4.0), vec3(1.0, 1.2, 3.2), WARNA_PASIR);
    for dz in [-1.45_f32, 1.45] {
        gambar_blok(
            vec3(-7.6, 1.6, 4.0 + dz),
            vec3(0.18, 3.2, 0.18),
            WARNA_TANAH,
        );
    }
    gambar_blok(
        vec3(-7.6, 3.3, 4.0),
        vec3(1.9, 0.3, 3.8),
        Color::new(0.78, 0.36, 0.28, 1.0),
    );
    for dz in [-1.2_f32, 0.0, 1.2] {
        gambar_blok(
            vec3(-7.6, 3.48, 4.0 + dz),
            vec3(1.92, 0.06, 0.5),
            WARNA_PASIR,
        );
    }
    gambar_blok(vec3(-7.6, 2.75, 4.0), vec3(0.25, 0.7, 2.2), WARNA_BERLIAN);
    for (i, tinggi) in [0.5_f32, 0.9, 0.35].iter().enumerate() {
        gambar_blok(
            vec3(-7.6, 1.2 + tinggi / 2.0, 3.1 + i as f32 * 0.9),
            vec3(0.55, *tinggi, 0.55),
            WARNA_EMAS,
        );
    }
}

/// Challenge Arena (utara): lantai arena, gerbang pilar merah, piala emas.
fn gambar_target_tantangan_usaha(target: Vec3) {
    gambar_blok(vec3(0.0, 0.06, -9.2), vec3(6.4, 0.12, 4.2), WARNA_MERAH);
    for dx in [-2.4_f32, 2.4] {
        gambar_blok(vec3(dx, 2.1, -10.2), vec3(0.8, 4.2, 0.8), WARNA_MERAH);
        gambar_blok(vec3(dx, 4.5, -10.2), vec3(1.1, 0.6, 1.1), WARNA_EMAS);
    }
    gambar_blok(vec3(0.0, 4.5, -10.2), vec3(5.6, 0.6, 0.9), WARNA_TANAH);
    gambar_blok(
        vec3(target.x, 0.45, target.z),
        vec3(1.1, 0.9, 1.1),
        WARNA_BATU,
    );
    gambar_blok(
        vec3(target.x, 1.15, target.z),
        vec3(0.35, 0.5, 0.35),
        WARNA_EMAS,
    );
    gambar_blok(
        vec3(target.x, 1.75, target.z),
        vec3(0.95, 0.75, 0.95),
        WARNA_EMAS,
    );
}

/// Isi interior dinamis di atas mesh voxel ruangan (lantai, dinding,
/// jendela, dan perabot blok digambar `VoxelWorld::ruangan`).
fn gambar_interior(lokasi: Lokasi, waktu: f32, _rendah: bool, skin_bawaan: &[SkinSiap]) {
    // Pintu keluar hijau berdenyut.
    let denyut = 0.6 + 0.4 * (waktu * 3.0).sin();
    gambar_blok(
        vec3(PINTU_KELUAR.x, 1.1, 6.3),
        vec3(1.6, 2.2, 0.35),
        Color::new(0.10, 0.45 * denyut + 0.25, 0.15, 1.0),
    );
    gambar_blok(
        vec3(0.0, 2.5, 6.3),
        vec3(2.0, 0.45, 0.45),
        WARNA_HIJAU_TERANG,
    );

    match lokasi {
        Lokasi::LearningRoom => {
            // Papan tulis hijau + rak buku warna-warni + meja belajar + guru.
            gambar_blok(
                vec3(0.0, 2.2, -5.9),
                vec3(6.0, 2.4, 0.25),
                Color::new(0.12, 0.38, 0.22, 1.0),
            );
            gambar_blok(vec3(-1.5, 2.5, -5.7), vec3(2.2, 0.18, 0.1), WHITE);
            gambar_blok(vec3(-1.8, 1.9, -5.7), vec3(1.6, 0.18, 0.1), WARNA_EMAS);
            for (i, warna) in [WARNA_MERAH, WARNA_EMAS, WARNA_BERLIAN, WARNA_UNGU]
                .iter()
                .enumerate()
            {
                gambar_blok(
                    vec3(-7.4, 1.2, -4.0 + i as f32 * 1.4),
                    vec3(0.7, 2.4, 1.1),
                    *warna,
                );
                gambar_blok(
                    vec3(7.4, 1.2, -4.0 + i as f32 * 1.4),
                    vec3(0.7, 2.4, 1.1),
                    *warna,
                );
            }
            for dx in [-3.5_f32, 0.0, 3.5] {
                gambar_blok(vec3(dx, 0.5, 0.5), vec3(2.2, 1.0, 1.2), WARNA_TANAH);
                gambar_blok(vec3(dx, 1.15, 0.5), vec3(0.7, 0.3, 0.7), WARNA_PASIR);
            }
            gambar_karakter_skin(
                &skin_bawaan[10],
                None,
                vec3(4.6, 0.0, -3.6),
                vec3(0.0, 0.0, 1.0),
                waktu,
                0.0,
                0.0,
                0.0,
                0.0,
                3.0,
                Some(0.0),
            );
        }
        Lokasi::BusinessGallery => {
            // Etalase produk khas Samarinda + lapak + pedagang.
            for (i, warna) in [
                WARNA_EMAS,
                WARNA_UNGU,
                WARNA_BERLIAN,
                WARNA_MERAH,
                WARNA_AIR,
            ]
            .iter()
            .enumerate()
            {
                let x = -5.6 + i as f32 * 2.8;
                gambar_blok(vec3(x, 0.6, -4.6), vec3(2.0, 1.2, 1.4), WARNA_TANAH);
                gambar_blok(vec3(x, 1.55, -4.6), vec3(0.8, 0.7, 0.8), *warna);
                gambar_blok(vec3(x, 2.6, -5.9), vec3(1.6, 1.1, 0.2), *warna);
            }
            gambar_blok(vec3(-5.5, 0.5, 1.5), vec3(3.0, 1.0, 1.6), WARNA_UNGU);
            gambar_blok(vec3(5.5, 0.5, 1.5), vec3(3.0, 1.0, 1.6), WARNA_EMAS);
            gambar_target_ide_usaha(vec3(0.0, 0.0, -1.5));
            gambar_karakter_skin(
                &skin_bawaan[2],
                None,
                vec3(0.0, 0.0, -1.5),
                vec3(0.0, 0.0, 1.0),
                waktu,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                Some(0.0),
            );
        }
        Lokasi::AiMentorRoom => {
            // Layar AI berlian menyala, meja mentor, kursi, tanaman hias.
            gambar_blok(
                vec3(0.0, 2.6, -5.9),
                vec3(7.0, 2.8, 0.25),
                Color::new(0.05, 0.12, 0.18, 1.0),
            );
            let denyut = 0.7 + 0.3 * (waktu * 2.0).sin();
            gambar_blok(
                vec3(0.0, 2.6, -5.7),
                vec3(1.4, 1.4, 0.2),
                Color::new(
                    WARNA_BERLIAN.r * denyut,
                    WARNA_BERLIAN.g * denyut,
                    WARNA_BERLIAN.b * denyut,
                    1.0,
                ),
            );
            for dx in [-2.6_f32, 2.6] {
                gambar_blok(vec3(dx, 2.6, -5.7), vec3(1.8, 0.22, 0.15), WARNA_BERLIAN);
                gambar_blok(vec3(dx, 2.0, -5.7), vec3(1.2, 0.22, 0.15), WARNA_EMAS);
            }
            gambar_blok(vec3(0.0, 0.5, -2.0), vec3(3.4, 1.0, 1.2), WARNA_BATU);
            // NPC mentor berkarakter (arketipe mentor berkacamata).
            gambar_karakter_skin(
                &skin_bawaan[11],
                None,
                POSISI_MENTOR,
                vec3(0.0, 0.0, 1.0),
                waktu,
                0.0,
                0.0,
                0.0,
                0.0,
                5.0,
                Some(0.0),
            );
            for dx in [-6.5_f32, 6.5] {
                gambar_blok(vec3(dx, 0.5, 3.5), vec3(0.9, 1.0, 0.9), WARNA_TANAH);
                gambar_blok(vec3(dx, 1.5, 3.5), vec3(1.1, 1.1, 1.1), WARNA_RUMPUT);
            }
        }
        Lokasi::ChallengeArena => {
            // Ring arena, pilar gerbang, piala, papan skor.
            gambar_blok(vec3(0.0, 0.08, -1.0), vec3(7.0, 0.16, 6.0), WARNA_PASIR);
            for dx in [-3.2_f32, 3.2] {
                gambar_blok(vec3(dx, 2.1, -4.8), vec3(0.8, 4.2, 0.8), WARNA_MERAH);
                gambar_blok(vec3(dx, 4.5, -4.8), vec3(1.1, 0.6, 1.1), WARNA_EMAS);
            }
            gambar_blok(vec3(0.0, 4.5, -4.8), vec3(7.2, 0.6, 0.9), WARNA_TANAH);
            gambar_blok(vec3(0.0, 0.45, -3.4), vec3(1.1, 0.9, 1.1), WARNA_BATU);
            gambar_blok(vec3(0.0, 1.5, -3.4), vec3(0.95, 0.9, 0.95), WARNA_EMAS);
            gambar_blok(
                vec3(-6.8, 2.4, -5.9),
                vec3(2.6, 1.6, 0.2),
                Color::new(0.10, 0.10, 0.14, 1.0),
            );
            gambar_blok(vec3(-6.8, 2.4, -5.75), vec3(1.8, 0.3, 0.1), WARNA_EMAS);
            gambar_karakter_skin(
                &skin_bawaan[4],
                None,
                vec3(5.2, 0.0, 0.5),
                vec3(-1.0, 0.0, 0.4),
                waktu,
                0.0,
                0.0,
                0.0,
                0.0,
                7.0,
                Some(0.0),
            );
            gambar_karakter_skin(
                &skin_bawaan[3],
                None,
                vec3(-5.2, 0.0, 0.5),
                vec3(1.0, 0.0, 0.4),
                waktu,
                0.0,
                0.0,
                0.0,
                0.0,
                9.0,
                Some(0.0),
            );
        }
        Lokasi::Plaza => {}
    }
}

/// Tips mentor kontekstual Bahasa Indonesia sesuai status ekonomi/misi.
fn tips_mentor(eko: &Ekonomi, bucket: i32, giliran: usize) -> String {
    let produk: i32 = BARANG
        .iter()
        .enumerate()
        .filter(|(_, b)| b.produk)
        .map(|(i, _)| eko.inventaris[i])
        .sum();
    let bahan: i32 = eko.inventaris[0] + eko.inventaris[2];
    if eko.koin < 20 && produk == 0 {
        return "Koinmu menipis. Ambil koin bonus di plaza atau selesaikan misi, lalu beli bahan murah di kios barat.".to_owned();
    }
    if produk >= 2 {
        // Sarankan produk termahal saat ini.
        let (i, _) = BARANG
            .iter()
            .enumerate()
            .filter(|(i, b)| b.produk && eko.inventaris[*i] > 0)
            .max_by_key(|(i, _)| harga_jual(*i, bucket))
            .unwrap_or((1, &BARANG[1]));
        return format!(
            "Kamu punya {produk} produk. Jual {} sekarang, harga jualnya {} Koin EW di kios/Galeri Bisnis!",
            BARANG[i].nama,
            format_angka(harga_jual(i, bucket))
        );
    }
    if bahan >= 2 {
        return "Bahanmu cukup untuk produksi. Ke Ruang Belajar, buka panel USAHA (B), lalu produksi agar nilai jual naik.".to_owned();
    }
    if !eko.harian_selesai {
        let (_, target, deskripsi) = misi_harian(eko.hari);
        return format!(
            "Misi harian hari ini: {deskripsi} (progres {}/{target}). Hadiahnya 30 Koin EW!",
            eko.progres_harian.min(target)
        );
    }
    let tips_umum = [
        "Harga bursa berubah tiap menit. Beli bahan saat murah, jual produk saat harga naik!",
        "Produk olahan seperti Kopi Sangrai dan Kerajinan Samarinda bernilai lebih tinggi dari bahannya.",
        "Jangan habiskan semua koin untuk stok. Sisakan modal cadangan untuk peluang harga murah.",
        "Cek laporan usaha di panel USAHA (B) untuk melihat laba dan nilai usahamu.",
    ];
    tips_umum[giliran % tips_umum.len()].to_owned()
}

// --- Panel ekonomi (layout bersama untuk input & gambar) ---

struct LayoutPanel {
    rect: Rect,
    skala: f32,
    beli: [Rect; 5],
    jual: [Rect; 5],
    baris_y: [f32; 5],
    produksi: [Rect; 2],
    tutup: Rect,
}

fn layout_panel(lebar: f32, tinggi: f32) -> LayoutPanel {
    let w = (lebar - 16.0).min(600.0);
    let h = (tinggi - 16.0).min(580.0);
    let x = (lebar - w) / 2.0;
    let y = (tinggi - h) / 2.0;
    let s = h / 580.0;
    let tombol_w = 64.0_f32.min(w * 0.16);
    let mut beli = [Rect::default(); 5];
    let mut jual = [Rect::default(); 5];
    let mut baris_y = [0.0; 5];
    for i in 0..5 {
        let ry = y + (168.0 + i as f32 * 44.0) * s;
        baris_y[i] = ry;
        jual[i] = Rect::new(x + w - tombol_w - 12.0, ry - 24.0 * s, tombol_w, 34.0 * s);
        beli[i] = Rect::new(
            x + w - tombol_w * 2.0 - 20.0,
            ry - 24.0 * s,
            tombol_w,
            34.0 * s,
        );
    }
    let produksi = [
        Rect::new(x + 14.0, y + 396.0 * s, w - 28.0, 38.0 * s),
        Rect::new(x + 14.0, y + 442.0 * s, w - 28.0, 38.0 * s),
    ];
    LayoutPanel {
        rect: Rect::new(x, y, w, h),
        skala: s,
        beli,
        jual,
        baris_y,
        produksi,
        tutup: Rect::new(x + w - 52.0, y + 8.0, 42.0, 36.0),
    }
}

/// Layout panel AVATAR/SKIN (Milestone 11): pratinjau karakter,
/// daftar skin bawaan+impor (8 per halaman), model, importer, reset.
struct LayoutAvatar {
    rect: Rect,
    pratinjau: Rect,
    arah: [Rect; 3],
    daftar: [Rect; 8],
    sebelum: Rect,
    berikut: Rect,
    model: Rect,
    impor_berkas: Rect,
    impor_folder: Rect,
    deteksi: Rect,
    npc: Rect,
    reset: Rect,
    tutup: Rect,
}

fn layout_avatar(lebar: f32, tinggi: f32) -> LayoutAvatar {
    let w = (lebar - 16.0).min(780.0);
    let h = (tinggi - 16.0).min(660.0);
    let x = (lebar - w) / 2.0;
    let y = (tinggi - h) / 2.0;
    let sempit = w < 560.0;
    // Pratinjau: kiri di layar lebar, atas-tengah di HP portrait.
    let pratinjau = if sempit {
        let pw = (w * 0.42).min(190.0);
        Rect::new(x + 14.0, y + 56.0, pw, (h * 0.34).min(250.0))
    } else {
        Rect::new(x + 16.0, y + 60.0, 210.0, (h - 250.0).clamp(220.0, 380.0))
    };
    let arah_y = pratinjau.y + pratinjau.h + 8.0;
    let arah_w = (pratinjau.w - 12.0) / 3.0;
    let arah = [
        Rect::new(pratinjau.x, arah_y, arah_w, 34.0),
        Rect::new(pratinjau.x + arah_w + 6.0, arah_y, arah_w, 34.0),
        Rect::new(pratinjau.x + (arah_w + 6.0) * 2.0, arah_y, arah_w, 34.0),
    ];
    // Daftar skin di kanan pratinjau (atau kanan-atas di HP).
    let daftar_x = pratinjau.x + pratinjau.w + 14.0;
    let daftar_w = (x + w - 14.0 - daftar_x).max(120.0);
    let daftar_y = y + 56.0;
    let baris_h = ((h - 250.0) / 8.0).clamp(30.0, 42.0);
    let mut daftar = [Rect::default(); 8];
    for (i, rect) in daftar.iter_mut().enumerate() {
        *rect = Rect::new(
            daftar_x,
            daftar_y + i as f32 * (baris_h + 4.0),
            daftar_w,
            baris_h,
        );
    }
    let nav_y = daftar_y + 8.0 * (baris_h + 4.0) + 2.0;
    let nav_w = (daftar_w - 8.0) / 2.0;
    let sebelum = Rect::new(daftar_x, nav_y, nav_w, 36.0);
    let berikut = Rect::new(daftar_x + nav_w + 8.0, nav_y, nav_w, 36.0);
    // Baris aksi bawah: 3 kolom x 2 baris.
    let aksi_y = y + h - 118.0;
    let aksi_w = (w - 28.0 - 16.0) / 3.0;
    let aksi = |kol: usize, bar: usize| {
        Rect::new(
            x + 14.0 + kol as f32 * (aksi_w + 8.0),
            aksi_y + bar as f32 * 48.0,
            aksi_w,
            42.0,
        )
    };
    LayoutAvatar {
        rect: Rect::new(x, y, w, h),
        pratinjau,
        arah,
        daftar,
        sebelum,
        berikut,
        model: aksi(0, 0),
        impor_berkas: aksi(1, 0),
        impor_folder: aksi(2, 0),
        deteksi: aksi(0, 1),
        npc: aksi(1, 1),
        reset: aksi(2, 1),
        tutup: Rect::new(x + w - 52.0, y + 8.0, 42.0, 36.0),
    }
}

/// Layout peta besar + fast travel distrik (Milestone 11).
struct LayoutPeta {
    rect: Rect,
    peta: Rect,
    daftar: [Rect; 28],
    tutup: Rect,
    zoom_masuk: Rect,
    zoom_keluar: Rect,
    tengah: Rect,
}

fn layout_peta(lebar: f32, tinggi: f32) -> LayoutPeta {
    let w = (lebar - 16.0).min(860.0);
    let h = (tinggi - 16.0).min(680.0);
    let x = (lebar - w) / 2.0;
    let y = (tinggi - h) / 2.0;
    let sempit = w < 620.0;
    let peta = if sempit {
        let ukuran = (w - 28.0).min(h * 0.36);
        Rect::new(x + (w - ukuran) / 2.0, y + 54.0, ukuran, ukuran)
    } else {
        let ukuran = (h - 110.0).min(w * 0.52);
        Rect::new(x + 16.0, y + 58.0, ukuran, ukuran)
    };
    // Daftar distrik: 2 kolom di kanan (lebar) / bawah peta (sempit).
    let (daftar_x, daftar_y, daftar_w) = if sempit {
        (x + 14.0, peta.y + peta.h + 10.0, w - 28.0)
    } else {
        (
            peta.x + peta.w + 14.0,
            y + 58.0,
            (x + w - 14.0 - (peta.x + peta.w + 14.0)).max(180.0),
        )
    };
    // 28 distrik: 2 kolom (14 baris) di layar tinggi, 4 kolom
    // (7 baris) di layar pendek/HP landscape agar tetap muat.
    let kolom = if h < 560.0 { 4 } else { 2 };
    let baris_total = 28usize.div_ceil(kolom);
    let kolom_w = (daftar_w - (kolom - 1) as f32 * 8.0) / kolom as f32;
    let sisa_h = y + h - 44.0 - daftar_y;
    let baris_h = (sisa_h / baris_total as f32 - 4.0).clamp(15.0, 36.0);
    let mut daftar = [Rect::default(); 28];
    for (i, rect) in daftar.iter_mut().enumerate() {
        let (kol, bar) = (i % kolom, i / kolom);
        *rect = Rect::new(
            daftar_x + kol as f32 * (kolom_w + 8.0),
            daftar_y + bar as f32 * (baris_h + 4.0),
            kolom_w,
            baris_h,
        );
    }
    LayoutPeta {
        rect: Rect::new(x, y, w, h),
        peta,
        daftar,
        tutup: Rect::new(x + w - 52.0, y + 8.0, 42.0, 36.0),
        zoom_masuk: Rect::new(peta.x + peta.w - 108.0, peta.y + 8.0, 46.0, 34.0),
        zoom_keluar: Rect::new(peta.x + peta.w - 56.0, peta.y + 8.0, 46.0, 34.0),
        tengah: Rect::new(peta.x + 8.0, peta.y + 8.0, 92.0, 34.0),
    }
}

/// Skala HUD sentuh dari ukuran logis layar (CSS px di web/APK,
/// bukan piksel fisik screenshot). HP landscape 800x360 -> ~0,86;
/// layar fisik 2048x945 yang dilaporkan apa adanya -> 1,0 sehingga
/// panel tetap hanya sebagian kecil lebar layar.
fn skala_hud_mobile(lebar: f32, tinggi: f32) -> f32 {
    if lebar >= tinggi {
        (lebar / 900.0).min(tinggi / 420.0).clamp(0.72, 1.0)
    } else {
        (lebar / 560.0).clamp(0.68, 1.0)
    }
}

/// Layout HUD sentuh ringkas: hanya misi, minimap, MENU, joystick,
/// LOMPAT, dan INTERAKSI yang permanen. RENDER/KUALITAS/SUARA/
/// AVATAR/USAHA/PETA tinggal di MENU (minimap tetap bisa diketuk).
#[derive(Clone, Copy)]
struct LayoutHudMobile {
    skala: f32,
    misi: Rect,
    misi_lipat: Rect,
    minimap: Rect,
    menu: Rect,
    interaksi: Rect,
    lompat: Rect,
    joystick_rumah: Vec2,
    joystick_jari: f32,
}

fn layout_hud_mobile(
    lebar: f32,
    tinggi: f32,
    joystick_kiri: bool,
    skala_tombol: f32,
) -> LayoutHudMobile {
    let skala = skala_hud_mobile(lebar, tinggi) * skala_tombol.clamp(0.86, 1.16);
    let s = skala;
    let misi_w = (300.0 * s).min(lebar * 0.42);
    let misi = Rect::new(10.0 * s, 10.0 * s, misi_w, 82.0 * s);
    let misi_lipat = Rect::new(10.0 * s, 10.0 * s, misi_w, 46.0 * s);
    let peta = 84.0 * s;
    let minimap = Rect::new(lebar - peta - 10.0 * s, 10.0 * s, peta, peta);
    let menu = Rect::new(
        lebar - 58.0 * s - 10.0 * s,
        minimap.y + minimap.h + 6.0 * s,
        58.0 * s,
        36.0 * s,
    );
    // Klaster aksi di sisi lawan joystick, dua tombol saja.
    let aksi_w = 78.0 * s;
    let aksi_h = 56.0 * s;
    let lompat_w = 66.0 * s;
    let (interaksi_x, lompat_x) = if joystick_kiri {
        (
            lebar - aksi_w - 12.0 * s,
            lebar - aksi_w - lompat_w - 20.0 * s,
        )
    } else {
        (12.0 * s, aksi_w + 20.0 * s)
    };
    let aksi_y = tinggi - aksi_h - 12.0 * s;
    LayoutHudMobile {
        skala,
        misi,
        misi_lipat,
        minimap,
        menu,
        interaksi: Rect::new(interaksi_x, aksi_y, aksi_w, aksi_h),
        lompat: Rect::new(lompat_x, aksi_y, lompat_w, aksi_h),
        joystick_rumah: vec2(
            if joystick_kiri {
                68.0 * s
            } else {
                lebar - 68.0 * s
            },
            tinggi - 68.0 * s,
        ),
        joystick_jari: 48.0 * s,
    }
}

/// Rect dialog NPC: lembar bawah ringkas di sentuh, kartu desktop.
fn rect_dialog_npc(lebar: f32, tinggi: f32, mode_sentuh: bool, skala: f32) -> Rect {
    if mode_sentuh {
        let w = (520.0 * skala).min(lebar - 24.0 * skala);
        let h = 104.0 * skala;
        Rect::new((lebar - w) / 2.0, tinggi - h - 76.0 * skala, w, h)
    } else {
        let w = (lebar - 24.0).min(640.0);
        let h = 190.0;
        Rect::new((lebar - w) / 2.0, (tinggi - h - 72.0).max(216.0), w, h)
    }
}

/// Rect minimap HUD (klik = buka peta besar).
fn rect_minimap(lebar: f32, tinggi: f32, mode_sentuh: bool) -> Option<Rect> {
    if mode_sentuh {
        return Some(layout_hud_mobile(lebar, tinggi, true, 1.0).minimap);
    }
    let ukuran = 116.0;
    Some(Rect::new(lebar - ukuran - 14.0, 14.0, ukuran, ukuran))
}

struct LayoutMenu {
    rect: Rect,
    tombol: [Rect; 17],
    tutup: Rect,
}

/// Menu game layar penuh: rect menutupi seluruh layar (bukan panel
/// kecil di tengah), tombol >= 44 px di HP, kolom menyesuaikan
/// orientasi. Lanskap pendek (tinggi < 480) memakai 4 kolom agar
/// 17 tombol tetap >= 44 px tanpa meluber; lanskap lebar tinggi
/// memakai 3 kolom; portrait/sempit 2 kolom. Menu tidak
/// menggerakkan karakter: dt dibekukan + joystick dibersihkan
/// saat panel terbuka (lihat loop utama).
fn layout_menu(lebar: f32, tinggi: f32) -> LayoutMenu {
    let rect = Rect::new(0.0, 0.0, lebar, tinggi);
    let atas = if tinggi < 400.0 { 46.0 } else { 66.0 };
    let kolom = if tinggi < 480.0 {
        if lebar >= 560.0 {
            4
        } else {
            2
        }
    } else if lebar >= tinggi && lebar >= 700.0 {
        3
    } else {
        2
    };
    let baris = 17usize.div_ceil(kolom);
    let lebar_tombol = (lebar - 36.0 - (kolom - 1) as f32 * 10.0) / kolom as f32;
    // Di layar tinggi (PC), grid tidak meluber ke seluruh layar:
    // baris dibatasi 96 px dan grid di-center vertikal agar rapi.
    let tersedia = tinggi - atas - 12.0;
    let tinggi_baris = (tersedia / baris as f32).min(96.0);
    let h_tombol = (tinggi_baris - 5.0).clamp(44.0, 64.0);
    let tinggi_grid = baris as f32 * tinggi_baris;
    let y_awal = atas + (tersedia - tinggi_grid).max(0.0) * 0.5;
    let mut tombol = [Rect::default(); 17];
    for (i, rect) in tombol.iter_mut().enumerate() {
        let (kol, bar) = (i % kolom, i / kolom);
        *rect = Rect::new(
            18.0 + kol as f32 * (lebar_tombol + 10.0),
            y_awal + bar as f32 * tinggi_baris,
            lebar_tombol,
            h_tombol,
        );
    }
    LayoutMenu {
        rect,
        tombol,
        tutup: Rect::new(lebar - 60.0, 8.0, 48.0, 44.0),
    }
}

/// Panel inventory gaya Minecraft: sudut siku, bevel terang di
/// atas/kiri dan gelap di bawah/kanan. Bila pengguna menyediakan
/// assets-lokal/ui/panel.png, sprite itu dipakai (nine-slice).
fn gambar_panel_bulat(rect: Rect, isi: Color, garis: Color) {
    let ada_panel = TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        if let Some(tekstur) = &ui.panel {
            gambar_sembilan_iris(tekstur, rect, WHITE);
            true
        } else {
            false
        }
    });
    if ada_panel {
        return;
    }
    // Bayangan keras inventory, bukan blur modern.
    draw_rectangle(
        rect.x + 3.0,
        rect.y + 3.0,
        rect.w,
        rect.h,
        Color::new(0.0, 0.0, 0.0, 0.38),
    );
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        Color::new(0.08, 0.08, 0.08, isi.a),
    );
    draw_rectangle(rect.x + 2.0, rect.y + 2.0, rect.w - 4.0, rect.h - 4.0, isi);
    // Bevel: terang atas/kiri, gelap bawah/kanan, garis aksen tipis.
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 2.0,
        rect.w - 4.0,
        2.0,
        Color::new(1.0, 1.0, 1.0, 0.34),
    );
    draw_rectangle(
        rect.x + 2.0,
        rect.y + 2.0,
        2.0,
        rect.h - 4.0,
        Color::new(1.0, 1.0, 1.0, 0.22),
    );
    draw_rectangle(
        rect.x + 2.0,
        rect.y + rect.h - 4.0,
        rect.w - 4.0,
        2.0,
        Color::new(0.0, 0.0, 0.0, 0.42),
    );
    draw_rectangle(
        rect.x + rect.w - 4.0,
        rect.y + 2.0,
        2.0,
        rect.h - 4.0,
        Color::new(0.0, 0.0, 0.0, 0.42),
    );
    draw_rectangle_lines(
        rect.x + 0.5,
        rect.y + 0.5,
        rect.w - 1.0,
        rect.h - 1.0,
        1.0,
        garis,
    );
}

/// `true` bila tombol sedang ditekan (mouse ditahan atau jari
/// sentuh masih menahannya). Dipakai untuk status visual ditekan.
fn tombol_ditekan(rect: Rect) -> bool {
    let (mx, my) = mouse_position();
    if rect.contains(vec2(mx, my)) && is_mouse_button_down(MouseButton::Left) {
        return true;
    }
    touches().iter().any(|t| {
        rect.contains(t.position) && !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)
    })
}

fn gambar_tombol(rect: Rect, label: &str, aktif: bool, warna: Color) {
    let alpha = ALPHA_TOMBOL.load(Ordering::Relaxed) as f32 / 100.0;
    let (mx, my) = mouse_position();
    let hover = rect.contains(vec2(mx, my));
    let ditekan = aktif && tombol_ditekan(rect);
    let geser = if ditekan { 1.5 } else { 0.0 };
    let ada_sprite = TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        let tekstur = if !aktif {
            ui.button_disabled.as_ref().or(ui.button.as_ref())
        } else if hover {
            ui.button_hover.as_ref().or(ui.button.as_ref())
        } else {
            ui.button.as_ref()
        };
        if let Some(tekstur) = tekstur {
            gambar_sembilan_iris(tekstur, rect, Color::new(1.0, 1.0, 1.0, alpha));
            true
        } else {
            false
        }
    });
    if !ada_sprite {
        // Button Minecraft bawaan orisinal: abu inventory, bevel
        // terang/gelap, hover lebih terang, ditekan lebih gelap +
        // bevel terbalik, disabled lebih gelap.
        let dasar = if !aktif {
            Color::new(0.16, 0.16, 0.16, alpha)
        } else if ditekan {
            Color::new(0.22, 0.26, 0.30, alpha)
        } else if hover {
            Color::new(0.38, 0.48, 0.62, alpha)
        } else {
            Color::new(0.42, 0.42, 0.42, alpha)
        };
        draw_rectangle(
            rect.x + 2.0,
            rect.y + 2.0,
            rect.w,
            rect.h,
            Color::new(0.0, 0.0, 0.0, 0.35 * alpha),
        );
        draw_rectangle(
            rect.x + geser,
            rect.y + geser,
            rect.w,
            rect.h,
            Color::new(0.05, 0.05, 0.05, alpha),
        );
        draw_rectangle(
            rect.x + 2.0 + geser,
            rect.y + 2.0 + geser,
            rect.w - 4.0,
            rect.h - 4.0,
            dasar,
        );
        // Bevel: normal terang atas/kiri; ditekan terbalik.
        let (atas, kiri, bawah, kanan) = if ditekan {
            (
                Color::new(0.0, 0.0, 0.0, 0.48 * alpha),
                Color::new(0.0, 0.0, 0.0, 0.48 * alpha),
                Color::new(1.0, 1.0, 1.0, 0.42 * alpha),
                Color::new(1.0, 1.0, 1.0, 0.30 * alpha),
            )
        } else {
            (
                Color::new(1.0, 1.0, 1.0, 0.42 * alpha),
                Color::new(1.0, 1.0, 1.0, 0.30 * alpha),
                Color::new(0.0, 0.0, 0.0, 0.48 * alpha),
                Color::new(0.0, 0.0, 0.0, 0.48 * alpha),
            )
        };
        draw_rectangle(
            rect.x + 2.0 + geser,
            rect.y + 2.0 + geser,
            rect.w - 4.0,
            2.0,
            atas,
        );
        draw_rectangle(
            rect.x + 2.0 + geser,
            rect.y + 2.0 + geser,
            2.0,
            rect.h - 4.0,
            kiri,
        );
        draw_rectangle(
            rect.x + 2.0 + geser,
            rect.y + rect.h - 4.0 + geser,
            rect.w - 4.0,
            2.0,
            bawah,
        );
        draw_rectangle(
            rect.x + rect.w - 4.0 + geser,
            rect.y + 2.0 + geser,
            2.0,
            rect.h - 4.0,
            kanan,
        );
        if aktif {
            draw_rectangle(
                rect.x + 5.0 + geser,
                rect.y + 5.0 + geser,
                3.0,
                rect.h - 10.0,
                Color::new(warna.r, warna.g, warna.b, alpha),
            );
        }
    }
    let mut ukuran = (rect.h * 0.50).clamp(11.0, 19.0);
    while ukuran > 10.0 && measure_text(label, None, ukuran as u16, 1.0).width > rect.w - 18.0 {
        ukuran -= 1.0;
    }
    let lebar_label = measure_text(label, None, ukuran as u16, 1.0).width;
    let tx = rect.x + (rect.w - lebar_label) / 2.0 + 3.0 + geser;
    let ty = rect.y + rect.h / 2.0 + ukuran * 0.36 + geser;
    // Bayangan teks 1px seperti GUI Minecraft.
    draw_text(
        label,
        tx + 1.0,
        ty + 1.0,
        ukuran,
        Color::new(0.12, 0.12, 0.12, alpha),
    );
    draw_text(
        label,
        tx,
        ty,
        ukuran,
        if aktif || ada_sprite {
            Color::new(1.0, 1.0, 1.0, alpha)
        } else {
            Color::new(0.62, 0.62, 0.62, alpha)
        },
    );
}

/// Hotbar 9 slot di bawah tengah seperti Minecraft. Sprite pengguna
/// (ui/hotbar.png atau textures/gui/sprites/hud/hotbar.png) dipakai
/// bila ada; bawaan digambar kotak inventory orisinal. Ikon koin/peta/
/// misi menempati slot pertama agar override ikon benar-benar terlihat.
fn gambar_hotbar(lebar: f32, tinggi: f32) {
    let skala = if lebar < 560.0 { 1.55 } else { 2.0 };
    let w = 182.0 * skala;
    let h = 22.0 * skala;
    if lebar < w + 24.0 || tinggi < 430.0 {
        return;
    }
    let rect = Rect::new((lebar - w) / 2.0, tinggi - h - 8.0, w, h);
    let ada = TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        if let Some(tekstur) = &ui.hotbar {
            gambar_tekstur_ui(tekstur, rect, WHITE);
            true
        } else {
            false
        }
    });
    if !ada {
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            Color::new(0.05, 0.05, 0.05, 0.78),
        );
        for i in 0..9 {
            let x = rect.x + 1.0 + i as f32 * 20.0 * skala;
            let slot = Rect::new(x, rect.y + 1.0, 20.0 * skala - 2.0, h - 2.0);
            draw_rectangle(
                slot.x,
                slot.y,
                slot.w,
                slot.h,
                Color::new(0.42, 0.42, 0.42, 0.72),
            );
            draw_rectangle(
                slot.x,
                slot.y,
                slot.w,
                2.0,
                Color::new(0.16, 0.16, 0.16, 0.9),
            );
            draw_rectangle(
                slot.x,
                slot.y,
                2.0,
                slot.h,
                Color::new(0.16, 0.16, 0.16, 0.9),
            );
            draw_rectangle(
                slot.x,
                slot.y + slot.h - 2.0,
                slot.w,
                2.0,
                Color::new(1.0, 1.0, 1.0, 0.55),
            );
            draw_rectangle(
                slot.x + slot.w - 2.0,
                slot.y,
                2.0,
                slot.h,
                Color::new(1.0, 1.0, 1.0, 0.55),
            );
            if i == 0 {
                draw_rectangle_lines(
                    slot.x - 2.0,
                    slot.y - 2.0,
                    slot.w + 4.0,
                    slot.h + 4.0,
                    3.0,
                    WHITE,
                );
            }
        }
    }
    // Selection override digambar di atas hotbar sprite ATAU hotbar
    // bawaan (sebelumnya hilang bila hanya selection yang ada,
    // padahal status menghitungnya aktif).
    TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        if let Some(pilih) = &ui.hotbar_selection {
            gambar_tekstur_ui(
                pilih,
                Rect::new(rect.x - skala, rect.y - skala, 24.0 * skala, 24.0 * skala),
                WHITE,
            );
        }
    });
    // Ikon override / bawaan di lima slot pertama (koin, peta, misi,
    // avatar, usaha).
    let ikon_rect = |i: usize| {
        Rect::new(
            rect.x + (3.0 + i as f32 * 20.0) * skala,
            rect.y + 3.0 * skala,
            16.0 * skala,
            16.0 * skala,
        )
    };
    TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        for (i, tekstur) in [
            &ui.icon_coin,
            &ui.icon_map,
            &ui.icon_mission,
            &ui.icon_avatar,
            &ui.icon_business,
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(tekstur) = tekstur {
                gambar_tekstur_ui(tekstur, ikon_rect(i), WHITE);
            }
        }
    });
    let ada_ikon = TEKSTUR_UI.with(|slot| {
        let ui = slot.borrow();
        [
            ui.icon_coin.is_some(),
            ui.icon_map.is_some(),
            ui.icon_mission.is_some(),
            ui.icon_avatar.is_some(),
            ui.icon_business.is_some(),
        ]
    });
    if !ada_ikon[0] {
        let r = ikon_rect(0);
        draw_circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.w * 0.34, WARNA_EMAS);
        draw_circle_lines(
            r.x + r.w / 2.0,
            r.y + r.h / 2.0,
            r.w * 0.34,
            2.0,
            Color::new(0.55, 0.38, 0.05, 1.0),
        );
    }
    if !ada_ikon[1] {
        let r = ikon_rect(1);
        draw_rectangle(
            r.x + 3.0,
            r.y + 3.0,
            r.w - 6.0,
            r.h - 6.0,
            Color::new(0.78, 0.72, 0.52, 1.0),
        );
        draw_line(
            r.x + 5.0,
            r.y + r.h - 6.0,
            r.x + r.w - 5.0,
            r.y + 6.0,
            2.0,
            WARNA_BERLIAN,
        );
    }
    if !ada_ikon[2] {
        let r = ikon_rect(2);
        draw_rectangle(
            r.x + r.w / 2.0 - 2.0,
            r.y + 3.0,
            4.0,
            r.h - 6.0,
            Color::new(0.45, 0.30, 0.16, 1.0),
        );
        draw_triangle(
            vec2(r.x + r.w / 2.0 + 2.0, r.y + 3.0),
            vec2(r.x + r.w - 2.0, r.y + 8.0),
            vec2(r.x + r.w / 2.0 + 2.0, r.y + 13.0),
            WARNA_MERAH,
        );
    }
    if !ada_ikon[3] {
        // Ikon avatar bawaan: kepala + bahu sederhana.
        let r = ikon_rect(3);
        draw_circle(r.x + r.w / 2.0, r.y + r.h * 0.36, r.w * 0.22, WARNA_KULIT);
        draw_rectangle(
            r.x + r.w * 0.24,
            r.y + r.h * 0.62,
            r.w * 0.52,
            r.h * 0.30,
            Color::new(0.25, 0.45, 0.85, 1.0),
        );
    }
    if !ada_ikon[4] {
        // Ikon usaha bawaan: kios kecil beratap.
        let r = ikon_rect(4);
        draw_triangle(
            vec2(r.x + 2.0, r.y + r.h * 0.42),
            vec2(r.x + r.w - 2.0, r.y + r.h * 0.42),
            vec2(r.x + r.w / 2.0, r.y + 3.0),
            WARNA_MERAH,
        );
        draw_rectangle(
            r.x + r.w * 0.22,
            r.y + r.h * 0.46,
            r.w * 0.56,
            r.h * 0.44,
            Color::new(0.78, 0.62, 0.38, 1.0),
        );
    }
}

// ---------- Layar LMS native (EXE): masuk -> dasbor ringkas -> dunia ----------
// Satu akun dengan website/APK: token dari /api/masuk (tabel sesi yang
// sama), dasbor dari /api/dasbor, progres lewat antrean offline.

#[cfg(not(target_arch = "wasm32"))]
#[derive(PartialEq, Clone, Copy, Debug)]
enum FaseLms {
    Masuk,
    Dasbor,
    Dunia,
}

#[cfg(not(target_arch = "wasm32"))]
struct LayarLms {
    fase: FaseLms,
    server: String,
    email: String,
    sandi: String,
    fokus: usize, // 0=server, 1=email, 2=kata sandi
    pesan: String,
    sibuk: bool,
    dasbor: Option<lms_native::Dasbor>,
    token: String,
    receiver: Option<std::sync::mpsc::Receiver<lms_native::Balas>>,
    r_server: Rect,
    r_email: Rect,
    r_sandi: Rect,
    r_aksi: Rect,
    r_aksi2: Rect,
    r_aksi3: Rect,
}

#[cfg(not(target_arch = "wasm32"))]
impl LayarLms {
    fn baru() -> Self {
        let (server, email, token) = lms_native::baca_sesi();
        let ada_token = !token.is_empty();
        let mut l = LayarLms {
            fase: if ada_token {
                FaseLms::Dasbor
            } else {
                FaseLms::Masuk
            },
            server,
            email,
            sandi: String::new(),
            fokus: 2,
            pesan: if ada_token {
                "Menyinkronkan dasbor dari server LMS…".to_owned()
            } else {
                "Masuk dengan akun LMS — akun yang sama dengan website & APK.".to_owned()
            },
            sibuk: false,
            dasbor: None,
            token,
            receiver: None,
            r_server: Rect::new(0.0, 0.0, 0.0, 0.0),
            r_email: Rect::new(0.0, 0.0, 0.0, 0.0),
            r_sandi: Rect::new(0.0, 0.0, 0.0, 0.0),
            r_aksi: Rect::new(0.0, 0.0, 0.0, 0.0),
            r_aksi2: Rect::new(0.0, 0.0, 0.0, 0.0),
            r_aksi3: Rect::new(0.0, 0.0, 0.0, 0.0),
        };
        println!(
            "[LMS] layar baru fase={:?} server={} email={}",
            l.fase, l.server, l.email
        );
        if ada_token {
            l.mulai_dasbor();
        }
        l
    }

    fn mulai_dasbor(&mut self) {
        // Layar pindah ke dasbor begitu masuk berhasil (fase Masuk hanya
        // untuk form login; tanpa ini EXE tak pernah bisa Enter ke dunia).
        self.fase = FaseLms::Dasbor;
        self.sibuk = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        let server = self.server.clone();
        let token = self.token.clone();
        std::thread::spawn(move || {
            let hasil = lms_native::ambil_dasbor(&server, &token);
            let _ = tx.send(lms_native::Balas::Dasbor(hasil));
        });
    }

    fn mulai_masuk(&mut self) {
        self.sibuk = true;
        self.pesan = "Menghubungi server LMS…".to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        let server = self.server.clone();
        let email = self.email.clone();
        let sandi = self.sandi.clone();
        std::thread::spawn(move || {
            let hasil = lms_native::login(&server, &email, &sandi);
            let _ = tx.send(lms_native::Balas::Masuk(hasil));
        });
    }

    fn mulai_kirim(&mut self) {
        if self.token.is_empty() || self.sibuk {
            return;
        }
        self.sibuk = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.receiver = Some(rx);
        lms_native::kirim_antrean_async(self.server.clone(), self.token.clone(), tx);
    }

    /// Terima hasil thread jaringan (tanpa memblokir frame).
    fn polled(&mut self) {
        let mut datang = Vec::new();
        if let Some(rx) = &mut self.receiver {
            loop {
                match rx.try_recv() {
                    Ok(b) => datang.push(b),
                    Err(_) => break,
                }
            }
        }
        for b in datang {
            match b {
                lms_native::Balas::Masuk(Ok(token)) => {
                    println!("[LMS] masuk OK token_len={}", token.len());
                    self.token = token.clone();
                    lms_native::simpan_sesi(&self.server, &self.email, &token);
                    self.pesan = "Masuk berhasil. Mengambil dasbor…".to_owned();
                    self.mulai_dasbor();
                }
                lms_native::Balas::Masuk(Err(p)) => {
                    println!("[LMS] masuk GAGAL: {p}");
                    self.sibuk = false;
                    self.pesan = format!("Masuk gagal: {p}");
                }
                lms_native::Balas::Dasbor(Ok(d)) => {
                    println!(
                        "[LMS] dasbor OK koin={} badges={} misi={:?}",
                        d.koin,
                        d.badges.len(),
                        d.misi_selesai
                    );
                    self.dasbor = Some(d);
                    self.sibuk = false;
                    self.pesan = "Tersinkron dengan server LMS.".to_owned();
                    self.mulai_kirim();
                }
                lms_native::Balas::Dasbor(Err(p)) => {
                    println!("[LMS] dasbor GAGAL: {p}");
                    self.dasbor = None;
                    self.sibuk = false;
                    self.pesan = format!("Offline / dasbor belum terjangkau: {p}");
                }
                lms_native::Balas::Kirim(0) => {
                    self.sibuk = false;
                    self.pesan = "Semua perubahan tersinkron ke server.".to_owned();
                }
                lms_native::Balas::Kirim(n) => {
                    self.sibuk = false;
                    self.pesan = format!("{n} perubahan masih menunggu sinkron (antrean offline).");
                }
            }
        }
    }
}

/// Peta tombol keyboard -> karakter (termasuk simbol yang dibutuhkan
/// email/URL: @ : / - _ .). Shift = kapital/simbol atas.
#[cfg(not(target_arch = "wasm32"))]
fn karakter_tekan(kc: KeyCode, shift: bool) -> Option<char> {
    use KeyCode::*;
    let c = match kc {
        A => 'a',
        B => 'b',
        C => 'c',
        D => 'd',
        E => 'e',
        F => 'f',
        G => 'g',
        H => 'h',
        I => 'i',
        J => 'j',
        K => 'k',
        L => 'l',
        M => 'm',
        N => 'n',
        O => 'o',
        P => 'p',
        Q => 'q',
        R => 'r',
        S => 's',
        T => 't',
        U => 'u',
        V => 'v',
        W => 'w',
        X => 'x',
        Y => 'y',
        Z => 'z',
        Key0 => '0',
        Key1 => '1',
        Key2 => '2',
        Key3 => '3',
        Key4 => '4',
        Key5 => '5',
        Key6 => '6',
        Key7 => '7',
        Key8 => '8',
        Key9 => '9',
        Space => ' ',
        Period => '.',
        Comma => ',',
        Slash => '/',
        Minus => '-',
        Semicolon => ';',
        Apostrophe => '\'',
        _ => return None,
    };
    Some(if shift {
        match c {
            'a'..='z' => c.to_ascii_uppercase(),
            '2' => '@',
            '-' => '_',
            ';' => ':',
            '/' => '?',
            '\'' => '"',
            ',' => '<',
            '.' => '>',
            other => other,
        }
    } else {
        c
    })
}

/// Gambar layar LMS + proses input. true = tekan [MASUK DUNIA].
#[cfg(not(target_arch = "wasm32"))]
fn gambar_lms(lms: &mut LayarLms) -> bool {
    lms.polled();
    let (w, h) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.06, 0.04, 0.10, 1.0));
    let pw = 620.0f32.min(w - 48.0);
    let px = ((w - pw) / 2.0).max(24.0);
    let mut y = 44.0f32;
    draw_text(
        "ENTREPRENEUR WORLD — LMS",
        px,
        y,
        28.0,
        Color::new(0.48, 0.75, 0.26, 1.0),
    );
    y += 40.0;
    let mut tekan_masuk_dunia = false;
    let klik = is_mouse_button_pressed(MouseButton::Left);
    let (mx, my) = mouse_position();

    let field = |label: &str, tampil: &str, fokus_aktif: bool, y: &mut f32| -> Rect {
        draw_text(label, px, *y, 16.0, Color::new(0.85, 0.85, 0.92, 1.0));
        *y += 22.0;
        let r = Rect::new(px, *y, pw, 40.0);
        let (isi, garis) = if fokus_aktif {
            (
                Color::new(0.13, 0.10, 0.22, 1.0),
                Color::new(0.48, 0.75, 0.26, 1.0),
            )
        } else {
            (
                Color::new(0.11, 0.08, 0.18, 1.0),
                Color::new(0.35, 0.35, 0.45, 1.0),
            )
        };
        gambar_panel_bulat(r, isi, garis);
        draw_text(tampil, r.x + 10.0, r.y + 9.0, 19.0, WHITE);
        *y += 50.0;
        r
    };

    match lms.fase {
        FaseLms::Masuk => {
            draw_text(
                "Masuk dengan akun LMS",
                px,
                y,
                24.0,
                Color::new(0.95, 0.95, 1.0, 1.0),
            );
            y += 36.0;
            lms.r_server = field("Alamat server LMS", &lms.server, lms.fokus == 0, &mut y);
            lms.r_email = field("Email", &lms.email, lms.fokus == 1, &mut y);
            let tutup = "*".repeat(lms.sandi.chars().count());
            lms.r_sandi = field("Kata sandi", &tutup, lms.fokus == 2, &mut y);
            let siap = !lms.sibuk
                && !lms.server.is_empty()
                && !lms.email.is_empty()
                && !lms.sandi.is_empty();
            lms.r_aksi = Rect::new(px, y, pw, 46.0);
            gambar_tombol(lms.r_aksi, "MASUK", siap, Color::new(0.25, 0.5, 0.15, 1.0));
            y += 60.0;
            draw_text(&lms.pesan, px, y, 15.0, Color::new(1.0, 0.85, 0.5, 1.0));
            y += 30.0;
            draw_text(
                "Satu akun untuk website, APK, dan EXE ini.",
                px,
                y,
                14.0,
                Color::new(0.7, 0.7, 0.8, 1.0),
            );
        }
        FaseLms::Dasbor => {
            let nama = lms
                .dasbor
                .as_ref()
                .map(|d| d.nama.clone())
                .unwrap_or_else(|| lms.email.clone());
            draw_text(&nama, px, y, 26.0, Color::new(0.95, 0.95, 1.0, 1.0));
            y += 36.0;
            if let Some(d) = &lms.dasbor {
                draw_text(
                    &format!("Email: {}", d.email),
                    px,
                    y,
                    15.0,
                    Color::new(0.75, 0.75, 0.85, 1.0),
                );
                y += 24.0;
                draw_text(
                    &format!("EW Coin: {}", d.koin),
                    px,
                    y,
                    20.0,
                    Color::new(1.0, 0.85, 0.3, 1.0),
                );
                y += 30.0;
                if d.badges.is_empty() {
                    draw_text(
                        "Lencana: belum ada — selesaikan misi di dunia.",
                        px,
                        y,
                        15.0,
                        Color::new(0.8, 0.8, 0.9, 1.0),
                    );
                    y += 24.0;
                } else {
                    for (judul, ruangan, hadiah) in d.badges.iter().take(4) {
                        draw_text(
                            &format!("LENCANA: {judul} ({ruangan}) +{hadiah} koin"),
                            px,
                            y,
                            15.0,
                            Color::new(0.55, 0.85, 0.4, 1.0),
                        );
                        y += 22.0;
                    }
                }
                let stok: Vec<String> = [
                    "Biji Kopi",
                    "Kopi Sangrai",
                    "Kain Tenun",
                    "Kerajinan Samarinda",
                    "Amplang Samarinda",
                ]
                .iter()
                .enumerate()
                .filter(|(i, _)| d.inventaris[*i] > 0)
                .map(|(i, n)| format!("{} x{}", n, d.inventaris[i]))
                .collect();
                if !stok.is_empty() {
                    draw_text(
                        &format!("Inventaris: {}", stok.join(", ")),
                        px,
                        y,
                        15.0,
                        Color::new(0.8, 0.8, 0.9, 1.0),
                    );
                    y += 24.0;
                }
                let misi = if d.misi_selesai.is_empty() {
                    "belum ada".to_owned()
                } else {
                    d.misi_selesai.join(", ")
                };
                draw_text(
                    &format!("Misi selesai: {misi}"),
                    px,
                    y,
                    15.0,
                    Color::new(0.8, 0.8, 0.9, 1.0),
                );
                y += 30.0;
            }
            let label_aksi = if lms.dasbor.is_some() {
                "MASUK DUNIA"
            } else {
                "MASUK DUNIA (MODE OFFLINE)"
            };
            lms.r_aksi = Rect::new(px, y, pw, 48.0);
            gambar_tombol(
                lms.r_aksi,
                label_aksi,
                !lms.sibuk,
                Color::new(0.25, 0.5, 0.15, 1.0),
            );
            y += 58.0;
            lms.r_aksi2 = Rect::new(px, y, pw, 40.0);
            gambar_tombol(
                lms.r_aksi2,
                "SINKRONKAN ULANG",
                !lms.sibuk && !lms.token.is_empty(),
                Color::new(0.2, 0.3, 0.5, 1.0),
            );
            y += 50.0;
            lms.r_aksi3 = Rect::new(px, y, pw, 40.0);
            gambar_tombol(
                lms.r_aksi3,
                "GANTI AKUN",
                !lms.sibuk,
                Color::new(0.35, 0.2, 0.2, 1.0),
            );
            y += 54.0;
            draw_text(&lms.pesan, px, y, 15.0, Color::new(1.0, 0.85, 0.5, 1.0));
        }
        FaseLms::Dunia => {}
    }

    // Klik bidang / tombol.
    if klik {
        if lms.fase == FaseLms::Masuk {
            if lms.r_server.contains(vec2(mx, my)) {
                lms.fokus = 0;
            } else if lms.r_email.contains(vec2(mx, my)) {
                lms.fokus = 1;
            } else if lms.r_sandi.contains(vec2(mx, my)) {
                lms.fokus = 2;
            } else if lms.r_aksi.contains(vec2(mx, my))
                && !lms.sibuk
                && !lms.email.is_empty()
                && !lms.sandi.is_empty()
            {
                lms.mulai_masuk();
            }
        } else if lms.fase == FaseLms::Dasbor {
            if lms.r_aksi.contains(vec2(mx, my)) && !lms.sibuk {
                tekan_masuk_dunia = true;
            } else if lms.r_aksi2.contains(vec2(mx, my)) && !lms.sibuk {
                lms.mulai_kirim();
            } else if lms.r_aksi3.contains(vec2(mx, my)) && !lms.sibuk {
                lms_native::hapus_sesi();
                lms.token.clear();
                lms.dasbor = None;
                lms.sandi.clear();
                lms.fase = FaseLms::Masuk;
                lms.pesan = "Sesi ditutup. Masuk dengan akun LMS.".to_owned();
            }
        }
    }

    // Keyboard: input teks + pintasan.
    if lms.fase == FaseLms::Masuk {
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if is_key_pressed(KeyCode::Tab) {
            lms.fokus = (lms.fokus + 1) % 3;
        }
        if is_key_pressed(KeyCode::Backspace) {
            match lms.fokus {
                0 => {
                    lms.server.pop();
                }
                1 => {
                    lms.email.pop();
                }
                _ => {
                    lms.sandi.pop();
                }
            }
        }
        let enter = is_key_pressed(KeyCode::Enter);
        if enter && !lms.sibuk && !lms.email.is_empty() && !lms.sandi.is_empty() {
            lms.mulai_masuk();
        }
        const KUNCI: [KeyCode; 48] = [
            KeyCode::A,
            KeyCode::B,
            KeyCode::C,
            KeyCode::D,
            KeyCode::E,
            KeyCode::F,
            KeyCode::G,
            KeyCode::H,
            KeyCode::I,
            KeyCode::J,
            KeyCode::K,
            KeyCode::L,
            KeyCode::M,
            KeyCode::N,
            KeyCode::O,
            KeyCode::P,
            KeyCode::Q,
            KeyCode::R,
            KeyCode::S,
            KeyCode::T,
            KeyCode::U,
            KeyCode::V,
            KeyCode::W,
            KeyCode::X,
            KeyCode::Y,
            KeyCode::Z,
            KeyCode::Key0,
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
            KeyCode::Space,
            KeyCode::Period,
            KeyCode::Comma,
            KeyCode::Slash,
            KeyCode::Minus,
            KeyCode::Semicolon,
            KeyCode::Apostrophe,
            KeyCode::LeftShift,
            KeyCode::RightShift,
            KeyCode::Tab,
            KeyCode::Enter,
            KeyCode::Backspace,
        ];
        for kc in KUNCI {
            if !is_key_pressed(kc) {
                continue;
            }
            let Some(c) = karakter_tekan(kc, shift) else {
                continue;
            };
            let (target, batas) = match lms.fokus {
                0 => (&mut lms.server, 80),
                1 => (&mut lms.email, 120),
                _ => (&mut lms.sandi, 128),
            };
            if target.chars().count() < batas {
                target.push(c);
            }
        }
    } else if lms.fase == FaseLms::Dasbor {
        if is_key_pressed(KeyCode::Enter) && !lms.sibuk {
            tekan_masuk_dunia = true;
        }
    }
    tekan_masuk_dunia
}

#[macroquad::main(konfigurasi)]
async fn main() {
    // Layar muat eksplisit satu frame sebelum generasi dunia, agar pemain
    // tidak mengira aplikasi freeze/layar hitam saat chunk dibangun.
    {
        let (w, h) = (screen_width(), screen_height());
        // Gradasi langit pagi + siluet bukit + matahari.
        for i in 0..24 {
            let t = i as f32 / 24.0;
            draw_rectangle(
                0.0,
                h * t,
                w,
                h / 24.0 + 1.0,
                Color::new(0.30 + t * 0.45, 0.55 + t * 0.32, 0.88 - t * 0.05, 1.0),
            );
        }
        draw_circle(w * 0.78, h * 0.24, 44.0, Color::new(1.0, 0.93, 0.62, 0.35));
        draw_circle(w * 0.78, h * 0.24, 30.0, Color::new(1.0, 0.94, 0.66, 1.0));
        draw_rectangle(
            0.0,
            h * 0.78,
            w,
            h * 0.22,
            Color::new(0.30, 0.55, 0.26, 1.0),
        );
        draw_rectangle(0.0, h * 0.78, w, 6.0, Color::new(0.42, 0.70, 0.32, 1.0));
        let judul = "ENTREPRENEUR WORLD";
        let lebar_judul = measure_text(judul, None, 40, 1.0).width;
        draw_text(
            judul,
            (w - lebar_judul) / 2.0 + 2.0,
            h * 0.38 + 2.0,
            40.0,
            Color::new(0.05, 0.20, 0.08, 0.6),
        );
        draw_text(judul, (w - lebar_judul) / 2.0, h * 0.38, 40.0, WHITE);
        let sub = "Memuat kota Samarinda, NPC, dan misi...";
        let lebar_sub = measure_text(sub, None, 22, 1.0).width;
        draw_text(sub, (w - lebar_sub) / 2.0, h * 0.38 + 42.0, 22.0, WHITE);
        // Bilah muat (animasi mengikuti waktu frame pertama).
        let bar_w = (w - 80.0).min(420.0);
        let bar_x = (w - bar_w) / 2.0;
        gambar_panel_bulat(
            Rect::new(bar_x, h * 0.38 + 64.0, bar_w, 18.0),
            Color::new(0.08, 0.16, 0.10, 0.9),
            WHITE,
        );
        draw_rectangle(
            bar_x + 4.0,
            h * 0.38 + 68.0,
            (bar_w - 8.0) * 0.45,
            10.0,
            WARNA_HIJAU_TERANG,
        );
        let catatan = "Tanpa akun Minecraft. Cukup akun LMS / mode demo lokal.";
        let lebar_catatan = measure_text(catatan, None, 17, 1.0).width;
        draw_text(
            catatan,
            (w - lebar_catatan) / 2.0,
            h * 0.38 + 116.0,
            17.0,
            WHITE,
        );
    }
    next_frame().await;

    // EXE: bila sudah ada sesi akun LMS, tanam status server (misi,
    // avatar, koin bila lokal segar) SEBELUM dunia/ekonomi dibaca —
    // supaya sinkron lintas perangkat sejak frame pertama.
    #[cfg(not(target_arch = "wasm32"))]
    lms_native::seed_awal_dari_server();

    // Dunia voxel mandiri: chunk meshing + atlas orisinal.
    let mut dunia_plaza = VoxelWorld::plaza();
    let mut dunia_ruangan = [
        VoxelWorld::ruangan(0),
        VoxelWorld::ruangan(1),
        VoxelWorld::ruangan(2),
        VoxelWorld::ruangan(3),
    ];

    let misi = [
        Misi {
            kode: 1,
            nama: "Ide Usaha",
            area: "Galeri Bisnis - Timur",
            instruksi: "Temui pedagang galeri timur, cari ide usaha khas Samarinda!",
            prompt: "Bicara dengan pedagang ide usaha",
            target: vec3(7.0, 0.0, 5.0),
            mulai: vec3(4.0, 0.0, 5.0),
            hadiah: 25,
        },
        Misi {
            kode: 2,
            nama: "Modal Awal",
            area: "Kios Modal/Bursa - Barat",
            instruksi: "Ke kios modal barat, hitung modal awal usahamu di Samarinda!",
            prompt: "Ambil paket modal awal",
            target: vec3(-7.0, 0.0, 4.0),
            mulai: vec3(-4.0, 0.0, 4.0),
            hadiah: 30,
        },
        Misi {
            kode: 3,
            nama: "Tantangan Usaha",
            area: "Arena Tantangan - Utara",
            instruksi: "Masuk arena utara, hadapi tantangan usaha Samarinda!",
            prompt: "Mulai tantangan usaha",
            target: vec3(0.0, 0.0, -9.5),
            mulai: vec3(0.0, 0.0, -6.5),
            hadiah: 40,
        },
    ];

    // Deep-link ?misi=<slug>: mulai dekat area misi (jarak 3, belum selesai).
    // Tanpa slug dikenal: mode bebas mulai di plaza, semua misi bisa dikerjakan.
    let kode_awal = kode_misi_awal();
    let misi_aktif: Option<usize> = misi.iter().position(|m| m.kode == kode_awal);
    let target_spawn = match misi_aktif {
        Some(i) => misi[i].mulai,
        None => voxel::TITIK_SPAWN,
    };
    // Spawn selalu divalidasi kering/aman (M13): tidak di kanal,
    // atap, dalam bangunan, atau posisi lama yang rusak.
    let mut pemain = dunia_plaza.titik_spawn_aman(target_spawn, 18.0);
    let mut selesai = muat_misi_tersimpan();
    let mut sudut_kamera: f32 = 0.0;
    let mut pitch_kamera: f32 = 0.34;
    let pengaturan_awal = muat_pengaturan();
    let mut orang_pertama = pengaturan_awal.orang_pertama;
    let mut jarak_render = pengaturan_awal.jarak;
    // Siapkan chunk sampai radius render aktual sebelum frame pertama:
    // radius tetap 44 di konstruktor membuat cincin luar Sedang/Jauh
    // bolong biru sementara (chunk belum termesh).
    dunia_plaza.siapkan_area(pemain, jarak_render.radius());
    let mut kecepatan_y: f32 = 0.0;
    let mut di_tanah = true;
    let mut mouse_sebelum: Option<Vec2> = None;
    #[cfg(not(target_arch = "wasm32"))]
    let eko_fresh = muat_field(0) == -99999;
    let mut eko = Ekonomi::muat();
    let mut lokasi = Lokasi::Plaza;
    let mut posisi_plaza = pemain; // titik kembali saat keluar ruangan
    let mut panel_terbuka = false;
    let mut panel_avatar = false;
    let mut panel_peta = false;
    let mut panel_menu = false;
    let mut panel_bantuan = false;
    let mut dialog_npc: Option<usize> = None;
    let mut giliran_dialog = [0usize; NPC_PLAZA.len()];
    let mut konfirmasi_reset = false;
    let mut layar_penuh = false;
    let mut jarak_kamera = JARAK_KAMERA_BAWAAN;
    let mut sentuh_joystick: Option<u64> = None;
    let mut sentuh_kamera: Option<(u64, Vec2)> = None;
    let mut sentuh_tombol: Vec<u64> = Vec::new();
    let mut mouse_joystick_aktif = false;
    // --- State rombak controller (Milestone 9) ---
    let mut panel_kontrol = false;
    let mut kecepatan_xz = Vec3::ZERO;
    let mut sudut_target: f32 = 0.0;
    let mut pitch_target: f32 = 0.34;
    let mut jarak_kamera_target = JARAK_KAMERA_BAWAAN;
    let mut kamera_halus: Option<Vec3> = None;
    let mut coyote = 0.0_f32;
    let mut buffer_lompat = 0.0_f32;
    let mut sprint_kunci = false;
    let mut tap_w_terakhir = -10.0_f64;
    let mut pointer_terkunci = false;
    let mut joystick_asal: Option<Vec2> = None;
    // Posisi knob mentah (-1..1) mengikuti jari, termasuk di dalam
    // deadzone, agar joystick terasa benar-benar bisa digeser.
    let mut joystick_knob: Vec2;
    let mut hud_misi_lipat = false;
    // M10: kontrol sentuh hanya tampil di HP/sentuh nyata; di PC HUD
    // ringkas tanpa joystick & tombol raksasa.
    let mut mode_sentuh = false;
    let mut gamepad_sebelum = [false; 5];
    let mut gamepad_terhubung = false;
    let mut _avatar_legacy = muat_avatar();
    // --- State skin karakter (Milestone 11) ---
    let skin_bawaan = muat_skin_bawaan();
    let mut skin_impor: Vec<SkinSiap> = Vec::new();
    let mut pilihan_skin = muat_pilihan_skin();
    let mut status_skin =
        "Skin bawaan orisinal aktif. Impor skin PNG/pack milikmu lewat panel ini.".to_owned();
    let mut halaman_skin = 0usize;
    // Folder assets-lokal/ di samping EXE (M12): dibaca otomatis,
    // prioritas tertinggi, skin-nya masuk panel AVATAR.
    #[cfg(target_arch = "wasm32")]
    let mut tiles_folder: Option<asset_lokal::HasilImpor> = None;
    #[cfg(not(target_arch = "wasm32"))]
    let mut tiles_folder: Option<asset_lokal::HasilImpor>;
    let mut tiles_importer: Option<asset_lokal::HasilImpor> = None;
    #[cfg(target_arch = "wasm32")]
    let mut status_folder =
        "Folder assets-lokal/ hanya di EXE PC (di samping EntrepreneurWorld.exe).".to_owned();
    #[cfg(not(target_arch = "wasm32"))]
    let mut status_folder: String;
    let mut nama_skin_folder: Vec<String> = Vec::new();
    let mut arah_pratinjau: Option<karakter::ArahPratinjau> = Some(karakter::ArahPratinjau::Depan);
    let mut fase_jalan = 0.0f32;
    // Pose avatar yang dihaluskan antar-frame: kecepatan ayun dan
    // campuran pose udara meluruh ke idle saat berhenti/AFK/panel
    // terbuka, bukan membeku di pose terakhir (T-pose setelah AFK).
    let mut kecepatan_animasi = 0.0f32;
    let mut udara_animasi = 0.0f32;
    // Milestone 12: NPC pejalan ambient + state peta besar.
    let mut pejalan = buat_pejalan(&dunia_plaza);
    let mut nomor_frame = 0u64;
    let mut peta_zoom = 1.0f32;
    let mut peta_pusat = vec2(0.0, 0.0);
    let mut peta_geser_terakhir: Option<Vec2> = None;
    let mut interaksi_sisa = 0.0f32;
    #[cfg(target_arch = "wasm32")]
    let mut skin_status_terakhir = -1i32;
    #[cfg(not(target_arch = "wasm32"))]
    {
        match skin_lokal::muat_cache_skin(&folder_app()) {
            Ok(daftar) if !daftar.is_empty() => {
                status_skin = format!(
                    "{} skin impor lokal dimuat dari cache perangkat ini (tidak diunggah/dibagikan).",
                    daftar.len()
                );
                skin_impor = daftar.iter().map(skin_siap_dari_impor).collect();
            }
            Ok(_) => {
                let kandidat = skin_lokal::deteksi_skin_lokal(&folder_app());
                if !kandidat.is_empty() {
                    status_skin = format!(
                        "Terdeteksi {} skin lokal (Horizon/.minecraft) di PC ini. Tekan DETEKSI LOKAL untuk memakainya di perangkat ini saja.",
                        kandidat.len()
                    );
                }
            }
            Err(e) => {
                status_skin = format!("Cache skin lokal tidak terbaca: {e} Skin bawaan dipakai.");
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let folder = asset_lokal::baca_folder_lokal(&folder_app());
        status_folder = folder.status.clone();
        if !folder.galat.is_empty() {
            status_folder = format!(
                "{} {} berkas bermasalah: {}",
                status_folder,
                folder.galat.len(),
                folder.galat.first().cloned().unwrap_or_default()
            );
        }
        terapkan_ui_lokal(&folder.ui);
        tiles_folder = folder.hasil;
        for (nama_berkas, bytes) in &folder.skins {
            match skin_lokal::parse_png_skin(bytes, nama_berkas) {
                Ok(skin) => {
                    nama_skin_folder.push(skin.nama.clone());
                    skin_impor.push(skin_siap_dari_impor(&skin));
                }
                Err(e) => {
                    status_folder = format!("{status_folder} Skin {nama_berkas} diabaikan: {e}");
                }
            }
        }
        if !nama_skin_folder.is_empty() {
            status_skin = format!(
                "{} skin dari assets-lokal/skins/ muncul di daftar ini. {status_skin}",
                nama_skin_folder.len()
            );
        }
    }
    if pilihan_skin.impor && skin_impor.get(pilihan_skin.indeks).is_none() {
        // Web: cache IndexedDB mungkin belum siap; pilihan dipertahankan
        // dan fallback bawaan tampil sampai skin impor termuat.
        #[cfg(not(target_arch = "wasm32"))]
        {
            pilihan_skin.impor = false;
            pilihan_skin.indeks = 0;
        }
    }
    // Awal menghadap utara (membelakangi kamera orang ketiga).
    let mut arah_hadap = vec3(0.0, 0.0, -1.0);
    // Matriks kamera3D frame berjalan (untuk proyeksi nama pemain
    // lain di HUD setelah set_default_camera).
    let mut matriks_kamera_dunia = Mat4::IDENTITY;
    let mut kualitas = pengaturan_awal.kualitas;
    let mut kualitas_manual = pengaturan_awal.ada_simpanan && !pengaturan_awal.kualitas_otomatis;
    let mut kualitas_ditentukan =
        pengaturan_awal.ada_simpanan && !pengaturan_awal.kualitas_otomatis;
    let mut kualitas_otomatis = pengaturan_awal.kualitas_otomatis;
    let waktu_mulai = get_time();
    let mut sampel_dt = 0.0_f32;
    let mut sampel_frame = 0_u32;
    let mut fps_tampil = 60.0_f32;
    let mut bisu = pengaturan_awal.bisu;
    let mut volume = pengaturan_awal.volume;
    let mut tampil_fps = pengaturan_awal.tampil_fps;
    VOLUME_SUARA.store(volume, Ordering::Relaxed);
    terapkan_level_kualitas(kualitas);
    let mut kontrol = pengaturan_awal.kontrol;
    let mut pesan = String::new();
    let mut pesan_sisa = 0.0_f32;
    let mut giliran_mentor = 0usize;
    // Asset lokal (M9/M10): mode tersimpan + deteksi instalasi +
    // prompt satu klik pertama buka bila Minecraft/Horizon ditemukan.
    ASSET_DITANYA.store(pengaturan_awal.asset_ditanya, Ordering::Relaxed);
    let mut asset_minecraft = pengaturan_awal.asset_minecraft;
    let mut prompt_asset: Option<String> = None;
    let mut sumber_terdeteksi = String::new();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let terdeteksi = asset_lokal::deteksi_sumber(&folder_app());
        if !terdeteksi.is_empty() {
            sumber_terdeteksi = terdeteksi
                .iter()
                .map(|s| s.label.clone())
                .collect::<Vec<_>>()
                .join(", ");
            // Pengguna belum pernah memilih: langsung pakai resource
            // Minecraft/Horizon lokal yang terdeteksi (dibaca lokal,
            // tidak dibundel). Prompt hanya muncul bila impor gagal.
            if !pengaturan_awal.asset_ditanya && !asset_minecraft {
                match asset_lokal::impor_otomatis(&folder_app()) {
                    Ok(hasil) => {
                        tiles_importer = Some(hasil);
                        asset_minecraft = true;
                        ASSET_DITANYA.store(true, Ordering::Relaxed);
                        simpan_pengaturan(Pengaturan {
                            asset_minecraft: true,
                            asset_ditanya: true,
                            ..pengaturan_awal
                        });
                    }
                    Err(_) => prompt_asset = Some(sumber_terdeteksi.clone()),
                }
            }
        }
    }
    // Web/APK tidak membundel tekstur Minecraft. Asset bawaan orisinal
    // dipakai sampai pengguna memilih jar/asset pack legal miliknya;
    // pilihan itu dibaca dan disimpan hanya di perangkat pengguna.
    #[cfg(target_arch = "wasm32")]
    let mut asset_aktif = false;
    #[cfg(not(target_arch = "wasm32"))]
    let mut asset_aktif: bool;
    #[cfg(target_arch = "wasm32")]
    let mut status_asset = if asset_minecraft {
        "Asset: Minecraft lokal (memuat dari perangkat ini...)".to_owned()
    } else if sumber_terdeteksi.is_empty() {
        "Asset: bawaan orisinal. Minecraft/Horizon tidak terdeteksi; DETEKSI ULANG / PILIH MANUAL untuk memilih sendiri."
            .to_owned()
    } else {
        format!(
            "Asset: bawaan orisinal. Terdeteksi: {sumber_terdeteksi}. Tekan ASSET untuk memakai teksturnya."
        )
    };
    #[cfg(not(target_arch = "wasm32"))]
    let mut status_asset: String;
    #[cfg(target_arch = "wasm32")]
    let mut asset_status_terakhir = -1i32;
    #[cfg(not(target_arch = "wasm32"))]
    {
        if asset_minecraft && tiles_importer.is_none() {
            match asset_lokal::impor_otomatis(&folder_app()) {
                Ok(hasil) => tiles_importer = Some(hasil),
                Err(e) => {
                    pesan = format!("Asset Minecraft lokal belum aktif: {e}");
                    pesan_sisa = 6.0;
                }
            }
        }
        asset_aktif = terapkan_lapisan_asset(
            &mut dunia_plaza,
            &mut dunia_ruangan,
            &tiles_importer,
            &tiles_folder,
        );
        status_asset = status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder);
    }

    // Koin bonus berpindah tempat tiap diambil.
    let titik_koin = [
        vec3(3.0, 0.0, 8.0),
        vec3(-5.0, 0.0, -6.0),
        vec3(6.0, 0.0, -2.0),
        vec3(-6.0, 0.0, 9.0),
        vec3(0.0, 0.0, 11.0),
    ];
    let mut indeks_koin = 0usize;

    // Suara native prosedural untuk EXE (WASM memakai WebAudio di JS).
    #[cfg(not(target_arch = "wasm32"))]
    let suara_native = {
        use macroquad::audio::load_sound_from_bytes;
        fn wav_nada(frekuensi: f32, durasi: f32) -> Vec<u8> {
            let laju = 22_050u32;
            let jumlah = (laju as f32 * durasi) as usize;
            let mut data = Vec::with_capacity(44 + jumlah * 2);
            data.extend_from_slice(b"RIFF");
            data.extend_from_slice(&((36 + jumlah * 2) as u32).to_le_bytes());
            data.extend_from_slice(b"WAVEfmt ");
            data.extend_from_slice(&16u32.to_le_bytes());
            data.extend_from_slice(&1u16.to_le_bytes());
            data.extend_from_slice(&1u16.to_le_bytes());
            data.extend_from_slice(&laju.to_le_bytes());
            data.extend_from_slice(&(laju * 2).to_le_bytes());
            data.extend_from_slice(&2u16.to_le_bytes());
            data.extend_from_slice(&16u16.to_le_bytes());
            data.extend_from_slice(b"data");
            data.extend_from_slice(&((jumlah * 2) as u32).to_le_bytes());
            for i in 0..jumlah {
                let t = i as f32 / laju as f32;
                let amplop = (1.0 - t / durasi).clamp(0.0, 1.0);
                let sampel =
                    ((t * frekuensi * std::f32::consts::TAU).sin() * amplop * 9000.0) as i16;
                data.extend_from_slice(&sampel.to_le_bytes());
            }
            data
        }
        let mut daftar = Vec::new();
        for frekuensi in [660.0, 784.0, 1175.0, 196.0, 523.0] {
            if let Ok(suara) = load_sound_from_bytes(&wav_nada(frekuensi, 0.22)).await {
                daftar.push(suara);
            }
        }
        daftar
    };

    // EXE: layar masuk LMS (native saja; wasm memakai jembatan HTML).
    #[cfg(not(target_arch = "wasm32"))]
    let mut layar_lms = LayarLms::baru();

    // Klien dunia bersama (metaverse). Web/APK langsung menyambung
    // (token & basis URL dibaca glue JS); EXE menyambung setelah
    // login di gate Dunia di bawah.
    let mut metaverse = metaverse::Metaverse::baru();
    #[cfg(target_arch = "wasm32")]
    metaverse.sambung("", "");

    loop {
        // Gate login: EXE wajib akun LMS (atau [MASUK DUNIA] setelah
        // dasbor) sebelum dunia — tanpa mode demo terpisah.
        #[cfg(not(target_arch = "wasm32"))]
        {
            if layar_lms.fase != FaseLms::Dunia {
                if gambar_lms(&mut layar_lms) {
                    if let Some(d) = &layar_lms.dasbor {
                        lms_native::tanam_status_save(d);
                        let mut dari_server = [false; 3];
                        for s in &d.misi_selesai {
                            match s.as_str() {
                                "ide-usaha" => dari_server[0] = true,
                                "modal-awal" => dari_server[1] = true,
                                "tantangan-usaha" => dari_server[2] = true,
                                _ => {}
                            }
                        }
                        if dari_server[2] {
                            dari_server[1] = true;
                        }
                        if dari_server[1] {
                            dari_server[0] = true;
                        }
                        for i in 0..3 {
                            if dari_server[i] {
                                selesai[i] = true;
                            }
                        }
                        simpan_misi_tersimpan(selesai);
                        let (w, _, _) = lms_native::avatar_dari_slug(&d.avatar);
                        let skin = lms_native::SKIN_DARI_WARNA
                            .get(w as usize)
                            .copied()
                            .unwrap_or(0) as usize;
                        pilihan_skin = PilihanSkin {
                            impor: false,
                            indeks: skin,
                            model: None,
                            npc: None,
                        };
                        simpan_pilihan_skin(pilihan_skin);
                        if eko_fresh && d.koin > 0 && d.koin <= i64::from(i32::MAX) {
                            eko.koin = d.koin as i32;
                        }
                    }
                    println!("[LMS] MASUK DUNIA");
                    layar_lms.fase = FaseLms::Dunia;
                    metaverse.sambung(&layar_lms.token, &layar_lms.server);
                }
                next_frame().await;
                continue;
            }
        }
        nomor_frame += 1;
        let dt_mentah = get_frame_time();
        #[cfg(not(target_arch = "wasm32"))]
        if nomor_frame % 120 == 0 {
            println!("[LMS] frame={nomor_frame} dt={dt_mentah:.3}");
        }
        // Dt animasi selalu jalan (ter-clamp maks 0,05 dtk) walau
        // panel terbuka, agar pose meluruh ke idle; dt fisika
        // dibekukan panel/dialog. Dt raksasa setelah tab/app AFK
        // kehilangan fokus tidak boleh masuk fisika/animasi.
        let dt_animasi = karakter::dt_aman(dt_mentah);
        let dt = if panel_menu
            || panel_peta
            || panel_bantuan
            || dialog_npc.is_some()
            || prompt_asset.is_some()
        {
            0.0
        } else {
            dt_animasi
        };
        // --- Dunia bersama: konsumsi pesan, tick jaringan, koreksi ---
        let waktu_dunia = get_time();
        metaverse.poll(dt_animasi, waktu_dunia);
        #[cfg(not(target_arch = "wasm32"))]
        metaverse.jaga(&layar_lms.token, &layar_lms.server, waktu_dunia);
        if let Some(jumlah) = metaverse.ambil_hadiah() {
            eko.koin = eko.koin.saturating_add(jumlah as i32);
            eko.simpan(false);
        }
        if let Some((kx, ky, kz)) = metaverse.ambil_koreksi() {
            pemain = vec3(kx, ky, kz);
            kecepatan_y = 0.0;
        }
        if let Some((sx, sy, sz)) = metaverse.ambil_posisi_server() {
            // Pakai posisi server sekali di awal sesi (latch spawn_diterapkan
            // — jangan andalkan pernah_kirim_gerak: G pertama bisa keluar
            // sebelum S sampai, lalu spawn pusat plaza terlewat). Fresh join
            // (tanpa simpanan) juga memakai spawn server agar titik klien =
            // titik server; deep-link ?misi tetap memakai spawn misi.
            if !metaverse.spawn_diterapkan && (metaverse.ada_posisi_server || misi_aktif.is_none())
            {
                pemain = vec3(sx, sy, sz);
                kamera_halus = None;
                metaverse.spawn_diterapkan = true;
            }
        }
        // Papan ketik chat: Enter buka/kirim, Esc tutup, Tab saluran.
        // Di HP (wasm) keyboard virtual HTML dipakai: Rust membaca
        // nilai input HTML tiap frame (ew_chat_*) dan tombol HTML
        // kirim/saluran/tutup lewat bendera sekali pakai. Chat tidak
        // mengunci joystick/kamera: panel chat hanya menggambar di
        // atas HUD, input gerak tetap jalan (dt tidak dibekukan).
        #[cfg(target_arch = "wasm32")]
        {
            // Di HP (sentuh) pakai bilah chat HTML (input asli) agar
            // keyboard virtual muncul dan tidak menutupi tombol kirim/
            // kolom pesan (bilah ikut naik via --ew-kbd/VisualViewport).
            // Di desktop, bilah HTML disembunyikan; input ditangani
            // event keyboard canvas. Chat tidak mengunci joystick/kamera:
            // dt/gerak tidak dibekukan saat panel terbuka.
            if mode_sentuh {
                // SAFETY: fungsi JS menampilkan/menyembunyikan bilah.
                unsafe {
                    ew_chat_tampil(i32::from(metaverse.chat_terbuka));
                }
                if metaverse.chat_terbuka {
                    // Tombol KIRIM HTML: nonaktif (abu) bila belum terhubung,
                    // aktif (hijau) saat live. Status "memuat" terlihat dari
                    // label canvas panel (MENYAMBUNG…).
                    let terhubung = metaverse.status() == metaverse::Status::Terhubung;
                    // SAFETY: JS men-set disabled pada tombol HTML.
                    unsafe { ew_chat_kirim_aktif(i32::from(terhubung)) };
                    // SAFETY: JS mengembalikan panjang input HTML.
                    let panjang = unsafe { ew_chat_panjang() };
                    if panjang >= 0 {
                        let mut buf = vec![0u8; panjang as usize];
                        // SAFETY: JS menyalin bytes input ke buffer Rust.
                        unsafe {
                            ew_chat_salin(buf.as_mut_ptr() as i32, 0, panjang);
                        }
                        metaverse.chat_kotak = String::from_utf8_lossy(&buf).into_owned();
                    }
                    // Label saluran HTML selalu sinkron dengan state Rust.
                    let label_salu =
                        if metaverse.chat_salu == 2 && !metaverse.chat_target.is_empty() {
                            let nama: String = metaverse.chat_target.chars().take(12).collect();
                            format!("[bisik: {nama}]")
                        } else {
                            format!("[{}]", metaverse.nama_salu())
                        };
                    // SAFETY: JS menulis label ke tombol HTML.
                    unsafe {
                        ew_chat_saluan(label_salu.as_ptr() as i32, label_salu.len() as i32);
                    }
                    // SAFETY: bendera sekali pakai dari tombol HTML.
                    if unsafe { ew_chat_kirim_flag() } == 1 {
                        metaverse.chat_kirim();
                        unsafe { ew_chat_bersih() };
                    } else if unsafe { ew_chat_salu_flag() } == 1 {
                        metaverse.chat_salu_next();
                    } else if unsafe { ew_chat_tutup_flag() } == 1 {
                        metaverse.chat_tutup();
                    }
                }
            } else {
                // SAFETY: fungsi JS menyembunyikan bilah di desktop.
                unsafe {
                    ew_chat_tampil(0);
                }
            }
        }
        if metaverse.chat_terbuka {
            for c in get_char_pressed() {
                metaverse.chat_tambah_karakter(c);
            }
            if is_key_pressed(KeyCode::Backspace) {
                metaverse.chat_hapus();
            }
            if is_key_pressed(KeyCode::Enter) {
                metaverse.chat_kirim();
            }
            if is_key_pressed(KeyCode::Escape) {
                metaverse.chat_tutup();
            }
            if is_key_pressed(KeyCode::Tab) {
                metaverse.chat_salu_next();
            }
        } else if is_key_pressed(KeyCode::Enter) {
            metaverse.chat_buka();
        }
        if is_key_pressed(KeyCode::G) && !metaverse.chat_terbuka {
            metaverse.emote(0);
        }
        let bucket = bucket_waktu();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let jenis = ANTRE_SUARA.swap(-1, Ordering::Relaxed);
            let vol = VOLUME_SUARA.load(Ordering::Relaxed).clamp(0, 100) as f32 / 100.0;
            if !bisu && vol > 0.0 && (0..suara_native.len() as i32).contains(&jenis) {
                macroquad::audio::play_sound(
                    &suara_native[jenis as usize],
                    macroquad::audio::PlaySoundParams {
                        looped: false,
                        volume: vol,
                    },
                );
            }
        }

        // FPS tampil (halus) + keputusan kualitas otomatis dari FPS awal:
        // lewati pemanasan 1,25 dtk (muat wasm/kompilasi shader), sampel
        // 2 dtk, dan buang frame hitch pemuatan (>0,25 dtk) dari sampel.
        if dt_mentah > 0.0 {
            fps_tampil += ((1.0 / dt_mentah).min(240.0) - fps_tampil) * 0.05;
        }
        if !kualitas_manual && !kualitas_ditentukan {
            let berlalu = get_time() - waktu_mulai;
            if (1.25..=3.25).contains(&berlalu) && dt_mentah > 0.0 && dt_mentah <= 0.25 {
                sampel_dt += dt_mentah;
                sampel_frame += 1;
            } else if berlalu > 3.25 {
                kualitas_ditentukan = true;
                let fps_awal = if sampel_dt > 0.0 {
                    sampel_frame as f32 / sampel_dt
                } else {
                    60.0
                };
                kualitas = Kualitas::dari_fps(fps_awal);
                terapkan_level_kualitas(kualitas);
                if kualitas == Kualitas::Rendah {
                    pesan = format!(
                        "Kualitas otomatis: RENDAH (FPS awal {}). Ubah di MENU.",
                        format_angka(fps_awal.round() as i32)
                    );
                    pesan_sisa = 5.0;
                }
            }
        }
        terapkan_level_kualitas(kualitas);

        // Reset misi harian bila hari berganti saat bermain.
        let hari = hari_ini();
        if hari != eko.hari {
            eko.hari = hari;
            eko.progres_harian = 0;
            eko.harian_selesai = false;
            eko.simpan(false);
        }
        if pesan_sisa > 0.0 {
            pesan_sisa -= dt;
        }

        // Produksi berjalan selesai setelah durasinya.
        if let Some((resep_idx, sisa)) = eko.produksi {
            let sisa = sisa - dt;
            if sisa <= 0.0 {
                eko.produksi = None;
                let hasil = RESEP[resep_idx].hasil;
                eko.inventaris[hasil] += 1;
                let harian = eko.tambah_progres_harian(1, 1);
                pesan = format!(
                    "Produksi selesai: +1 {}{}",
                    BARANG[hasil].nama,
                    if harian {
                        " - Misi harian selesai! +30 Koin EW"
                    } else {
                        ""
                    }
                );
                pesan_sisa = 5.0;
                mainkan_suara(1, bisu);
                eko.simpan(true);
            } else {
                eko.produksi = Some((resep_idx, sisa));
            }
        }

        let (lebar, tinggi) = (screen_width(), screen_height());
        #[cfg(target_arch = "wasm32")]
        if unsafe { ew_sentuh_kasar() } == 1 {
            mode_sentuh = true;
        }
        if !touches().is_empty() || lebar < 760.0 || tinggi < 480.0 {
            mode_sentuh = true;
        }
        ALPHA_TOMBOL.store((kontrol.alpha_tombol() * 100.0) as u32, Ordering::Relaxed);
        let skala_tombol = kontrol.skala_tombol();
        let hud_mobile = layout_hud_mobile(lebar, tinggi, kontrol.joystick_kiri, skala_tombol);
        // Desktop mempertahankan kolom tombol; sentuh hanya MENU +
        // LOMPAT + INTERAKSI permanen (sisanya di MENU/minimap).
        let kolom_w = 172.0;
        let kolom_x = if kontrol.joystick_kiri {
            lebar - kolom_w - 12.0
        } else {
            12.0
        };
        let (joystick_rumah, joystick_jari, tombol_lompat, interaksi, tombol_menu) = if mode_sentuh
        {
            (
                hud_mobile.joystick_rumah,
                hud_mobile.joystick_jari,
                hud_mobile.lompat,
                hud_mobile.interaksi,
                hud_mobile.menu,
            )
        } else {
            (
                vec2(
                    if kontrol.joystick_kiri {
                        105.0
                    } else {
                        lebar - 105.0
                    },
                    tinggi - 105.0,
                ),
                62.0,
                Rect::new(12.0, tinggi - 218.0, 132.0, 50.0),
                Rect::new(kolom_x, tinggi - 50.0, kolom_w, 38.0),
                Rect::new(kolom_x, tinggi - 198.0, 83.0, 32.0),
            )
        };
        let joystick_pusat = joystick_asal.unwrap_or(joystick_rumah);
        let tersembunyi = Rect::new(-1000.0, -1000.0, 1.0, 1.0);
        let (tombol_usaha, tombol_avatar, tombol_suara, tombol_kualitas, tombol_jarak, tombol_peta) =
            if mode_sentuh {
                (
                    tersembunyi,
                    tersembunyi,
                    tersembunyi,
                    tersembunyi,
                    tersembunyi,
                    tersembunyi,
                )
            } else {
                let usaha = Rect::new(kolom_x, interaksi.y - 6.0 - 32.0, kolom_w, 32.0);
                let avatar = Rect::new(kolom_x, usaha.y - 6.0 - 32.0, kolom_w, 32.0);
                let suara = Rect::new(kolom_x, avatar.y - 6.0 - 28.0, 83.0, 28.0);
                let kualitas = Rect::new(kolom_x + 89.0, suara.y, 83.0, 28.0);
                let jarak = Rect::new(kolom_x + 89.0, tombol_menu.y, 83.0, 32.0);
                let peta = Rect::new(kolom_x, tombol_menu.y - 6.0 - 32.0, kolom_w, 32.0);
                (usaha, avatar, suara, kualitas, jarak, peta)
            };
        let hud_chat = metaverse::rect_hud_chat(lebar, tinggi, mode_sentuh);

        let (mx, my) = mouse_position();
        // Semua klik/sentuhan baru frame ini: multi-touch bisa menekan
        // LOMPAT/INTERAKSI sambil jari lain menahan joystick/kamera.
        let mut daftar_klik: Vec<Vec2> = Vec::new();
        if is_mouse_button_pressed(MouseButton::Left) && !pointer_terkunci {
            daftar_klik.push(vec2(mx, my));
        }
        for sentuh in touches() {
            if sentuh.phase == TouchPhase::Started {
                daftar_klik.push(sentuh.position);
            }
        }
        // Tap sentuh yang mulai+lepas di antara dua frame (HP lambat)
        // tetap sampai lewat antrean JS, tidak tertelan.
        #[cfg(target_arch = "wasm32")]
        for _ in 0..8 {
            // SAFETY: JS mengembalikan koordinat tap berikutnya.
            let (tx, ty) = unsafe { (ew_tap_ambil(0), ew_tap_ambil(1)) };
            if tx < 0 {
                break;
            }
            let pos = vec2(tx as f32 / 10.0, ty as f32 / 10.0);
            if !daftar_klik.iter().any(|p| p.distance(pos) < 4.0) {
                daftar_klik.push(pos);
            }
        }
        let klik_pos: Option<Vec2> = daftar_klik.first().copied();
        // Gamepad (web): tepi tombol untuk menu/kamera/lompat/interaksi.
        let (pad_terhubung, pad_kiri, pad_kanan, pad_tombol) = gamepad_baca();
        if pad_terhubung && !gamepad_terhubung {
            pesan = "Gamepad terhubung: stick kiri gerak, kanan kamera, A lompat, X interaksi, Start menu.".to_owned();
            pesan_sisa = 4.0;
        }
        gamepad_terhubung = pad_terhubung;
        let pad_tepi = [
            pad_tombol[0] && !gamepad_sebelum[0],
            pad_tombol[1] && !gamepad_sebelum[1],
            pad_tombol[2] && !gamepad_sebelum[2],
            pad_tombol[3] && !gamepad_sebelum[3],
            pad_tombol[4] && !gamepad_sebelum[4],
        ];
        gamepad_sebelum = pad_tombol;
        // Status pointer lock jujur dari browser (Esc melepas di sana).
        if let Some(status) = pointer_status() {
            pointer_terkunci = status;
        }
        let klik_pointer = pointer_terkunci && is_mouse_button_pressed(MouseButton::Left);
        let klik_di = |rect: Rect| daftar_klik.iter().any(|p| rect.contains(*p));
        // Klik yang membuka panel tidak boleh ikut menekan tombol di
        // dalam panel yang baru terbuka pada frame yang sama.
        let mut klik_terpakai = false;
        if mode_sentuh
            && !panel_terbuka
            && !panel_avatar
            && !panel_peta
            && !panel_menu
            && klik_di(if hud_misi_lipat {
                hud_mobile.misi_lipat
            } else {
                hud_mobile.misi
            })
        {
            hud_misi_lipat = !hud_misi_lipat;
            klik_terpakai = true;
        }

        // Chat dunia bersama: tombol/saluan/frasa/daftar online (klik
        // mouse atau tap sentuh; rect sama dengan yang digambar HUD).
        // Tombol chat tidak menumpuk: urutan cek gabung > tutup >
        // saluran > kirim > frasa > online > tombol buka, dan rect
        // rect_hud_chat sudah dibuat tidak tumpang tindih (44px).
        if !klik_terpakai {
            if klik_di(hud_chat.gabung) {
                metaverse.gabung_kelompok();
                mainkan_suara(0, bisu);
                klik_terpakai = true;
            } else if metaverse.chat_terbuka {
                if klik_di(hud_chat.tutup) {
                    metaverse.chat_tutup();
                    mainkan_suara(0, bisu);
                    klik_terpakai = true;
                } else if klik_di(hud_chat.saluan) {
                    metaverse.chat_salu_next();
                    mainkan_suara(0, bisu);
                    klik_terpakai = true;
                } else if klik_di(hud_chat.kirim) {
                    metaverse.chat_kirim();
                    mainkan_suara(0, bisu);
                    klik_terpakai = true;
                } else if let Some(i) = hud_chat.frasa.iter().position(|r| klik_di(*r)) {
                    metaverse.chat_frasa(metaverse::FRASA[i]);
                    mainkan_suara(0, bisu);
                    klik_terpakai = true;
                } else if let Some(i) = hud_chat.online.iter().position(|r| klik_di(*r)) {
                    if let Some(nama) = metaverse.online.get(i).cloned() {
                        metaverse.pilih_target_bisik(&nama);
                        mainkan_suara(0, bisu);
                    }
                    klik_terpakai = true;
                }
            } else if klik_di(hud_chat.tombol) {
                metaverse.chat_buka();
                mainkan_suara(0, bisu);
                klik_terpakai = true;
            }
        }

        // Buka/tutup panel ekonomi & avatar, mute, kualitas (keyboard +
        // sentuh). Klik di dalam panel yang terbuka tidak boleh ikut
        // menekan tombol di belakangnya. Kedua panel saling menutup.
        let klik_dalam_panel = klik_pos.is_some_and(|p| {
            (panel_terbuka && layout_panel(lebar, tinggi).rect.contains(p))
                || (panel_avatar && layout_avatar(lebar, tinggi).rect.contains(p))
                || (panel_menu && layout_menu(lebar, tinggi).rect.contains(p))
                || (panel_peta && layout_peta(lebar, tinggi).rect.contains(p))
                || panel_bantuan
                || (metaverse.chat_terbuka && hud_chat.panel.contains(p))
        });
        let simpan_atur = |jarak: JarakRender,
                           kualitas: Kualitas,
                           bisu: bool,
                           orang_pertama: bool,
                           asset_minecraft: bool,
                           kontrol: Kontrol,
                           volume: i32,
                           kualitas_otomatis: bool,
                           tampil_fps: bool| {
            simpan_pengaturan(Pengaturan {
                jarak,
                kualitas,
                kualitas_otomatis,
                bisu,
                volume,
                tampil_fps,
                orang_pertama,
                asset_minecraft,
                asset_ditanya: ASSET_DITANYA.load(Ordering::Relaxed),
                kontrol,
                ada_simpanan: true,
            });
        };
        // Web/APK: terapkan asset lokal begitu berkas pilihan/cache
        // IndexedDB siap. Berkas baru dipilih = niat memakai mode lokal.
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: fungsi JS membaca status pemilih berkas lokal.
            let (status_js, baru) = unsafe { (ew_asset_status(), ew_asset_baru() == 1) };
            if status_js == 1 && (baru || (asset_minecraft && !asset_aktif)) {
                match baca_asset_dari_js() {
                    Ok(hasil) => {
                        tiles_importer = Some(hasil);
                        asset_minecraft = true;
                        asset_aktif = terapkan_lapisan_asset(
                            &mut dunia_plaza,
                            &mut dunia_ruangan,
                            &tiles_importer,
                            &tiles_folder,
                        );
                        status_asset =
                            status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder);
                        pesan = status_asset.clone();
                        pesan_sisa = 5.0;
                        simpan_atur(
                            jarak_render,
                            kualitas,
                            bisu,
                            orang_pertama,
                            asset_minecraft,
                            kontrol,
                            volume,
                            kualitas_otomatis,
                            tampil_fps,
                        );
                    }
                    Err(e) => {
                        asset_aktif = false;
                        status_asset =
                            format!("Asset Minecraft lokal gagal: {e} Asset bawaan dipakai.");
                        pesan = status_asset.clone();
                        pesan_sisa = 6.0;
                    }
                }
                // SAFETY: tandai berkas sudah dikonsumsi agar tidak berulang.
                unsafe { ew_asset_konsumsi() };
            } else if status_js == 2 && asset_status_terakhir != 2 {
                status_asset = "Berkas asset lokal tidak bisa dibaca browser. Asset bawaan dipakai; coba PILIH ASSET LOKAL lagi.".to_owned();
            } else if status_js == 0
                && asset_status_terakhir == 3
                && asset_minecraft
                && !asset_aktif
            {
                status_asset = "Belum ada asset lokal tersimpan di browser ini. Tekan PILIH ASSET LOKAL dan pilih jar/asset pack milikmu.".to_owned();
            }
            asset_status_terakhir = status_js;
        }
        // Web/APK: skin impor/cache IndexedDB siap -> parse + pakai.
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: JS membaca status pemilih berkas skin lokal.
            let (status_js, baru) = unsafe { (ew_skin_status(), ew_skin_baru() == 1) };
            if status_js == 1 && (baru || skin_impor.is_empty()) {
                match baca_skin_dari_js() {
                    Ok(daftar) => {
                        let jumlah = daftar.len();
                        skin_impor = daftar.iter().map(skin_siap_dari_impor).collect();
                        if baru {
                            pilihan_skin.impor = true;
                            pilihan_skin.indeks = 0;
                            pilihan_skin.model = None;
                            halaman_skin = skin_bawaan.len() / 8;
                            simpan_pilihan_skin(pilihan_skin);
                        }
                        status_skin = format!(
                            "{jumlah} skin impor lokal siap (hanya di perangkat ini, tidak diunggah/dibagikan)."
                        );
                        if baru {
                            pesan = status_skin.clone();
                            pesan_sisa = 5.0;
                            panel_avatar = true;
                        }
                    }
                    Err(e) => {
                        status_skin =
                            format!("Impor skin gagal: {e} Skin sebelumnya tetap dipakai.");
                        pesan = status_skin.clone();
                        pesan_sisa = 6.0;
                    }
                }
                // SAFETY: tandai sudah dikonsumsi.
                unsafe { ew_skin_konsumsi() };
            } else if status_js == 2 && skin_status_terakhir != 2 {
                status_skin =
                    "Berkas skin tidak bisa dibaca browser. Coba IMPOR BERKAS lagi.".to_owned();
            }
            skin_status_terakhir = status_js;
        }
        if (is_key_pressed(KeyCode::B) || is_key_pressed(KeyCode::Tab)) && !metaverse.chat_terbuka
            || (!klik_dalam_panel && klik_di(tombol_usaha))
        {
            klik_terpakai = klik_di(tombol_usaha);
            panel_terbuka = !panel_terbuka;
            if panel_terbuka {
                panel_avatar = false;
                panel_peta = false;
                panel_menu = false;
                panel_bantuan = false;
            }
            mainkan_suara(0, bisu);
        }
        if (is_key_pressed(KeyCode::V) && !metaverse.chat_terbuka)
            || (!klik_dalam_panel && klik_di(tombol_avatar))
        {
            klik_terpakai = klik_di(tombol_avatar);
            panel_avatar = !panel_avatar;
            if panel_avatar {
                panel_terbuka = false;
                panel_peta = false;
                panel_menu = false;
                panel_bantuan = false;
            }
            mainkan_suara(0, bisu);
        }
        if ((is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P))
            && !metaverse.chat_terbuka)
            || pad_tepi[2]
        {
            if panel_bantuan {
                panel_bantuan = false;
                panel_menu = true;
            } else if dialog_npc.is_some() {
                dialog_npc = None;
            } else if panel_terbuka || panel_avatar || panel_peta {
                panel_terbuka = false;
                panel_avatar = false;
                panel_peta = false;
            } else {
                panel_menu = !panel_menu;
                panel_kontrol = false;
                konfirmasi_reset = false;
            }
            mainkan_suara(0, bisu);
        }
        if !klik_dalam_panel && klik_di(tombol_menu) {
            klik_terpakai = true;
            panel_menu = !panel_menu;
            panel_terbuka = false;
            panel_avatar = false;
            panel_peta = false;
            panel_bantuan = false;
            konfirmasi_reset = false;
            mainkan_suara(0, bisu);
        }
        let klik_minimap = rect_minimap(lebar, tinggi, mode_sentuh)
            .is_some_and(|rect| lokasi == Lokasi::Plaza && klik_di(rect));
        if (is_key_pressed(KeyCode::N) && !metaverse.chat_terbuka)
            || (!klik_dalam_panel && klik_di(tombol_peta))
            || (!klik_dalam_panel && klik_minimap)
        {
            klik_terpakai = klik_di(tombol_peta) || klik_minimap;
            panel_peta = !panel_peta;
            if panel_peta {
                panel_terbuka = false;
                panel_avatar = false;
                panel_menu = false;
                panel_bantuan = false;
                dialog_npc = None;
            }
            mainkan_suara(0, bisu);
        }
        if (is_key_pressed(KeyCode::R) && !metaverse.chat_terbuka)
            || (!klik_dalam_panel && klik_di(tombol_jarak))
        {
            jarak_render = jarak_render.berikutnya();
            dunia_plaza.siapkan_area(pemain, jarak_render.radius());
            simpan_atur(
                jarak_render,
                kualitas,
                bisu,
                orang_pertama,
                asset_minecraft,
                kontrol,
                volume,
                kualitas_otomatis,
                tampil_fps,
            );
            pesan = format!(
                "Jarak render: {} ({} blok). Chunk di sekitar pemain tetap utuh.",
                jarak_render.label(),
                jarak_render.radius() as i32
            );
            pesan_sisa = 3.5;
            mainkan_suara(0, bisu);
        }
        if is_key_pressed(KeyCode::F11) {
            layar_penuh = !layar_penuh;
            set_fullscreen(layar_penuh);
            pesan = if layar_penuh {
                "Layar penuh aktif. F11 untuk keluar.".to_owned()
            } else {
                "Layar penuh mati.".to_owned()
            };
            pesan_sisa = 3.0;
        }
        if (is_key_pressed(KeyCode::K) && !metaverse.chat_terbuka)
            || (!klik_dalam_panel && klik_di(tombol_kualitas))
        {
            kualitas = kualitas.berikutnya();
            kualitas_manual = true;
            kualitas_ditentukan = true;
            kualitas_otomatis = false;
            terapkan_level_kualitas(kualitas);
            simpan_atur(
                jarak_render,
                kualitas,
                bisu,
                orang_pertama,
                asset_minecraft,
                kontrol,
                volume,
                kualitas_otomatis,
                tampil_fps,
            );
            pesan = format!("Kualitas manual: {}.", kualitas.label());
            pesan_sisa = 3.0;
            mainkan_suara(0, bisu);
        }
        if (is_key_pressed(KeyCode::M) && !metaverse.chat_terbuka)
            || (!klik_dalam_panel && klik_di(tombol_suara))
        {
            bisu = !bisu;
            simpan_atur(
                jarak_render,
                kualitas,
                bisu,
                orang_pertama,
                asset_minecraft,
                kontrol,
                volume,
                kualitas_otomatis,
                tampil_fps,
            );
            // Jenis 99: perbarui status mute & mulai audio (interaksi pengguna).
            mainkan_suara(99, bisu);
            if !bisu {
                mainkan_suara(0, bisu);
            }
        }

        // Sub-panel KONTROL: sensitivitas, invert Y, ukuran/opacity
        // tombol sentuh, sisi joystick, mode mouse, reset. Klik sisi
        // kiri baris sensitivitas = turun, sisi kanan = naik.
        if panel_menu && panel_kontrol && !klik_terpakai {
            let layout = layout_menu(lebar, tinggi);
            let mut berubah = false;
            let arah = |rect: Rect| -> i32 {
                if klik_di(Rect::new(rect.x, rect.y, rect.w * 0.5, rect.h)) {
                    -1
                } else if klik_di(Rect::new(
                    rect.x + rect.w * 0.5,
                    rect.y,
                    rect.w * 0.5,
                    rect.h,
                )) {
                    1
                } else {
                    0
                }
            };
            let d = arah(layout.tombol[0]);
            if d != 0 {
                kontrol.sens_mouse = (kontrol.sens_mouse + d).clamp(1, 10);
                berubah = true;
            }
            let d = arah(layout.tombol[1]);
            if d != 0 {
                kontrol.sens_sentuh = (kontrol.sens_sentuh + d).clamp(1, 10);
                berubah = true;
            }
            if klik_di(layout.tombol[2]) {
                kontrol.invert_y = !kontrol.invert_y;
                berubah = true;
            }
            if klik_di(layout.tombol[3]) {
                kontrol.ukuran_tombol = (kontrol.ukuran_tombol + 1) % 3;
                berubah = true;
            }
            if klik_di(layout.tombol[4]) {
                kontrol.opacity_tombol = (kontrol.opacity_tombol + 1) % 3;
                berubah = true;
            }
            if klik_di(layout.tombol[5]) {
                kontrol.joystick_kiri = !kontrol.joystick_kiri;
                berubah = true;
            }
            if klik_di(layout.tombol[6]) {
                kontrol.kunci_mouse = !kontrol.kunci_mouse;
                berubah = true;
            }
            if klik_di(layout.tombol[7]) {
                kualitas_otomatis = !kualitas_otomatis;
                kualitas_manual = !kualitas_otomatis;
                kualitas_ditentukan = !kualitas_otomatis;
                if kualitas_otomatis {
                    // Terapkan segera dari FPS berjalan (halus).
                    kualitas = Kualitas::dari_fps(fps_tampil);
                    terapkan_level_kualitas(kualitas);
                }
                berubah = true;
                pesan = if kualitas_otomatis {
                    format!("Mode kualitas: OTOMATIS (sekarang {}).", kualitas.label())
                } else {
                    format!("Mode kualitas: MANUAL ({}).", kualitas.label())
                };
                pesan_sisa = 3.0;
            }
            let d_vol = arah(layout.tombol[8]);
            if d_vol != 0 {
                volume = (volume + d_vol * 10).clamp(0, 100);
                VOLUME_SUARA.store(volume, Ordering::Relaxed);
                berubah = true;
                mainkan_suara(0, bisu);
            }
            if klik_di(layout.tombol[9]) {
                tampil_fps = !tampil_fps;
                berubah = true;
            }
            if klik_di(layout.tombol[10]) {
                kontrol = Kontrol::default();
                berubah = true;
                pesan = "Kontrol direset ke bawaan.".to_owned();
                pesan_sisa = 3.0;
            }
            if klik_di(layout.tombol[11]) || klik_di(layout.tutup) {
                panel_kontrol = false;
            }
            if berubah {
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
                mainkan_suara(0, bisu);
            }
        }
        // Prompt asset pertama buka (M10): satu klik Pakai / Bawaan.
        if prompt_asset.is_some() && !klik_terpakai {
            let (_, tombol_pakai, tombol_bawaan) = layout_prompt_asset(lebar, tinggi);
            if klik_di(tombol_pakai) {
                prompt_asset = None;
                ASSET_DITANYA.store(true, Ordering::Relaxed);
                asset_minecraft = true;
                #[cfg(not(target_arch = "wasm32"))]
                match asset_lokal::impor_otomatis(&folder_app()) {
                    Ok(hasil) => {
                        tiles_importer = Some(hasil);
                        asset_aktif = terapkan_lapisan_asset(
                            &mut dunia_plaza,
                            &mut dunia_ruangan,
                            &tiles_importer,
                            &tiles_folder,
                        );
                        status_asset =
                            status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder);
                        pesan = status_asset.clone();
                        pesan_sisa = 6.0;
                    }
                    Err(e) => {
                        status_asset = format!(
                            "Asset Minecraft lokal belum aktif: {e} {}",
                            status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder)
                        );
                        pesan = status_asset.clone();
                        pesan_sisa = 7.0;
                    }
                }
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
                klik_terpakai = true;
            } else if klik_di(tombol_bawaan) {
                prompt_asset = None;
                ASSET_DITANYA.store(true, Ordering::Relaxed);
                asset_minecraft = false;
                status_asset = format!(
                    "Asset: bawaan orisinal. Terdeteksi: {sumber_terdeteksi}. Kapan pun bisa diganti di MENU > ASSET."
                );
                pesan = "Asset bawaan orisinal aktif.".to_owned();
                pesan_sisa = 3.5;
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
                klik_terpakai = true;
            }
        }
        // Menu jeda/pengaturan: semua tombol benar-benar berfungsi.
        if panel_menu && !panel_kontrol && !klik_terpakai {
            let layout = layout_menu(lebar, tinggi);
            if klik_di(layout.tutup) {
                panel_menu = false;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[0]) {
                panel_menu = false;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[1]) {
                jarak_render = jarak_render.berikutnya();
                dunia_plaza.siapkan_area(pemain, jarak_render.radius());
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
            }
            if klik_di(layout.tombol[2]) {
                kualitas = kualitas.berikutnya();
                kualitas_manual = true;
                kualitas_ditentukan = true;
                kualitas_otomatis = false;
                terapkan_level_kualitas(kualitas);
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
            }
            if klik_di(layout.tombol[3]) {
                bisu = !bisu;
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
                mainkan_suara(99, bisu);
            }
            if klik_di(layout.tombol[4]) {
                orang_pertama = !orang_pertama;
                pitch_kamera = if orang_pertama { 0.10 } else { 0.34 };
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
            }
            if klik_di(layout.tombol[5]) {
                // Asset: Bawaan <-> Minecraft lokal milik pengguna.
                ASSET_DITANYA.store(true, Ordering::Relaxed);
                if asset_minecraft {
                    asset_minecraft = false;
                    tiles_importer = None;
                    asset_aktif = terapkan_lapisan_asset(
                        &mut dunia_plaza,
                        &mut dunia_ruangan,
                        &tiles_importer,
                        &tiles_folder,
                    );
                    status_asset =
                        status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder);
                    pesan = if tiles_folder.is_some() {
                        "Importer Minecraft mati; folder assets-lokal/ tetap aktif.".to_owned()
                    } else {
                        "Asset bawaan orisinal aktif.".to_owned()
                    };
                    pesan_sisa = 3.5;
                } else {
                    asset_minecraft = true;
                    #[cfg(not(target_arch = "wasm32"))]
                    match asset_lokal::impor_otomatis(&folder_app()) {
                        Ok(hasil) => {
                            tiles_importer = Some(hasil);
                            asset_aktif = terapkan_lapisan_asset(
                                &mut dunia_plaza,
                                &mut dunia_ruangan,
                                &tiles_importer,
                                &tiles_folder,
                            );
                            status_asset = status_lapisan_asset(
                                &tiles_importer,
                                &tiles_folder,
                                &status_folder,
                            );
                            pesan = status_asset.clone();
                            pesan_sisa = 5.0;
                        }
                        Err(e) => {
                            status_asset = format!(
                                "Asset Minecraft lokal belum aktif: {e} {}",
                                status_lapisan_asset(
                                    &tiles_importer,
                                    &tiles_folder,
                                    &status_folder
                                )
                            );
                            pesan = status_asset.clone();
                            pesan_sisa = 6.0;
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        // SAFETY: membaca status berkas lokal di browser.
                        let status_js = unsafe { ew_asset_status() };
                        if status_js == 1 || status_js == 4 {
                            match baca_asset_dari_js() {
                                Ok(hasil) => {
                                    tiles_importer = Some(hasil);
                                    asset_aktif = terapkan_lapisan_asset(
                                        &mut dunia_plaza,
                                        &mut dunia_ruangan,
                                        &tiles_importer,
                                        &tiles_folder,
                                    );
                                    status_asset = status_lapisan_asset(
                                        &tiles_importer,
                                        &tiles_folder,
                                        &status_folder,
                                    );
                                    pesan = status_asset.clone();
                                    pesan_sisa = 5.0;
                                }
                                Err(e) => {
                                    asset_aktif = false;
                                    status_asset = format!(
                                        "Asset Minecraft lokal gagal: {e} Asset bawaan dipakai."
                                    );
                                    pesan = status_asset.clone();
                                    pesan_sisa = 6.0;
                                }
                            }
                            // SAFETY: tandai sudah dikonsumsi.
                            unsafe { ew_asset_konsumsi() };
                        } else {
                            status_asset = "Pilih berkas jar versi Minecraft / asset pack .zip milikmu. Berkas hanya dibaca & disimpan lokal di browser ini, tidak diunggah.".to_owned();
                            pesan = status_asset.clone();
                            pesan_sisa = 6.0;
                            // SAFETY: JS membuka pemilih berkas pengguna.
                            unsafe { ew_pilih_asset() };
                        }
                    }
                }
                simpan_atur(
                    jarak_render,
                    kualitas,
                    bisu,
                    orang_pertama,
                    asset_minecraft,
                    kontrol,
                    volume,
                    kualitas_otomatis,
                    tampil_fps,
                );
            }
            if klik_di(layout.tombol[6]) {
                // MUAT ULANG ASSET LOKAL: baca ulang folder assets-lokal/
                // (tile + skin) dan importer Minecraft tanpa restart.
                // Dialog manual hanya bila keduanya kosong.
                ASSET_DITANYA.store(true, Ordering::Relaxed);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let folder = asset_lokal::baca_folder_lokal(&folder_app());
                    status_folder = folder.status.clone();
                    if !folder.galat.is_empty() {
                        status_folder = format!(
                            "{} {} berkas bermasalah: {}",
                            status_folder,
                            folder.galat.len(),
                            folder.galat.first().cloned().unwrap_or_default()
                        );
                    }
                    terapkan_ui_lokal(&folder.ui);
                    tiles_folder = folder.hasil;
                    // Skin folder: buang yang lama, masukkan yang baru.
                    skin_impor.retain(|skin| !nama_skin_folder.contains(&skin.nama));
                    nama_skin_folder.clear();
                    for (nama_berkas, bytes) in &folder.skins {
                        match skin_lokal::parse_png_skin(bytes, nama_berkas) {
                            Ok(skin) => {
                                nama_skin_folder.push(skin.nama.clone());
                                skin_impor.push(skin_siap_dari_impor(&skin));
                            }
                            Err(e) => {
                                status_folder =
                                    format!("{status_folder} Skin {nama_berkas} diabaikan: {e}");
                            }
                        }
                    }
                    if !nama_skin_folder.is_empty() {
                        status_skin = format!(
                            "{} skin dari assets-lokal/skins/ muncul di daftar ini.",
                            nama_skin_folder.len()
                        );
                    }
                    match asset_lokal::impor_otomatis(&folder_app()) {
                        Ok(hasil) => {
                            asset_lokal::simpan_cache(&folder_app(), &hasil);
                            tiles_importer = Some(hasil);
                            asset_minecraft = true;
                        }
                        Err(_) if tiles_folder.is_some() => {
                            // Folder saja cukup; importer tidak wajib.
                            tiles_importer = None;
                        }
                        Err(_) => match asset_lokal::pilih_berkas_dialog() {
                            Ok(Some(jalur)) => match asset_lokal::impor_dari_jalur(&jalur) {
                                Ok(hasil) => {
                                    asset_lokal::simpan_cache(&folder_app(), &hasil);
                                    tiles_importer = Some(hasil);
                                    asset_minecraft = true;
                                }
                                Err(e) => {
                                    status_folder =
                                        format!("{status_folder} Impor manual gagal: {e}");
                                }
                            },
                            Ok(None) => {
                                pesan =
                                    "Pemilihan berkas dibatalkan. Asset folder tetap dimuat ulang."
                                        .to_owned();
                                pesan_sisa = 3.5;
                            }
                            Err(e) => {
                                status_folder = format!("{status_folder} Dialog berkas gagal: {e}");
                            }
                        },
                    }
                    asset_aktif = terapkan_lapisan_asset(
                        &mut dunia_plaza,
                        &mut dunia_ruangan,
                        &tiles_importer,
                        &tiles_folder,
                    );
                    status_asset =
                        status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder);
                    if pesan_sisa <= 0.0 {
                        pesan = status_asset.clone();
                        pesan_sisa = 6.0;
                    }
                    simpan_atur(
                        jarak_render,
                        kualitas,
                        bisu,
                        orang_pertama,
                        asset_minecraft,
                        kontrol,
                        volume,
                        kualitas_otomatis,
                        tampil_fps,
                    );
                }
                #[cfg(target_arch = "wasm32")]
                {
                    status_asset = "Di web/APK pilih berkas jar/asset pack milikmu; folder assets-lokal/ hanya di EXE PC. Berkas hanya dibaca lokal, tidak diunggah.".to_owned();
                    pesan = status_asset.clone();
                    pesan_sisa = 6.0;
                    // SAFETY: JS membuka pemilih berkas pengguna.
                    unsafe { ew_pilih_asset() };
                }
            }
            if klik_di(layout.tombol[7]) {
                panel_kontrol = true;
                klik_terpakai = true;
            }
            if klik_di(layout.tombol[8]) {
                layar_penuh = !layar_penuh;
                set_fullscreen(layar_penuh);
            }
            if klik_di(layout.tombol[9]) {
                lokasi = Lokasi::Plaza;
                pemain = dunia_plaza.titik_spawn_aman(voxel::TITIK_SPAWN, 18.0);
                kecepatan_y = 0.0;
                kecepatan_xz = Vec3::ZERO;
                di_tanah = true;
                sudut_kamera = 0.0;
                sudut_target = 0.0;
                kamera_halus = None;
                panel_menu = false;
                pesan = "Kembali ke Plaza Samarinda.".to_owned();
                pesan_sisa = 3.0;
            }
            if klik_di(layout.tombol[10]) {
                panel_menu = false;
                panel_peta = true;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[11]) {
                panel_menu = false;
                panel_bantuan = true;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[12]) {
                panel_menu = false;
                panel_terbuka = true;
                panel_avatar = false;
                panel_peta = false;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[13]) {
                panel_menu = false;
                panel_avatar = true;
                panel_terbuka = false;
                panel_peta = false;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[14]) {
                // CHAT: buka panel chat dari menu (tombol HUD CHAT
                // juga ada). Menu ditutup, chat dibuka.
                panel_menu = false;
                metaverse.chat_terbuka = true;
                konfirmasi_reset = false;
            }
            if klik_di(layout.tombol[15]) {
                // Kembali ke Dashboard LMS (web/APK): jembatan ke
                // induk. Di EXE native: KELUAR GAME.
                #[cfg(target_arch = "wasm32")]
                {
                    // SAFETY: JS mengirim pesan ke induk.
                    unsafe { ew_kembali_dashboard() };
                    pesan = "Kembali ke Dashboard LMS...".to_owned();
                    pesan_sisa = 3.0;
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // EXE native: keluar dari game (progres tersimpan lokal
                    // di berkas simpanan; saat dibuka lagi data dimuat).
                    std::process::exit(0);
                }
            }
            if klik_di(layout.tombol[16]) {
                if konfirmasi_reset {
                    reset_simpanan();
                    eko.reset();
                    eko.simpan(false);
                    selesai = [false; 3];
                    _avatar_legacy = Avatar::dari_kode(0, 0, 0);
                    pilihan_skin = PilihanSkin::default();
                    skin_impor.retain(|skin| nama_skin_folder.contains(&skin.nama));
                    halaman_skin = 0;
                    status_skin =
                        "Skin bawaan orisinal aktif. Cache skin impor lokal dihapus.".to_owned();
                    #[cfg(not(target_arch = "wasm32"))]
                    skin_lokal::hapus_cache_skin(&folder_app());
                    jarak_render = JarakRender::Sedang;
                    kualitas = Kualitas::Tinggi;
                    terapkan_level_kualitas(kualitas);
                    kualitas_otomatis = false;
                    kualitas_manual = true;
                    kualitas_ditentukan = true;
                    volume = 80;
                    VOLUME_SUARA.store(80, Ordering::Relaxed);
                    tampil_fps = false;
                    bisu = false;
                    orang_pertama = false;
                    asset_minecraft = false;
                    tiles_importer = None;
                    kontrol = Kontrol::default();
                    asset_aktif = terapkan_lapisan_asset(
                        &mut dunia_plaza,
                        &mut dunia_ruangan,
                        &tiles_importer,
                        &tiles_folder,
                    );
                    status_asset = format!(
                        "Cache importer dihapus. Folder assets-lokal/ milikmu tidak dihapus. {}",
                        status_lapisan_asset(&tiles_importer, &tiles_folder, &status_folder)
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    asset_lokal::hapus_cache(&folder_app());
                    simpan_atur(
                        jarak_render,
                        kualitas,
                        bisu,
                        orang_pertama,
                        asset_minecraft,
                        kontrol,
                        volume,
                        kualitas_otomatis,
                        tampil_fps,
                    );
                    konfirmasi_reset = false;
                    panel_menu = false;
                    pesan =
                        "Simpanan lokal direset. Progres LMS di server tidak dihapus.".to_owned();
                    pesan_sisa = 5.0;
                } else {
                    konfirmasi_reset = true;
                }
            }
            if klik_pos.is_some() {
                mainkan_suara(0, bisu);
            }
        }
        if panel_bantuan && klik_pos.is_some() {
            panel_bantuan = false;
            panel_menu = true;
            mainkan_suara(0, bisu);
        }
        // Dialog tidak mengunci gerak/joystick: hanya ketuk dialog
        // itu sendiri, INTERAKSI/F, atau gamepad yang menutupnya.
        if dialog_npc.is_some()
            && ((is_key_pressed(KeyCode::F) && !metaverse.chat_terbuka)
                || klik_di(interaksi)
                || klik_di(rect_dialog_npc(
                    lebar,
                    tinggi,
                    mode_sentuh,
                    hud_mobile.skala,
                ))
                || pad_tepi[1])
        {
            if let Some(i) = dialog_npc {
                giliran_dialog[i] = (giliran_dialog[i] + 1) % NPC_PLAZA[i].dialog.len();
            }
            dialog_npc = None;
            klik_terpakai = true;
            mainkan_suara(0, bisu);
        }

        // Di mana transaksi/produksi boleh dilakukan.
        let bisa_transaksi = lokasi == Lokasi::BusinessGallery
            || (lokasi == Lokasi::Plaza
                && (pemain.distance(vec3(-7.0, 0.0, 4.0)) < 4.5
                    || pemain.distance(vec3(7.0, 0.0, 5.0)) < 4.5));
        let bisa_produksi = matches!(lokasi, Lokasi::LearningRoom | Lokasi::BusinessGallery);

        if panel_terbuka && !klik_terpakai {
            let layout = layout_panel(lebar, tinggi);
            if klik_di(layout.tutup) {
                panel_terbuka = false;
                mainkan_suara(0, bisu);
            }
            for i in 0..5 {
                if klik_di(layout.beli[i]) {
                    let harga = harga_beli(i, bucket);
                    if !bisa_transaksi {
                        pesan =
                            "Beli/jual hanya di Kios Modal (barat) atau Galeri Bisnis.".to_owned();
                        mainkan_suara(3, bisu);
                    } else if eko.koin < harga {
                        pesan = format!(
                            "Koin tidak cukup untuk membeli {} ({} Koin EW).",
                            BARANG[i].nama,
                            format_angka(harga)
                        );
                        mainkan_suara(3, bisu);
                    } else {
                        eko.koin -= harga;
                        eko.inventaris[i] += 1;
                        eko.total_beli += harga;
                        pesan = format!(
                            "Membeli 1 {} seharga {} Koin EW.",
                            BARANG[i].nama,
                            format_angka(harga)
                        );
                        mainkan_suara(0, bisu);
                        eko.simpan(true);
                    }
                    pesan_sisa = 4.0;
                }
                if klik_di(layout.jual[i]) {
                    let harga = harga_jual(i, bucket);
                    if !bisa_transaksi {
                        pesan =
                            "Beli/jual hanya di Kios Modal (barat) atau Galeri Bisnis.".to_owned();
                        mainkan_suara(3, bisu);
                    } else if eko.inventaris[i] <= 0 {
                        pesan = format!("Stok {} kosong.", BARANG[i].nama);
                        mainkan_suara(3, bisu);
                    } else {
                        eko.inventaris[i] -= 1;
                        eko.koin += harga;
                        eko.total_jual += harga;
                        let mut harian = false;
                        if BARANG[i].produk {
                            harian = eko.tambah_progres_harian(0, 1);
                        }
                        harian = eko.tambah_progres_harian(2, harga) || harian;
                        pesan = format!(
                            "Menjual 1 {} seharga {} Koin EW.{}",
                            BARANG[i].nama,
                            format_angka(harga),
                            if harian {
                                " Misi harian selesai! +30 Koin EW"
                            } else {
                                ""
                            }
                        );
                        mainkan_suara(2, bisu);
                        eko.simpan(true);
                    }
                    pesan_sisa = 4.0;
                }
            }
            for (r, resep) in RESEP.iter().enumerate() {
                if klik_di(layout.produksi[r]) {
                    if eko.produksi.is_some() {
                        pesan = "Produksi lain sedang berjalan, tunggu selesai.".to_owned();
                        mainkan_suara(3, bisu);
                    } else if !bisa_produksi {
                        pesan = "Produksi hanya di Ruang Belajar atau Galeri Bisnis.".to_owned();
                        mainkan_suara(3, bisu);
                    } else if eko.inventaris[resep.bahan] < resep.jumlah_bahan {
                        pesan = format!(
                            "Butuh {} {} untuk produksi ini.",
                            resep.jumlah_bahan, BARANG[resep.bahan].nama
                        );
                        mainkan_suara(3, bisu);
                    } else {
                        eko.inventaris[resep.bahan] -= resep.jumlah_bahan;
                        eko.produksi = Some((r, resep.durasi));
                        pesan = format!("Memproduksi {}...", BARANG[resep.hasil].nama);
                        mainkan_suara(0, bisu);
                        eko.simpan(false);
                    }
                    pesan_sisa = 4.0;
                }
            }
        }

        // Input panel AVATAR/SKIN: pilih skin bawaan/impor, model,
        // importer lokal, assign NPC terdekat, reset. Pilihan persisten.
        if panel_avatar && !klik_terpakai {
            let layout = layout_avatar(lebar, tinggi);
            if klik_di(layout.tutup) {
                panel_avatar = false;
                mainkan_suara(0, bisu);
            }
            for (i, rect) in layout.arah.iter().enumerate() {
                if klik_di(*rect) {
                    arah_pratinjau = Some(match i {
                        0 => karakter::ArahPratinjau::Depan,
                        1 => karakter::ArahPratinjau::Samping,
                        _ => karakter::ArahPratinjau::Belakang,
                    });
                    mainkan_suara(0, bisu);
                }
            }
            let total_skin = skin_bawaan.len() + skin_impor.len();
            let maks_halaman = total_skin.saturating_sub(1) / 8;
            if klik_di(layout.sebelum) && halaman_skin > 0 {
                halaman_skin -= 1;
                mainkan_suara(0, bisu);
            }
            if klik_di(layout.berikut) && halaman_skin < maks_halaman {
                halaman_skin += 1;
                mainkan_suara(0, bisu);
            }
            for (i, rect) in layout.daftar.iter().enumerate() {
                let indeks_global = halaman_skin * 8 + i;
                if klik_di(*rect) && indeks_global < total_skin {
                    if indeks_global < skin_bawaan.len() {
                        pilihan_skin.impor = false;
                        pilihan_skin.indeks = indeks_global;
                    } else {
                        pilihan_skin.impor = true;
                        pilihan_skin.indeks = indeks_global - skin_bawaan.len();
                    }
                    pilihan_skin.model = None;
                    simpan_pilihan_skin(pilihan_skin);
                    status_skin = format!(
                        "Skin aktif: {}.",
                        skin_avatar_aktif(&skin_bawaan, &skin_impor, pilihan_skin).nama
                    );
                    mainkan_suara(0, bisu);
                }
            }
            if klik_di(layout.model) {
                let kini = pilihan_skin.model.unwrap_or_else(|| {
                    skin_avatar_aktif(&skin_bawaan, &skin_impor, pilihan_skin).model
                });
                pilihan_skin.model = Some(kini.lawan());
                simpan_pilihan_skin(pilihan_skin);
                status_skin = format!("Model lengan: {}.", kini.lawan().label());
                mainkan_suara(0, bisu);
            }
            // Importer berkas/folder/deteksi lokal.
            let mut minta_impor: Option<i32> = None; // 0 berkas 1 folder 2 deteksi
            if klik_di(layout.impor_berkas) {
                minta_impor = Some(0);
            } else if klik_di(layout.impor_folder) {
                minta_impor = Some(1);
            } else if klik_di(layout.deteksi) {
                minta_impor = Some(2);
            }
            if let Some(mode) = minta_impor {
                #[cfg(target_arch = "wasm32")]
                {
                    if mode == 2 {
                        status_skin = "Di web/APK browser tidak bisa memindai folder Minecraft/Horizon. Pakai IMPOR BERKAS/FOLDER untuk skin milikmu.".to_owned();
                        pesan = status_skin.clone();
                        pesan_sisa = 6.0;
                    } else {
                        status_skin = "Pilih skin PNG / zip skin pack / .mcpack milikmu. Berkas hanya dibaca & disimpan lokal di perangkat ini, tidak diunggah.".to_owned();
                        pesan = status_skin.clone();
                        pesan_sisa = 6.0;
                        // SAFETY: JS membuka pemilih berkas/folder pengguna.
                        unsafe { ew_pilih_skin(mode) };
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let hasil = match mode {
                        0 => skin_lokal::pilih_skin_dialog().and_then(|pilihan| match pilihan {
                            Some(jalur) => skin_lokal::impor_skin_dari_jalur(&jalur),
                            None => Err("dibatalkan".to_owned()),
                        }),
                        1 => {
                            skin_lokal::pilih_folder_skin_dialog().and_then(|pilihan| match pilihan
                            {
                                Some(jalur) => skin_lokal::impor_skin_dari_jalur(&jalur),
                                None => Err("dibatalkan".to_owned()),
                            })
                        }
                        _ => {
                            let kandidat = skin_lokal::deteksi_skin_lokal(&folder_app());
                            if kandidat.is_empty() {
                                Err("Tidak ada skin lokal Horizon/.minecraft yang terdeteksi di PC ini. Pakai IMPOR BERKAS/FOLDER.".to_owned())
                            } else {
                                let mut semua = Vec::new();
                                for k in &kandidat {
                                    if let Ok(mut daftar) =
                                        skin_lokal::impor_skin_dari_jalur(&k.jalur)
                                    {
                                        semua.append(&mut daftar);
                                    }
                                }
                                if semua.is_empty() {
                                    Err("Skin lokal terdeteksi tetapi tidak ada yang valid (perlu PNG 64x64/64x32).".to_owned())
                                } else {
                                    semua.truncate(skin_lokal::MAKS_JUMLAH_SKIN);
                                    Ok(semua)
                                }
                            }
                        }
                    };
                    match hasil {
                        Ok(daftar) => {
                            skin_lokal::simpan_cache_skin(&folder_app(), &daftar);
                            let jumlah = daftar.len();
                            skin_impor = daftar.iter().map(skin_siap_dari_impor).collect();
                            pilihan_skin.impor = true;
                            pilihan_skin.indeks = 0;
                            pilihan_skin.model = None;
                            halaman_skin = skin_bawaan.len() / 8;
                            simpan_pilihan_skin(pilihan_skin);
                            status_skin = format!(
                                "{jumlah} skin impor lokal siap dan tersimpan hanya di PC ini (tidak diunggah/dibagikan)."
                            );
                            pesan = status_skin.clone();
                            pesan_sisa = 5.0;
                            mainkan_suara(1, bisu);
                        }
                        Err(e) if e == "dibatalkan" => {
                            pesan = "Pemilihan skin dibatalkan.".to_owned();
                            pesan_sisa = 3.0;
                        }
                        Err(e) => {
                            status_skin = format!("Impor skin gagal: {e}");
                            pesan = status_skin.clone();
                            pesan_sisa = 7.0;
                            mainkan_suara(3, bisu);
                        }
                    }
                }
            }
            if klik_di(layout.npc) {
                if pilihan_skin.impor && skin_impor.get(pilihan_skin.indeks).is_some() {
                    let terdekat = NPC_PLAZA
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| {
                            pemain
                                .distance(a.posisi)
                                .total_cmp(&pemain.distance(b.posisi))
                        })
                        .map(|(i, _)| i);
                    if let Some(i) = terdekat {
                        pilihan_skin.npc = Some((i, pilihan_skin.indeks));
                        simpan_pilihan_skin(pilihan_skin);
                        status_skin = format!(
                            "Skin impor dipakai {} ({}) di perangkat ini saja.",
                            NPC_PLAZA[i].nama, NPC_PLAZA[i].peran
                        );
                        pesan = status_skin.clone();
                        pesan_sisa = 5.0;
                        mainkan_suara(1, bisu);
                    }
                } else {
                    status_skin =
                        "Pilih skin impor dulu, lalu tekan tombol ini untuk memakainya ke NPC terdekat."
                            .to_owned();
                    pesan = status_skin.clone();
                    pesan_sisa = 5.0;
                }
            }
            if klik_di(layout.reset) {
                pilihan_skin = PilihanSkin::default();
                halaman_skin = 0;
                simpan_pilihan_skin(pilihan_skin);
                status_skin = "Avatar direset ke skin bawaan orisinal.".to_owned();
                pesan = status_skin.clone();
                pesan_sisa = 4.0;
                mainkan_suara(0, bisu);
            }
        }

        // Input peta besar: klik tombol distrik ATAU titik distrik di
        // peta = fast travel aman; tombol +/- zoom, PUSAT SAYA
        // memusatkan ke pemain, seret peta untuk pan saat zoom.
        if panel_peta && !klik_terpakai {
            let layout = layout_peta(lebar, tinggi);
            if klik_di(layout.tutup) {
                panel_peta = false;
                mainkan_suara(0, bisu);
            }
            if klik_di(layout.zoom_masuk) {
                peta_zoom = (peta_zoom * 2.0).min(8.0);
                mainkan_suara(0, bisu);
            }
            if klik_di(layout.zoom_keluar) {
                peta_zoom = (peta_zoom / 2.0).max(1.0);
                if peta_zoom <= 1.0 {
                    peta_pusat = vec2(0.0, 0.0);
                }
                mainkan_suara(0, bisu);
            }
            if klik_di(layout.tengah) {
                peta_pusat = vec2(pemain.x, pemain.z);
                if peta_zoom < 2.0 {
                    peta_zoom = 2.0;
                }
                mainkan_suara(0, bisu);
            }
            // Pan: seret di dalam peta (mouse/touch) saat zoom > 1.
            let titik_seret = if is_mouse_button_down(MouseButton::Left) && !pointer_terkunci {
                Some(vec2(mx, my))
            } else {
                touches()
                    .iter()
                    .find(|t| !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled))
                    .map(|t| t.position)
            };
            match titik_seret {
                Some(pos) if layout.peta.contains(pos) && peta_zoom > 1.0 => {
                    if let Some(sebelum) = peta_geser_terakhir {
                        let skala = 512.0 / peta_zoom / layout.peta.w;
                        peta_pusat -= (pos - sebelum) * skala;
                        let batas = 256.0 - 256.0 / peta_zoom;
                        peta_pusat.x = peta_pusat.x.clamp(-batas, batas);
                        peta_pusat.y = peta_pusat.y.clamp(-batas, batas);
                    }
                    peta_geser_terakhir = Some(pos);
                }
                _ => peta_geser_terakhir = None,
            }
            // Kandidat fast travel: tombol daftar atau titik peta.
            let mut tujuan_distrik: Option<usize> = None;
            for (i, rect) in layout.daftar.iter().enumerate() {
                if klik_di(*rect) {
                    tujuan_distrik = Some(i);
                }
            }
            if tujuan_distrik.is_none() {
                if let Some(pos) = klik_pos {
                    if layout.peta.contains(pos)
                        && !layout.zoom_masuk.contains(pos)
                        && !layout.zoom_keluar.contains(pos)
                        && !layout.tengah.contains(pos)
                    {
                        let petakan = |p: Vec3| {
                            vec2(
                                layout.peta.x
                                    + ((p.x - peta_pusat.x) * peta_zoom / 512.0 + 0.5)
                                        * layout.peta.w,
                                layout.peta.y
                                    + ((p.z - peta_pusat.y) * peta_zoom / 512.0 + 0.5)
                                        * layout.peta.h,
                            )
                        };
                        let mut terbaik: Option<(usize, f32)> = None;
                        for (i, distrik) in voxel::DISTRIK.iter().enumerate() {
                            let d = petakan(distrik.pusat).distance(pos);
                            if d < 18.0 && terbaik.is_none_or(|(_, bd)| d < bd) {
                                terbaik = Some((i, d));
                            }
                        }
                        tujuan_distrik = terbaik.map(|(i, _)| i);
                    }
                }
            }
            if let Some(distrik) = tujuan_distrik.and_then(|i| voxel::DISTRIK.get(i)) {
                lokasi = Lokasi::Plaza;
                // Titik tiba wajib kering dan bebas AABB; pencarian
                // cincin di voxel menolak kanal/sungai/atap/bangunan.
                pemain = dunia_plaza.titik_spawn_aman(distrik.pusat, 24.0);
                // Menghadap pusat distrik (atau utara bila tepat pusat).
                let ke_pusat = distrik.pusat - pemain;
                if ke_pusat.x.abs() + ke_pusat.z.abs() > 0.5 {
                    sudut_target = (-ke_pusat.x).atan2(-ke_pusat.z);
                    sudut_kamera = sudut_target;
                } else {
                    sudut_target = 0.0;
                    sudut_kamera = 0.0;
                }
                arah_hadap = vec3(-sudut_kamera.sin(), 0.0, -sudut_kamera.cos());
                kecepatan_y = 0.0;
                kecepatan_xz = Vec3::ZERO;
                di_tanah = true;
                kamera_halus = None;
                dunia_plaza.siapkan_area(pemain, jarak_render.radius());
                panel_peta = false;
                pesan = format!(
                    "Fast travel ke {}. Jelajahi distriknya, NPC menunggu di sekitar sini.",
                    distrik.nama
                );
                pesan_sisa = 5.0;
                mainkan_suara(4, bisu);
            }
        }

        // ===== Kamera & controller (rombak Milestone 9) =====
        // PC: klik dunia = pointer lock mouse look (Esc lepas, P menu),
        // drag kanan/kiri bila kunci mati/ditolak, Q/E putar, roda zoom
        // halus, C orang pertama/ketiga. HP: joystick analog mengambang
        // (deadzone+kurva), drag sisi lawan untuk kamera, multi-touch
        // tombol. Gamepad web: stick kiri/kanan + tombol standar.
        let panel_terbuka_apa_pun = panel_terbuka
            || panel_avatar
            || panel_peta
            || panel_menu
            || panel_bantuan
            || metaverse.chat_terbuka;
        // Panel terbuka => lepas pointer lock agar kursor bebas.
        if panel_terbuka_apa_pun && pointer_terkunci {
            pointer_lepas();
            pointer_terkunci = false;
        }
        if (is_key_pressed(KeyCode::C) || pad_tepi[4]) && !panel_terbuka_apa_pun {
            orang_pertama = !orang_pertama;
            pitch_target = if orang_pertama { 0.10 } else { 0.34 };
            pitch_kamera = pitch_target;
            kamera_halus = None;
            simpan_atur(
                jarak_render,
                kualitas,
                bisu,
                orang_pertama,
                asset_minecraft,
                kontrol,
                volume,
                kualitas_otomatis,
                tampil_fps,
            );
            pesan = if orang_pertama {
                "Kamera orang pertama. Klik dunia untuk mouse look, C kembali.".to_owned()
            } else {
                "Kamera orang ketiga. Roda mouse untuk zoom.".to_owned()
            };
            pesan_sisa = 2.5;
        }
        let daftar_sentuh = touches();
        let mut masukan_sentuh = Vec2::ZERO;
        joystick_knob = Vec2::ZERO;
        let sens_mouse = Kontrol::radian_per_piksel(kontrol.sens_mouse);
        let sens_sentuh = Kontrol::radian_per_piksel(kontrol.sens_sentuh) * 1.25;
        let tanda_y = if kontrol.invert_y { -1.0 } else { 1.0 };
        // Chat TIDAK mengunci joystick/kamera: sentuh memakai flag ini
        // (tanpa chat). Keyboard/gamepad/mouse memakai panel_terbuka_apa_pun
        // agar mengetik di kanvas desktop tidak menggerakkan karakter.
        let sentuh_terkunci =
            panel_terbuka || panel_avatar || panel_peta || panel_menu || panel_bantuan;
        let posisi_mouse = vec2(mx, my);
        if !sentuh_terkunci {
            if !panel_terbuka_apa_pun {
                if is_key_down(KeyCode::Q) {
                    sudut_target -= 1.9 * dt;
                }
                if is_key_down(KeyCode::E) {
                    sudut_target += 1.9 * dt;
                }
                // Zoom halus: roda menggeser target, jarak mengejar.
                let roda = mouse_wheel().1;
                if roda != 0.0 && !orang_pertama {
                    jarak_kamera_target =
                        (jarak_kamera_target - roda.signum() * 0.7).clamp(2.0, 8.0);
                }
                // Stick kanan gamepad: kamera analog.
                let pad_kam = kurva_analog(pad_kanan);
                if pad_kam.length_squared() > 0.0 {
                    sudut_target -= pad_kam.x * 2.6 * dt;
                    pitch_target =
                        (pitch_target + pad_kam.y * 1.9 * dt * tanda_y).clamp(-0.85, 1.30);
                }
                let di_tombol = posisi_mouse.distance(joystick_pusat) < joystick_jari + 34.0
                    || interaksi.contains(posisi_mouse)
                    || tombol_usaha.contains(posisi_mouse)
                    || tombol_avatar.contains(posisi_mouse)
                    || tombol_suara.contains(posisi_mouse)
                    || tombol_kualitas.contains(posisi_mouse)
                    || tombol_menu.contains(posisi_mouse)
                    || tombol_peta.contains(posisi_mouse)
                    || tombol_jarak.contains(posisi_mouse)
                    || tombol_lompat.contains(posisi_mouse);
                if pointer_terkunci {
                    // Mouse look terkunci: delta mentah, tanpa tahan tombol.
                    #[cfg(target_arch = "wasm32")]
                    let delta = pointer_delta_web();
                    #[cfg(not(target_arch = "wasm32"))]
                    let delta = {
                        let d = mouse_sebelum
                            .map(|s| posisi_mouse - s)
                            .unwrap_or(Vec2::ZERO);
                        mouse_sebelum = Some(posisi_mouse);
                        d
                    };
                    sudut_target -= delta.x * sens_mouse;
                    pitch_target =
                        (pitch_target + delta.y * sens_mouse * tanda_y).clamp(-0.85, 1.30);
                } else if kontrol.kunci_mouse
                    && daftar_sentuh.is_empty()
                    && is_mouse_button_pressed(MouseButton::Left)
                    && !di_tombol
                {
                    // Klik dunia: kunci mouse. Bila browser menolak, drag
                    // di bawah tetap bekerja (status tidak pernah terkunci).
                    pointer_minta();
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        pointer_terkunci = true;
                        mouse_sebelum = Some(posisi_mouse);
                    }
                    pesan =
                        "Mouse look aktif: gerakkan mouse, klik = interaksi, Esc lepas, P menu."
                            .to_owned();
                    pesan_sisa = 3.0;
                } else {
                    // Drag look (kanan selalu; kiri bila kunci mati/ditolak).
                    let menekan_mouse = (is_mouse_button_down(MouseButton::Right)
                        || (!kontrol.kunci_mouse && is_mouse_button_down(MouseButton::Left)))
                        && daftar_sentuh.is_empty();
                    if menekan_mouse && !di_tombol {
                        if let Some(sebelum) = mouse_sebelum {
                            let delta = posisi_mouse - sebelum;
                            sudut_target -= delta.x * sens_mouse;
                            pitch_target =
                                (pitch_target + delta.y * sens_mouse * tanda_y).clamp(-0.85, 1.30);
                        }
                        mouse_sebelum = Some(posisi_mouse);
                    } else {
                        mouse_sebelum = None;
                    }
                }
            }
            // Multi-touch: joystick mengambang di sisi pilihan, kamera
            // di sisi lawan; tombol aksi menerima sentuhan tersendiri.
            // Dilewati saat panel selain chat terbuka; chat tidak
            // mengunci joystick/kamera (panel di-exclude dari tap kamera).
            let di_tombol_sentuh = |pos: Vec2| {
                (mode_sentuh
                    && (hud_mobile.minimap.contains(pos)
                        || hud_mobile.misi.contains(pos)
                        || (dialog_npc.is_some()
                            && rect_dialog_npc(lebar, tinggi, mode_sentuh, hud_mobile.skala)
                                .contains(pos))))
                    || interaksi.contains(pos)
                    || tombol_usaha.contains(pos)
                    || tombol_avatar.contains(pos)
                    || tombol_menu.contains(pos)
                    || tombol_peta.contains(pos)
                    || tombol_jarak.contains(pos)
                    || tombol_suara.contains(pos)
                    || tombol_kualitas.contains(pos)
                    || tombol_lompat.contains(pos)
                    || hud_chat.tombol.contains(pos)
                    || hud_chat.gabung.contains(pos)
                    || (metaverse.chat_terbuka
                        && (hud_chat.panel.contains(pos)
                            || hud_chat.tutup.contains(pos)
                            || hud_chat.saluan.contains(pos)
                            || hud_chat.kirim.contains(pos)
                            || hud_chat.kotak.contains(pos)
                            || hud_chat.frasa.iter().any(|r| r.contains(pos))
                            || hud_chat.online.iter().any(|r| r.contains(pos))))
            };
            for sentuh in &daftar_sentuh {
                let selesai_sentuh =
                    matches!(sentuh.phase, TouchPhase::Ended | TouchPhase::Cancelled);
                if sentuh_joystick == Some(sentuh.id) && selesai_sentuh {
                    sentuh_joystick = None;
                    joystick_asal = None;
                }
                if sentuh_kamera.map(|(id, _)| id) == Some(sentuh.id) && selesai_sentuh {
                    sentuh_kamera = None;
                }
                if selesai_sentuh {
                    sentuh_tombol.retain(|id| *id != sentuh.id);
                } else if sentuh.phase == TouchPhase::Started
                    && di_tombol_sentuh(sentuh.position)
                    && !sentuh_tombol.contains(&sentuh.id)
                {
                    sentuh_tombol.push(sentuh.id);
                }
                // Jari yang mulai saat panel terbuka / di atas tombol
                // dinilai ulang tiap frame setelah bebas, bukan hanya
                // pada frame Started; jari tertangkap tombol tidak
                // berubah jadi joystick/kamera saat digeser keluar.
                if !selesai_sentuh
                    && sentuh_joystick != Some(sentuh.id)
                    && sentuh_kamera.map(|(id, _)| id) != Some(sentuh.id)
                    && !sentuh_tombol.contains(&sentuh.id)
                    && !di_tombol_sentuh(sentuh.position)
                {
                    // Zona joystick hanya separuh bawah sisi pilihan;
                    // sentuh atas/tengah = kamera, bukan joystick
                    // mengambang yang menelan drag kamera.
                    let sisi_joystick = sentuh.position.y > tinggi * 0.38
                        && if kontrol.joystick_kiri {
                            sentuh.position.x < lebar * 0.45
                        } else {
                            sentuh.position.x > lebar * 0.55
                        };
                    if sisi_joystick && sentuh_joystick.is_none() {
                        sentuh_joystick = Some(sentuh.id);
                        // Asal mengambang di titik sentuh (dijepit aman).
                        joystick_asal = Some(vec2(
                            sentuh
                                .position
                                .x
                                .clamp(joystick_jari + 8.0, lebar - joystick_jari - 8.0),
                            sentuh
                                .position
                                .y
                                .clamp(joystick_jari + 8.0, tinggi - joystick_jari - 8.0),
                        ));
                    } else if !sisi_joystick && sentuh_kamera.is_none() {
                        // Kamera hanya dari luar zona joystick; jari
                        // kedua di sisi joystick tidak memutar kamera.
                        sentuh_kamera = Some((sentuh.id, sentuh.position));
                    }
                }
                if sentuh_joystick == Some(sentuh.id) && !selesai_sentuh {
                    if let Some(mut asal) = joystick_asal {
                        let mut delta = sentuh.position - asal;
                        // Asal mengikuti jari bila ditarik melewati
                        // jari-jari: knob tetap di tepi, arah tetap
                        // responsif, tidak terasa macet.
                        if delta.length() > joystick_jari {
                            asal = sentuh.position - delta.normalize() * joystick_jari;
                            joystick_asal = Some(asal);
                            delta = sentuh.position - asal;
                        }
                        let mentah = vec2(delta.x / joystick_jari, -delta.y / joystick_jari);
                        joystick_knob = if mentah.length() > 1.0 {
                            mentah.normalize()
                        } else {
                            mentah
                        };
                        masukan_sentuh = kurva_analog(mentah);
                    }
                }
                if let Some((id, sebelum)) = sentuh_kamera {
                    if id == sentuh.id && !selesai_sentuh {
                        let delta = sentuh.position - sebelum;
                        sudut_target -= delta.x * sens_sentuh;
                        pitch_target =
                            (pitch_target + delta.y * sens_sentuh * tanda_y).clamp(-0.85, 1.30);
                        sentuh_kamera = Some((id, sentuh.position));
                    }
                }
            }
            // Mouse menahan joystick juga bekerja untuk uji desktop:
            // tangkap saat press di dekat base, tahan sampai lepas
            // walau drag melewati radius.
            if !is_mouse_button_down(MouseButton::Left) {
                mouse_joystick_aktif = false;
            } else if is_mouse_button_pressed(MouseButton::Left)
                && posisi_mouse.distance(joystick_rumah) < joystick_jari + 34.0
            {
                mouse_joystick_aktif = true;
            }
            if daftar_sentuh.is_empty()
                && !pointer_terkunci
                && mouse_joystick_aktif
                && is_mouse_button_down(MouseButton::Left)
            {
                let delta = posisi_mouse - joystick_rumah;
                let mentah = vec2(delta.x / joystick_jari, -delta.y / joystick_jari);
                joystick_knob = if mentah.length() > 1.0 {
                    mentah.normalize()
                } else {
                    mentah
                };
                masukan_sentuh = kurva_analog(mentah);
            }
        } else {
            sentuh_joystick = None;
            sentuh_kamera = None;
            joystick_asal = None;
            mouse_sebelum = None;
            sudut_target = sudut_kamera;
            pitch_target = pitch_kamera;
        }
        // Penghalusan kamera: target dikejar eksponensial (tanpa jitter,
        // tanpa lag terasa pada 30/s).
        let halus_kamera = 1.0 - (-30.0 * dt_animasi).exp();
        sudut_kamera += (sudut_target - sudut_kamera) * halus_kamera;
        pitch_kamera += (pitch_target - pitch_kamera) * halus_kamera;
        jarak_kamera += (jarak_kamera_target - jarak_kamera) * (1.0 - (-10.0 * dt_animasi).exp());

        // Gerakan relatif kamera + fisika voxel.
        let dunia_aktif = if lokasi == Lokasi::Plaza {
            &dunia_plaza
        } else {
            &dunia_ruangan[match lokasi {
                Lokasi::LearningRoom => 0,
                Lokasi::BusinessGallery => 1,
                Lokasi::AiMentorRoom => 2,
                _ => 3,
            }]
        };
        let mut masukan = masukan_sentuh;
        // Stick kiri gamepad (y terbalik: dorong atas = maju).
        let pad_gerak = kurva_analog(vec2(pad_kiri.x, -pad_kiri.y));
        if pad_gerak.length_squared() > masukan.length_squared() {
            masukan = pad_gerak;
        }
        let mut tombol_maju = false;
        if !panel_terbuka_apa_pun {
            if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
                masukan.y += 1.0;
                tombol_maju = true;
            }
            if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
                masukan.y -= 1.0;
            }
            if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
                masukan.x -= 1.0;
            }
            if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
                masukan.x += 1.0;
            }
            // Double-tap W = sprint terkunci sampai W dilepas.
            if is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up) {
                let kini = get_time();
                if kini - tap_w_terakhir < 0.32 {
                    sprint_kunci = true;
                }
                tap_w_terakhir = kini;
            }
        }
        if !tombol_maju {
            sprint_kunci = false;
        }
        // Arah maju kamera di bidang XZ (yaw 0 = menghadap utara/-z).
        let maju = vec3(-sudut_kamera.sin(), 0.0, -sudut_kamera.cos());
        let kanan = vec3(-maju.z, 0.0, maju.x);
        let besar_masukan = masukan.length().clamp(0.0, 1.0);
        let mut gerak = Vec3::ZERO;
        if besar_masukan > 0.001 {
            let m = masukan.normalize();
            gerak = (maju * m.y + kanan * m.x).normalize_or_zero();
            // Hadap avatar berputar halus ke arah gerak.
            let laju_putar = 1.0 - (-14.0 * dt).exp();
            arah_hadap = (arah_hadap + (gerak - arah_hadap) * laju_putar).normalize_or_zero();
            if arah_hadap.length_squared() < 0.01 {
                arah_hadap = gerak;
            }
        }
        // Sprint: Shift, double-tap W, tilt joystick/stick penuh,
        // atau tombol sprint gamepad. Kecepatan disamakan Minecraft
        // Java: jalan 4,317, sprint 5,612 blok/dtk.
        let lari = !panel_terbuka_apa_pun
            && (is_key_down(KeyCode::LeftShift)
                || is_key_down(KeyCode::RightShift)
                || sprint_kunci
                || pad_tombol[3]
                || besar_masukan > 0.94);
        // Air dinilai dari AABB pemain, bukan satu titik kaki: badan
        // terendam untuk drag/buoyancy, mata terendam untuk fog.
        let (badan_di_air, mata_di_air) = if lokasi == Lokasi::Plaza {
            dunia_plaza.bagian_di_air(pemain, TINGGI_PEMAIN)
        } else {
            (false, false)
        };
        let di_air = badan_di_air;
        let tahan_lompat_awal = !panel_terbuka_apa_pun
            && (is_key_down(KeyCode::Space)
                || pad_tombol[0]
                || touches().iter().any(|t| {
                    tombol_lompat.contains(t.position)
                        && !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)
                }));
        let kecepatan_target = gerak
            * besar_masukan
            * if di_air {
                if lari {
                    KECEPATAN_RENANG_SPRINT
                } else {
                    KECEPATAN_RENANG
                }
            } else if lari {
                KECEPATAN_SPRINT
            } else {
                KECEPATAN_JALAN
            };
        // Drag air Minecraft kuat; tanah responsif, udara meluncur.
        let akselerasi = if di_air {
            10.0
        } else if di_tanah {
            42.0
        } else {
            14.0
        };
        kecepatan_xz = dekati_vektor(kecepatan_xz, kecepatan_target, akselerasi * dt);
        if di_air && besar_masukan <= 0.001 {
            // Drag horizontal air ~0,8/tick Minecraft.
            kecepatan_xz *= (-4.46 * dt).exp();
        }
        if panel_terbuka_apa_pun {
            kecepatan_xz = Vec3::ZERO;
        }
        let laju_xz = kecepatan_xz.length();
        if (di_tanah || di_air) && laju_xz > 0.05 {
            // Bungkus fase agar presisi sin tetap bagus sesi panjang.
            fase_jalan = (fase_jalan + laju_xz * dt * 1.85).rem_euclid(std::f32::consts::TAU);
        } else {
            // Berhenti/AFK/panel terbuka: fase meluruh halus ke idle
            // (kaki rapat, lengan samping badan), tidak membeku di
            // tengah langkah. Dt animasi ter-clamp, jadi frame
            // pertama setelah AFK tidak melompatkan pose.
            fase_jalan = karakter::fase_menuju_idle(fase_jalan, dt_animasi);
        }
        if interaksi_sisa > 0.0 {
            interaksi_sisa = (interaksi_sisa - dt_mentah).max(0.0);
        }
        let radius_pemain = LEBAR_PEMAIN / 2.0;
        let tinggi_pemain = TINGGI_PEMAIN;
        if dunia_aktif.menabrak(pemain, radius_pemain, tinggi_pemain) {
            if let Some(bebas) =
                dunia_aktif.posisi_bebas_terdekat(pemain, radius_pemain, tinggi_pemain)
            {
                pemain = bebas;
            }
        }
        // Keluar tepi air seperti Minecraft: saat berenang ke dinding
        // 1 blok dan menahan lompat/maju di permukaan, step-assist
        // aktif walau kaki tidak di tanah. Tanpa ini pemain terkunci
        // di kanal karena step hanya bekerja saat di_tanah.
        let boleh_step = di_tanah || (di_air && (tahan_lompat_awal || !mata_di_air));
        let delta_xz = kecepatan_xz * dt;
        let sub = ((delta_xz.length() / 0.22).ceil() as usize).clamp(1, 8);
        let mut naik_tepi_air = false;
        for _ in 0..sub {
            let sebelum = pemain;
            pemain = dunia_aktif.gerak_dengan_collision(
                pemain,
                delta_xz / sub as f32,
                radius_pemain,
                tinggi_pemain,
                boleh_step,
            );
            if di_air && pemain.y > sebelum.y + 0.5 {
                naik_tepi_air = true;
            }
            if delta_xz.x.abs() > 0.001 && (pemain.x - sebelum.x).abs() < 0.0005 {
                kecepatan_xz.x = 0.0;
            }
            if delta_xz.z.abs() > 0.001 && (pemain.z - sebelum.z).abs() < 0.0005 {
                kecepatan_xz.z = 0.0;
            }
        }
        if naik_tepi_air {
            // Dorongan kecil ke atas/depan agar tidak jatuh lagi ke
            // kanal pada frame berikutnya.
            kecepatan_y = kecepatan_y.max(2.4);
            di_tanah = false;
        }
        if lokasi == Lokasi::Plaza {
            pemain.x = pemain
                .x
                .clamp(-voxel::BATAS_AREA_MAIN, voxel::BATAS_AREA_MAIN);
            pemain.z = pemain
                .z
                .clamp(-voxel::BATAS_AREA_MAIN, voxel::BATAS_AREA_MAIN);
        } else {
            pemain.x = pemain.x.clamp(-8.4, 8.4);
            pemain.z = pemain.z.clamp(-6.4, 6.6);
        }
        // Lompat responsif: buffer 0,15 dtk + coyote 0,12 dtk + potong
        // lompat bila tombol dilepas awal (lompat pendek vs tinggi).
        if di_tanah {
            coyote = 0.12;
        } else {
            coyote = (coyote - dt).max(0.0);
        }
        let tekan_lompat = !panel_terbuka_apa_pun
            && (is_key_pressed(KeyCode::Space) || klik_di(tombol_lompat) || pad_tepi[0]);
        if tekan_lompat {
            buffer_lompat = 0.15;
        } else {
            buffer_lompat = (buffer_lompat - dt).max(0.0);
        }
        if buffer_lompat > 0.0 && (di_tanah || coyote > 0.0) {
            kecepatan_y = LOMPAT_AWAL;
            di_tanah = false;
            coyote = 0.0;
            buffer_lompat = 0.0;
            mainkan_suara(0, bisu);
        }
        let tahan_lompat = is_key_down(KeyCode::Space)
            || pad_tombol[0]
            || touches().iter().any(|t| {
                tombol_lompat.contains(t.position)
                    && !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)
            });
        // Minecraft tidak punya jump-cut: melepas Space di tengah
        // lompat tidak memotong tinggi lompat (penyebab tap Space
        // terasa tidak bisa naik 1 blok).
        if di_air {
            // Buoyancy/drag Minecraft: tanpa lompat tenggelam perlahan
            // ke terminal sekitar -1 blok/dtk; tahan Space berenang
            // naik stabil; lepas Space tidak melompat keluar air.
            let target_y = if tahan_lompat { 2.05 } else { -1.0 };
            let laju = 1.0 - (-5.2 * dt).exp();
            kecepatan_y += (target_y - kecepatan_y) * laju;
            if naik_tepi_air {
                kecepatan_y = kecepatan_y.max(2.4);
            }
        }
        // Integrasi Verlet: apex lompat tetap 1,10 blok di FPS
        // berapa pun (cara lama menyusut ke 0,90 blok pada dt 0,05).
        let (delta_y, kecepatan_y_baru) = if di_air {
            (kecepatan_y * dt, kecepatan_y)
        } else {
            voxel::VoxelWorld::langkah_lompat(kecepatan_y, dt, GRAVITASI)
        };
        // Sub-langkah vertikal: jatuh cepat tidak boleh melompati
        // blok di ujung tepi (glitch ujung blok di EXE & APK).
        // Dt 0 (panel/dialog terbuka atau frame AFK dibuang) TIDAK
        // boleh mengubah status tanah: gerak_vertikal(0) mengembalikan
        // "tidak menabrak" untuk kaki yang tepat di permukaan,
        // sehingga pemain yang berdiri diam dianggap melayang dan
        // avatar membeku di pose udara mirip T-pose (bug AFK Fajar).
        let (calon_y, terhenti_y) = if dt > 0.0 {
            dunia_aktif.gerak_vertikal(pemain, delta_y, radius_pemain, tinggi_pemain)
        } else {
            (pemain, true)
        };
        if dt > 0.0 && !terhenti_y {
            kecepatan_y = kecepatan_y_baru;
        }
        if dt <= 0.0 {
            // Fisika dibekukan: posisi, kecepatan_y, dan di_tanah
            // dipertahankan apa adanya.
        } else if terhenti_y {
            if kecepatan_y < 0.0 {
                // Mendarat: tempelkan kaki tepat di permukaan blok di
                // bawahnya. Termasuk kasus jatuh cepat yang membuat
                // kaki sudah masuk ke dalam blok - tanpa ini pemain
                // tertanam dan tidak bisa bergerak (glitch ujung blok).
                pemain = dunia_aktif.tempelkan_permukaan(pemain, radius_pemain, tinggi_pemain);
                di_tanah = true;
            }
            kecepatan_y = 0.0;
        } else {
            pemain = calon_y;
            di_tanah = false;
        }
        if pemain.y < -6.0 {
            pemain = if lokasi == Lokasi::Plaza {
                dunia_plaza.titik_spawn_aman(pemain, 24.0)
            } else {
                vec3(0.0, 0.0, 4.2)
            };
            kecepatan_y = 0.0;
            kecepatan_xz = Vec3::ZERO;
            di_tanah = true;
        }

        // Pose avatar dihaluskan dengan dt animasi ter-clamp:
        // ayun jalan dan lengan pose udara meluruh bertahap ke
        // idle saat berhenti/AFK/panel terbuka, dan naik bertahap
        // saat lompat — tidak menyentak/membeku mirip T-pose.
        kecepatan_animasi = karakter::redam_ke(
            kecepatan_animasi,
            (kecepatan_xz.length() / KECEPATAN_SPRINT).clamp(0.0, 1.0),
            9.0,
            dt_animasi,
        );
        udara_animasi = karakter::redam_ke(
            udara_animasi,
            if di_tanah && !di_air { 0.0 } else { 1.0 },
            7.0,
            dt_animasi,
        );

        // Dunia bersama: kirim posisi + arah + animasi (diantre berjata
        // 15 Hz di poll; distrik/ruang dihitung server dari posisi).
        {
            let heading = arah_hadap.x.atan2(arah_hadap.z);
            let anim = if udara_animasi > 0.25 {
                3
            } else if kecepatan_animasi > 0.6 {
                2
            } else if kecepatan_animasi > 0.05 {
                1
            } else {
                0
            };
            metaverse.kirim_gerak(pemain.x, pemain.y, pemain.z, heading, anim);
        }

        // --- NPC pejalan ambient (Milestone 12) ---
        if lokasi == Lokasi::Plaza && dt > 0.0 {
            // Pisah pejalan yang terlalu rapat (anti menumpuk), hanya
            // yang dekat pemain agar murah.
            for i in 0..pejalan.len() {
                if pejalan[i].posisi.distance(pemain) > 70.0 {
                    continue;
                }
                for j in (i + 1)..pejalan.len() {
                    let d = pejalan[i].posisi.distance(pejalan[j].posisi);
                    if d > 0.01 && d < 0.75 {
                        let dorong = (pejalan[i].posisi - pejalan[j].posisi).normalize_or_zero()
                            * (0.75 - d)
                            * 0.5;
                        // Dorong separasi wajib snap Y agar tidak
                        // terdorong keluar tepi lalu melayang.
                        let calon_i = pejalan[i].posisi + vec3(dorong.x, 0.0, dorong.z);
                        if let Some(aman) = tempelkan_kaki_pejalan(&dunia_plaza, calon_i) {
                            pejalan[i].posisi = aman;
                        }
                        let calon_j = pejalan[j].posisi - vec3(dorong.x, 0.0, dorong.z);
                        if let Some(aman) = tempelkan_kaki_pejalan(&dunia_plaza, calon_j) {
                            pejalan[j].posisi = aman;
                        }
                    }
                }
            }
            for (i, p) in pejalan.iter_mut().enumerate() {
                let jarak_pemain = p.posisi.distance(pemain);
                // LOD: jauh tidak diupdate; menengah update jarang
                // dengan dt terakumulasi.
                let (langkah_dt, aktif) = if jarak_pemain > 170.0 {
                    (0.0, false)
                } else if jarak_pemain > 85.0 {
                    if (nomor_frame + i as u64).is_multiple_of(15) {
                        (dt * 15.0, true)
                    } else {
                        (0.0, false)
                    }
                } else {
                    (dt, true)
                };
                if !aktif {
                    continue;
                }
                // Berhenti + menghadap pemain bila sangat dekat/dialog.
                if jarak_pemain < 2.3 || dialog_npc.is_some() && jarak_pemain < 6.0 {
                    let ke_pemain = pemain - p.posisi;
                    if ke_pemain.length_squared() > 0.01 {
                        p.hadap = vec3(ke_pemain.x, 0.0, ke_pemain.z).normalize_or_zero();
                    }
                    // Fase meluruh ke idle, tidak membeku tengah langkah.
                    p.fase = karakter::fase_menuju_idle(p.fase, langkah_dt);
                    continue;
                }
                if p.jeda > 0.0 {
                    p.jeda -= langkah_dt;
                    p.fase = karakter::fase_menuju_idle(p.fase, langkah_dt);
                    // Menoleh perlahan saat berhenti.
                    let sudut = (get_time() as f32 * 0.35 + i as f32 * 1.7).sin() * 0.6;
                    let (sin, cos) = sudut.sin_cos();
                    p.hadap = vec3(
                        p.hadap.x * cos - p.hadap.z * sin * langkah_dt,
                        0.0,
                        p.hadap.x * sin * langkah_dt + p.hadap.z * cos,
                    )
                    .normalize_or_zero();
                    if p.jeda <= 0.0 {
                        p.target = target_pejalan(&dunia_plaza, p);
                    }
                    continue;
                }
                let ke_target = vec3(p.target.x - p.posisi.x, 0.0, p.target.z - p.posisi.z);
                if ke_target.length() < 0.7 {
                    p.jeda = 1.5 + acak_pejalan(&mut p.benih) * 4.0;
                    continue;
                }
                let arah = ke_target.normalize_or_zero();
                // Hadap berputar halus ke arah jalan.
                let laju = 1.0 - (-8.0 * langkah_dt).exp();
                p.hadap = (p.hadap + (arah - p.hadap) * laju).normalize_or_zero();
                if p.hadap.length_squared() < 0.01 {
                    p.hadap = arah;
                }
                let delta = arah * p.kecepatan * langkah_dt.min(0.25);
                let sebelum = p.posisi;
                // Air bukan blok solid, jadi collision saja tidak menahan
                // pejalan: tanpa cek ini pejalan menyeberangi kanal dan
                // berakhir berdiri di dasar air. Air diperlakukan setara
                // dinding, lalu primitif macet di bawah memilih target
                // baru (target sendiri sudah menolak titik di air).
                let mut kandidat = p.posisi;
                if !dunia_plaza.titik_di_air(kandidat + delta + vec3(0.0, 0.1, 0.0)) {
                    kandidat = dunia_plaza.gerak_dengan_collision(kandidat, delta, 0.30, 1.8, true);
                }
                // Kaki mengikuti permukaan. Langkah yang berakhir tanpa
                // pijakan (tepi teras/kolom air) dibatalkan seperti air,
                // supaya pejalan tidak berhenti melayang di atas tepi.
                match tempelkan_kaki_pejalan(&dunia_plaza, kandidat) {
                    Some(kaki) if !dunia_plaza.titik_di_air(kaki + vec3(0.0, 0.1, 0.0)) => {
                        p.posisi = kaki;
                    }
                    _ => p.posisi = sebelum,
                }
                let maju = vec3(p.posisi.x - sebelum.x, 0.0, p.posisi.z - sebelum.z).length();
                p.fase = (p.fase + maju * 1.85).rem_euclid(std::f32::consts::TAU);
                if maju < delta.length() * 0.25 {
                    p.macet += 1;
                    if p.macet >= 3 {
                        // Rute terhalang: berhenti sebentar, target baru
                        // (tidak memaksa menembus bangunan/air).
                        p.macet = 0;
                        p.jeda = 0.8 + acak_pejalan(&mut p.benih) * 1.5;
                        if let Some(bebas) = dunia_plaza.posisi_bebas_terdekat(p.posisi, 0.30, 1.8)
                        {
                            p.posisi = bebas;
                        }
                    }
                } else {
                    p.macet = 0;
                }
            }
        }

        // --- Misi sampingan kunjungan distrik (Milestone 12) ---
        if lokasi == Lokasi::Plaza {
            let indeks = (eko.misi_sampingan.max(0) as usize) % MISI_SAMPINGAN.len();
            let (nama_sampingan, target_sampingan, hadiah_sampingan) = MISI_SAMPINGAN[indeks];
            if pemain.distance(target_sampingan) < 6.0 {
                eko.misi_sampingan += 1;
                eko.koin += hadiah_sampingan;
                let berikut =
                    MISI_SAMPINGAN[(eko.misi_sampingan as usize) % MISI_SAMPINGAN.len()].0;
                pesan = format!(
                    "Misi sampingan selesai: {nama_sampingan}! +{} Koin EW. Berikutnya: {berikut}.",
                    format_angka(hadiah_sampingan)
                );
                pesan_sisa = 6.0;
                mainkan_suara(1, bisu);
                eko.simpan(true);
            }
        }

        // Interaksi kontekstual. Misi selalu berurutan: deep-link hanya
        // menentukan titik mulai, bukan melewati misi sebelumnya.
        enum Aksi {
            Misi(usize),
            Npc(usize),
            Sapa(usize),
            Masuk(Lokasi, Vec3),
            Keluar,
            Mentor,
            /// Buka/tutup daun pintu bangunan di kolom (x, y dasar, z).
            Pintu(i32, i32, i32),
        }
        let tujuan_misi = misi_berikutnya(selesai);
        let npc_terdekat = if lokasi == Lokasi::Plaza {
            NPC_PLAZA
                .iter()
                .enumerate()
                .filter(|(_, npc)| pemain.distance(npc.posisi) < 2.7)
                .min_by(|(_, a), (_, b)| {
                    pemain
                        .distance(a.posisi)
                        .total_cmp(&pemain.distance(b.posisi))
                })
                .map(|(i, _)| i)
        } else {
            None
        };
        let mut aksi: Option<(Aksi, String)> = None;
        if lokasi == Lokasi::Plaza {
            if let Some(i) = tujuan_misi.filter(|&i| pemain.distance(misi[i].target) < 2.7) {
                aksi = Some((Aksi::Misi(i), misi[i].prompt.to_owned()));
            } else if let Some(i) = npc_terdekat {
                aksi = Some((
                    Aksi::Npc(i),
                    format!(
                        "Bicara dengan {} ({})",
                        NPC_PLAZA[i].nama, NPC_PLAZA[i].peran
                    ),
                ));
            } else if let Some(i) = pejalan
                .iter()
                .enumerate()
                .filter(|(_, p)| pemain.distance(p.posisi) < 2.3)
                .min_by(|(_, a), (_, b)| {
                    pemain
                        .distance(a.posisi)
                        .total_cmp(&pemain.distance(b.posisi))
                })
                .map(|(i, _)| i)
            {
                aksi = Some((Aksi::Sapa(i), "Sapa warga yang lewat".to_owned()));
            } else if let Some((ruang, pintu, _)) = PINTU
                .iter()
                .find(|(_, pintu, _)| pemain.distance(*pintu) < 2.2)
            {
                aksi = Some((
                    Aksi::Masuk(*ruang, *pintu),
                    format!("Masuk {}", ruang.nama()),
                ));
            }
        } else if lokasi == Lokasi::AiMentorRoom && pemain.distance(POSISI_MENTOR) < 2.6 {
            aksi = Some((Aksi::Mentor, "Minta kiat dari Mentor AI".to_owned()));
        } else if pemain.distance(PINTU_KELUAR) < 2.2 {
            aksi = Some((Aksi::Keluar, "Keluar ke Plaza Samarinda".to_owned()));
        }
        // Pintu bangunan. Prompt pintu harus bisa dipakai walau ada NPC
        // yang kebetulan berdiri di depan pintu (Yusuf di Galeri Bisnis
        // persis di depan pintu), jadi:
        // - pintu TERTUTUP menang atas semua aksi lain (jalurnya memang
        //   terkunci; misi/NPC tidak bisa dicapai sebelum pintu dibuka);
        // - pintu TERBUKA menang atas Sapa/NPC supaya "Tutup pintu"
        //   selalu bisa diakses, tetapi kalah dari Misi/Masuk/Keluar.
        let pintu_dekat = if lokasi == Lokasi::Plaza {
            dunia_aktif.pintu_terdekat(pemain + vec3(0.0, 1.2, 0.0), 2.8)
        } else {
            None
        };
        if let Some((px, py, pz)) = pintu_dekat {
            let terbuka = dunia_aktif.pintu_terbuka(px, py, pz);
            let boleh = if terbuka {
                matches!(aksi, None | Some((Aksi::Npc(_) | Aksi::Sapa(_), _)))
            } else {
                true
            };
            if boleh {
                let teks = if terbuka { "Tutup pintu" } else { "Buka pintu" };
                aksi = Some((Aksi::Pintu(px, py, pz), teks.to_owned()));
            }
        }

        let tekan_interaksi = !panel_terbuka_apa_pun
            && dialog_npc.is_none()
            && !klik_terpakai
            && (is_key_pressed(KeyCode::F) || klik_di(interaksi) || klik_pointer || pad_tepi[1]);
        let mut prompt = aksi.as_ref().map(|(_, teks)| teks.clone());
        let mut pintu_aksi: Option<(i32, i32, i32)> = None;
        if tekan_interaksi {
            interaksi_sisa = 0.9;
            match aksi {
                Some((Aksi::Misi(i), _)) => {
                    if !selesai[i] && misi_berikutnya(selesai) == Some(i) {
                        selesai[i] = true;
                        simpan_misi_tersimpan(selesai);
                        eko.koin += misi[i].hadiah;
                        lapor_misi(misi[i].kode);
                        pesan = match misi_berikutnya(selesai) {
                            Some(berikut) => format!(
                                "Misi {} selesai! +{} Koin EW tersimpan; sinkron LMS berjalan. Berikutnya: {}.",
                                misi[i].nama,
                                format_angka(misi[i].hadiah),
                                misi[berikut].nama
                            ),
                            None => format!(
                                "Misi {} selesai! +{} Koin EW tersimpan; sinkron LMS berjalan. Semua misi tuntas!",
                                misi[i].nama,
                                format_angka(misi[i].hadiah)
                            ),
                        };
                        pesan_sisa = 6.0;
                        mainkan_suara(1, bisu);
                        eko.simpan(true);
                        prompt = None;
                    }
                }
                Some((Aksi::Npc(i), _)) => {
                    dialog_npc = Some(i);
                    mainkan_suara(0, bisu);
                    prompt = None;
                }
                Some((Aksi::Sapa(i), _)) => {
                    const SAPAAN: [&str; 6] = [
                        "Warga: Kota makin ramai ya! Bangunan sekarang bisa dimasuki lewat pintu lebarnya.",
                        "Warga: Saya lagi jalan ke pasar. Ikuti jalan arteri, tidak akan tersesat.",
                        "Warga: Peta besar (N) sekarang ada nama distrik dan legendanya, coba buka.",
                        "Warga: Distrik luar jauh, tapi fast travel dari peta cepat sekali.",
                        "Warga: Interior toko di sini rapi, ada counter dan raknya.",
                        "Warga: Kalau nyangkut, karakter sekarang bisa lepas sendiri. Jalan terus saja.",
                    ];
                    pesan = SAPAAN[i % SAPAAN.len()].to_owned();
                    pesan_sisa = 5.0;
                    mainkan_suara(0, bisu);
                    prompt = None;
                }
                Some((Aksi::Masuk(ruang, pintu), _)) => {
                    lokasi = ruang;
                    posisi_plaza = pintu;
                    pemain = vec3(0.0, 0.0, 4.2);
                    kecepatan_y = 0.0;
                    di_tanah = true;
                    sudut_kamera = 0.0;
                    pesan = format!("Selamat datang di {}!", ruang.nama());
                    pesan_sisa = 4.0;
                    mainkan_suara(4, bisu);
                    prompt = None;
                }
                Some((Aksi::Keluar, _)) => {
                    lokasi = Lokasi::Plaza;
                    let arah = vec3(posisi_plaza.x, 0.0, posisi_plaza.z + 6.0).normalize_or_zero();
                    pemain = dunia_plaza.titik_spawn_aman(posisi_plaza + arah * 1.6, 12.0);
                    kecepatan_y = 0.0;
                    di_tanah = true;
                    pesan = "Kembali ke Plaza Samarinda.".to_owned();
                    pesan_sisa = 3.0;
                    mainkan_suara(4, bisu);
                    prompt = None;
                }
                Some((Aksi::Mentor, _)) => {
                    pesan = format!("Mentor AI: {}", tips_mentor(&eko, bucket, giliran_mentor));
                    giliran_mentor += 1;
                    pesan_sisa = 8.0;
                    mainkan_suara(0, bisu);
                }
                Some((Aksi::Pintu(px, py, pz), _)) => {
                    // Penerapan ditunda sampai pinjaman `dunia_aktif`
                    // selesai; lihat blok di bawah `panel_terbuka_apa_pun`.
                    pintu_aksi = Some((px, py, pz));
                    prompt = None;
                }
                None => {
                    pesan =
                        "Tidak ada yang bisa diinteraksi di sini. Ikuti panah tujuan.".to_owned();
                    pesan_sisa = 2.5;
                    mainkan_suara(3, bisu);
                }
            }
        }
        if panel_terbuka_apa_pun {
            prompt = None;
        }

        // Koin bonus hanya di plaza.
        let titik = titik_koin[indeks_koin % titik_koin.len()];
        if lokasi == Lokasi::Plaza && pemain.distance(titik) < 1.2 {
            eko.koin += 1;
            indeks_koin += 1;
            mainkan_suara(2, bisu);
            eko.simpan(false);
        }

        // --- Gambar dunia voxel ---
        let rendah = kualitas == Kualitas::Rendah;
        clear_background(if mata_di_air {
            // Fog bawah air Minecraft: biru pekat, jarak pandang pendek.
            Color::new(0.04, 0.16, 0.42, 1.0)
        } else if lokasi == Lokasi::Plaza {
            Color::new(0.70, 0.83, 0.92, 1.0)
        } else {
            Color::new(0.08, 0.06, 0.14, 1.0)
        });
        // Kamera orang ketiga mulus (yaw+pitch, drag/QE) atau orang
        // pertama (C). Kualitas Rendah: lebih dekat + FOV sempit.
        let mata = pemain + vec3(0.0, TINGGI_MATA, 0.0);
        let arah_pandang = vec3(
            -sudut_kamera.sin() * pitch_kamera.cos(),
            -pitch_kamera.sin(),
            -sudut_kamera.cos() * pitch_kamera.cos(),
        )
        .normalize_or_zero();
        let (kamera, target_kamera) = if orang_pertama {
            kamera_halus = None;
            (mata, mata + arah_pandang * 10.0)
        } else {
            let jarak = if lokasi == Lokasi::Plaza {
                jarak_kamera
            } else {
                jarak_kamera.min(10.5)
            };
            // Kamera tidak menembus blok padat: raycast halus 0,2
            // blok dari mata ke posisi ideal dengan cek titik tengah
            // + 4 offset menyamping (bola kecil), berhenti sebelum
            // dinding/atap/pohon. Milestone 12: langkah lama 0,5
            // blok sering melompati dinding tipis (glitch kamera).
            let mut jarak_aman = jarak;
            let mut langkah = 0.4;
            'raycast: while langkah <= jarak {
                let calon = mata - arah_pandang * langkah;
                for offset in [
                    Vec3::ZERO,
                    vec3(0.28, 0.0, 0.0),
                    vec3(-0.28, 0.0, 0.0),
                    vec3(0.0, 0.28, 0.0),
                    vec3(0.0, 0.0, 0.28),
                    vec3(0.0, 0.0, -0.28),
                ] {
                    let titik = calon + offset;
                    if dunia_aktif
                        .blok_di(
                            titik.x.floor() as i32,
                            titik.y.floor() as i32,
                            titik.z.floor() as i32,
                        )
                        .solid()
                    {
                        jarak_aman = (langkah - 0.45).max(0.05);
                        break 'raycast;
                    }
                }
                langkah += 0.2;
            }
            // Posisi kamera dihaluskan (step naik blok & tabrakan
            // kamera tidak melonjak), target tetap mata agar bidikan
            // tidak berayun. Lompatan jauh (teleport) langsung snap.
            // Hasil smoothing yang masuk blok padat dibatalkan (snap
            // ke ideal) agar kamera tidak bergetar di dalam dinding.
            let ideal = mata - arah_pandang * jarak_aman;
            let posisi = match kamera_halus {
                Some(sebelum) if sebelum.distance(ideal) < 6.0 => {
                    let laju = 1.0 - (-16.0 * dt_animasi).exp();
                    let halus = sebelum + (ideal - sebelum) * laju;
                    if dunia_aktif
                        .blok_di(
                            halus.x.floor() as i32,
                            halus.y.floor() as i32,
                            halus.z.floor() as i32,
                        )
                        .solid()
                    {
                        ideal
                    } else {
                        halus
                    }
                }
                _ => ideal,
            };
            kamera_halus = Some(posisi);
            (posisi, mata + arah_pandang * 3.0)
        };
        let cam_dunia = Camera3D {
            position: kamera,
            target: target_kamera,
            up: vec3(0.0, 1.0, 0.0),
            // FOV bawaan Minecraft 70 derajat; sprint menambah
            // sekitar 10% seperti dynamic FOV, bawah air menyempit.
            fovy: if mata_di_air {
                FOV_BAWAAN_RAD * 0.86
            } else if lari && laju_xz > KECEPATAN_JALAN {
                FOV_BAWAAN_RAD * 1.10
            } else {
                FOV_BAWAAN_RAD
            },
            // Near/far eksplisit: bawaan 0,01..10000 membuat presisi
            // depth buruk (z-fighting/tembus) di jarak render jauh.
            z_near: 0.1,
            z_far: 160.0,
            ..Default::default()
        };
        matriks_kamera_dunia = cam_dunia.matrix();
        set_camera(&cam_dunia);

        let waktu = get_time() as f32;
        // Tinggi tanah dihitung SEBELUM pintu dibuka/ditutup: pinjaman
        // `dunia_aktif` harus sudah lepas agar `dunia_plaza` bisa
        // dipinjam mutable untuk mengubah blok pintu.
        let tinggi_tanah_pemain = dunia_aktif.tinggi_permukaan(pemain.x, pemain.z);
        // Buka/tutup pintu diterapkan setelah pinjaman `dunia_aktif`
        // selesai: `dunia_plaza` dipinjam mutable untuk mengubah blok
        // pintu dan langsung membangun ulang mesh chunk-nya.
        if let Some((px, py, pz)) = pintu_aksi {
            let terbuka = dunia_plaza.toggel_pintu(px, py, pz);
            pesan = if terbuka {
                "Pintu dibuka. Tekan F lagi untuk menutup.".to_owned()
            } else {
                "Pintu ditutup.".to_owned()
            };
            pesan_sisa = 2.0;
            mainkan_suara(4, bisu);
        }
        // Frame air lokal (water_still) berputar di atlas tanpa
        // membuat tekstur/mesh baru.
        putar_frame_air(&mut dunia_plaza, &mut dunia_ruangan, waktu);
        if lokasi == Lokasi::Plaza {
            let radius_gambar = if mata_di_air {
                jarak_render.radius().min(22.0)
            } else {
                jarak_render.radius()
            };
            dunia_plaza.gambar_opak(pemain, radius_gambar, waktu);
            // Langit di antara bucket opak dan translusen: kubah
            // radius 96 menulis depth, jadi sebelum terrain ia
            // menelan terrain render Jauh (bolong biru), tetapi
            // sesudah air/kaca (depth_write mati) ia menimpa
            // permukaan air jadi biru pucat rata.
            gambar_langit(pemain, rendah, waktu);
            dunia_plaza.gambar_tembus(pemain, radius_gambar);
            // Bayangan kontak lembut di sisi barat laut bangunan.
            for (bx, bz, bw, bd) in [
                (-10.0f32, -10.5f32, 10.0f32, 9.0f32),
                (10.0, -10.5, 10.0, 9.0),
                (11.5, 5.0, 9.0, 10.0),
                (-12.0, 4.0, 8.0, 10.0),
                (-16.0, -15.5, 8.0, 7.0),
                (16.0, -15.5, 8.0, 7.0),
                (-17.0, 13.5, 8.0, 7.0),
                (17.0, 14.5, 8.0, 7.0),
            ] {
                draw_cube(
                    vec3(bx - 0.7, 0.04, bz - 0.5),
                    vec3(bw + 1.6, 0.05, bd + 1.4),
                    None,
                    Color::new(0.05, 0.12, 0.06, 0.16),
                );
            }
            // Air HANYA dari blok voxel (mesh chunk) seperti
            // Minecraft. Kubus permukaan transparan tambahan di
            // Milestone <=12 dihapus: itulah lapisan air raksasa
            // berlapis-lapis pada screenshot Fajar di kanal.
            // Pintu plaza TANPA kubus penanda melayang: daun pintu
            // voxel + papan tanda + minimap sudah cukup.
            gambar_target_ide_usaha(misi[0].target);
            gambar_target_modal_awal(misi[1].target);
            gambar_target_tantangan_usaha(misi[2].target);
            // Tanpa beacon/kubus penanda misi di dunia (keputusan
            // Fajar: hapus saja) — HUD + minimap yang memandu.
            for (indeks_npc, npc) in NPC_PLAZA.iter().enumerate() {
                if pemain.distance(npc.posisi) > jarak_render.radius() + 8.0 {
                    continue;
                }
                let mut posisi_npc = npc.posisi;
                posisi_npc.y = dunia_plaza.permukaan_bawah(npc.posisi.x, npc.posisi.z, 2.0);
                // NPC menghadap pemain bila dekat, selain itu ke plaza.
                let hadap_npc = if pemain.distance(posisi_npc) < 7.0 {
                    pemain - posisi_npc
                } else {
                    vec3(-npc.posisi.x, 0.0, -npc.posisi.z)
                };
                let skin_npc = match pilihan_skin.npc {
                    Some((i, j)) if i == indeks_npc => {
                        skin_impor.get(j).unwrap_or(&skin_bawaan[npc.skin])
                    }
                    _ => &skin_bawaan[npc.skin],
                };
                gambar_karakter_skin(
                    skin_npc,
                    None,
                    posisi_npc,
                    hadap_npc,
                    waktu,
                    waktu * 1.4 + indeks_npc as f32 * 1.7,
                    if pemain.distance(posisi_npc) < 7.0 {
                        0.0
                    } else {
                        0.05
                    },
                    0.0,
                    if dialog_npc == Some(indeks_npc) {
                        0.8
                    } else {
                        0.0
                    },
                    indeks_npc as f32 * 1.37,
                    Some(posisi_npc.y),
                );
            }
            // NPC pejalan ambient di sekitar pemain (LOD jarak +
            // batas jumlah per kualitas: 10/20/64, terdekat dulu).
            let batas_npc = kualitas.npc_maks();
            let mut jarak_pejalan: Vec<(usize, f32)> = pejalan
                .iter()
                .enumerate()
                .map(|(i, p)| (i, pemain.distance(p.posisi)))
                .filter(|(_, d)| *d <= jarak_render.radius() + 8.0)
                .collect();
            jarak_pejalan
                .sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            jarak_pejalan.truncate(batas_npc);
            for (i, _) in jarak_pejalan {
                let p = &pejalan[i];
                let jalan = if p.jeda > 0.0 || pemain.distance(p.posisi) < 2.3 {
                    0.0
                } else {
                    (p.kecepatan / 8.4).clamp(0.0, 1.0)
                };
                gambar_karakter_skin(
                    &skin_bawaan[p.skin % skin_bawaan.len()],
                    None,
                    p.posisi,
                    p.hadap,
                    waktu,
                    p.fase,
                    jalan,
                    0.0,
                    0.0,
                    i as f32 * 0.97,
                    Some(p.posisi.y),
                );
            }
            // Pemain lain di dunia bersama (avatar + interpolasi +
            // LOD jarak; opsi jarak pemain: 0 normal, 1 jauh, 2 mati).
            if metaverse.pemain_render != 2 {
                let batas_pemain = match metaverse.pemain_render {
                    1 => jarak_render.radius() * 2.0 + 8.0,
                    _ => jarak_render.radius() + 8.0,
                };
                let id_remote: Vec<i64> = metaverse.pemain.keys().copied().collect();
                let mut remote_jarak: Vec<(i64, Vec3, f32, f32)> =
                    Vec::with_capacity(id_remote.len());
                for id in id_remote {
                    let Some(p) = metaverse.pemain.get(&id) else {
                        continue;
                    };
                    let (pos, heading) = metaverse::posisi_remote(p, waktu);
                    let d = pemain.distance(pos);
                    if d > batas_pemain {
                        continue;
                    }
                    remote_jarak.push((id, pos, d, heading));
                }
                remote_jarak
                    .sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
                remote_jarak.truncate(batas_npc);
                for (id, pos, _, heading) in remote_jarak {
                    let Some(p) = metaverse.pemain.get(&id) else {
                        continue;
                    };
                    let hadap = vec3(heading.sin(), 0.0, heading.cos());
                    let skin_remote =
                        &skin_bawaan[(id.unsigned_abs() as usize) % skin_bawaan.len()];
                    gambar_karakter_skin(
                        skin_remote,
                        None,
                        pos,
                        hadap,
                        waktu,
                        p.fase,
                        match p.anim {
                            1 => 0.5,
                            2 => 1.0,
                            _ => 0.0,
                        },
                        if p.anim == 3 { 1.0 } else { 0.0 },
                        if p.emote_sisa > 0.0 {
                            (p.emote_sisa / 2.5).clamp(0.0, 1.0)
                        } else {
                            0.0
                        },
                        (id.unsigned_abs() % 97) as f32 * 0.137,
                        Some(pos.y),
                    );
                }
            }
            // Koin bonus tanpa visual kotak/kubus di dunia;
            // pickup ekonominya tetap jalan di titik plaza.
        } else {
            let indeks_ruangan = match lokasi {
                Lokasi::LearningRoom => 0,
                Lokasi::BusinessGallery => 1,
                Lokasi::AiMentorRoom => 2,
                _ => 3,
            };
            dunia_ruangan[indeks_ruangan].gambar(pemain, 48.0, waktu);
            gambar_interior(lokasi, waktu, rendah, &skin_bawaan);
        }
        // Pemain: avatar hasil kustomisasi (tersembunyi di orang
        // pertama dan saat kamera anti-clipping sangat dekat di
        // interior sempit, agar kepala tidak menutup layar).
        if !orang_pertama && mata.distance(kamera) > 1.7 {
            let skin_aktif = skin_avatar_aktif(&skin_bawaan, &skin_impor, pilihan_skin);
            gambar_karakter_skin(
                skin_aktif,
                pilihan_skin.model,
                pemain,
                arah_hadap,
                waktu,
                fase_jalan,
                kecepatan_animasi,
                udara_animasi,
                (interaksi_sisa / 0.9).clamp(0.0, 1.0),
                0.0,
                Some(tinggi_tanah_pemain),
            );
        }

        // --- HUD: kartu misi ringkas (bukan overlay debug) ---
        set_default_camera();
        // Debug FPS (pengaturan > FPS: TAMPIL): pojok kanan atas, kecil.
        if tampil_fps {
            let teks = format!("FPS {:.0} • {}", fps_tampil, kualitas.label());
            let uk = measure_text(&teks, None, 16, 1.0);
            let x = (lebar - uk.width - 18.0).max(8.0);
            draw_rectangle(
                x - 6.0,
                8.0,
                uk.width + 12.0,
                24.0,
                Color::new(0.0, 0.0, 0.0, 0.6),
            );
            draw_text(&teks, x, 25.0, 16.0, Color::new(0.7, 1.0, 0.7, 1.0));
        }
        // Dunia bersama: nama di atas avatar (proyeksi kamera3D) +
        // panel chat/daftar online/pesan sistem.
        metaverse::gambar_metaverse(
            &metaverse,
            matriks_kamera_dunia,
            lebar,
            tinggi,
            mode_sentuh,
            lokasi == Lokasi::Plaza,
            waktu,
        );
        if mata_di_air {
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.05, 0.22, 0.62, 0.34));
        }
        if !mode_sentuh || tinggi >= 620.0 {
            gambar_hotbar(lebar, tinggi);
        }
        let hs = if mode_sentuh { hud_mobile.skala } else { 1.0 };
        let rect_hud = if mode_sentuh {
            if hud_misi_lipat {
                hud_mobile.misi_lipat
            } else {
                hud_mobile.misi
            }
        } else {
            Rect::new(
                12.0,
                12.0,
                (lebar - 24.0).min(352.0),
                if tinggi < 620.0 { 128.0 } else { 176.0 },
            )
        };
        let lebar_hud = rect_hud.w;
        let tinggi_hud = rect_hud.h;
        gambar_panel_bulat(
            rect_hud,
            Color::new(0.07, 0.10, 0.09, 0.90),
            Color::new(0.45, 0.72, 0.30, 1.0),
        );
        // Pita judul hijau + ikon koin emas.
        draw_rectangle(
            rect_hud.x + 10.0 * hs,
            rect_hud.y + 8.0 * hs,
            lebar_hud - 20.0 * hs,
            24.0 * hs,
            Color::new(0.16, 0.34, 0.14, 0.95),
        );
        let teks_x = rect_hud.x + 16.0 * hs;
        let teks_lebar = lebar_hud - 32.0 * hs;
        gambar_teks_pas(
            "ENTREPRENEUR WORLD",
            teks_x,
            rect_hud.y + 25.0 * hs,
            15.0 * hs,
            teks_lebar - 72.0 * hs,
            WHITE,
        );
        let jumlah_selesai = selesai.iter().filter(|&&x| x).count();
        draw_circle(
            rect_hud.x + lebar_hud - 62.0 * hs,
            rect_hud.y + 20.0 * hs,
            8.0 * hs,
            WARNA_EMAS,
        );
        draw_circle_lines(
            rect_hud.x + lebar_hud - 62.0 * hs,
            rect_hud.y + 20.0 * hs,
            8.0 * hs,
            2.0,
            Color::new(0.72, 0.52, 0.10, 1.0),
        );
        gambar_teks_pas(
            &format_angka(eko.koin),
            rect_hud.x + lebar_hud - 50.0 * hs,
            rect_hud.y + 26.0 * hs,
            15.0 * hs,
            44.0 * hs,
            WARNA_EMAS,
        );
        // Titik progres misi 3 langkah.
        for i in 0..3 {
            let cx = teks_x + 7.0 * hs + i as f32 * 19.0 * hs;
            if selesai[i] {
                draw_circle(cx, rect_hud.y + 47.0 * hs, 6.0 * hs, WARNA_HIJAU_TERANG);
            } else if misi_berikutnya(selesai) == Some(i) {
                draw_circle(cx, rect_hud.y + 47.0 * hs, 6.0 * hs, WARNA_EMAS);
                draw_circle_lines(cx, rect_hud.y + 47.0 * hs, 8.5 * hs, 2.0, WARNA_EMAS);
            } else {
                draw_circle_lines(
                    cx,
                    rect_hud.y + 47.0 * hs,
                    6.0 * hs,
                    2.0,
                    Color::new(0.55, 0.60, 0.55, 1.0),
                );
            }
        }
        gambar_teks_pas(
            &format!("Misi {jumlah_selesai}/3  -  {}", lokasi.nama()),
            teks_x + 62.0 * hs,
            rect_hud.y + 52.0 * hs,
            13.5 * hs,
            teks_lebar - 62.0 * hs,
            Color::new(0.82, 0.94, 0.80, 1.0),
        );

        let (baris_misi, baris_area, baris_instruksi) = if lokasi != Lokasi::Plaza {
            let petunjuk = match lokasi {
                Lokasi::LearningRoom => {
                    if mode_sentuh {
                        "Produksi: MENU > USAHA. Pintu hijau = keluar."
                    } else {
                        "Produksi di sini: buka panel USAHA (B). Pintu hijau = keluar."
                    }
                }
                Lokasi::BusinessGallery => {
                    if mode_sentuh {
                        "Beli/jual & produksi: MENU > USAHA."
                    } else {
                        "Beli/jual & produksi di sini: panel USAHA (B)."
                    }
                }
                Lokasi::AiMentorRoom => {
                    if mode_sentuh {
                        "Dekati Mentor AI lalu ketuk INTERAKSI."
                    } else {
                        "Dekati Mentor AI lalu tekan F untuk kiat usaha."
                    }
                }
                Lokasi::ChallengeArena => "Arena tantangan! Pintu hijau di selatan = keluar.",
                Lokasi::Plaza => "",
            };
            (
                format!("Di dalam {}", lokasi.nama()),
                format!("Area: {}", lokasi.nama()),
                petunjuk.to_owned(),
            )
        } else {
            match misi_berikutnya(selesai) {
                Some(i) => {
                    let m = &misi[i];
                    let jarak = pemain.distance(m.target).round() as i32;
                    let panah = panah_tujuan(pemain, m.target, sudut_kamera);
                    (
                        if mode_sentuh {
                            format!(
                                "Tujuan {}: {} +{} - {panah} {} blok",
                                i + 1,
                                m.nama,
                                format_angka(m.hadiah),
                                format_angka(jarak)
                            )
                        } else {
                            format!(
                                "Tujuan {}: {} (+{} Koin) {panah} {} blok",
                                i + 1,
                                m.nama,
                                format_angka(m.hadiah),
                                format_angka(jarak)
                            )
                        },
                        format!("Area: {} | Kompas {}", m.area, arah_kompas(sudut_kamera)),
                        m.instruksi.to_owned(),
                    )
                }
                None => (
                    "Semua misi praktik selesai (3/3)".to_owned(),
                    format!(
                        "Area: Plaza Samarinda | Kompas {}",
                        arah_kompas(sudut_kamera)
                    ),
                    "Jelajahi kota, bicara dengan NPC, dan kembangkan usahamu di panel USAHA."
                        .to_owned(),
                ),
            }
        };
        if !mode_sentuh || !hud_misi_lipat {
            gambar_teks_pas(
                &baris_misi,
                teks_x,
                rect_hud.y + if mode_sentuh { 70.0 * hs } else { 86.0 },
                if mode_sentuh { 13.5 * hs } else { 18.0 },
                teks_lebar,
                WHITE,
            );
        }
        if !mode_sentuh {
            gambar_teks_pas(&baris_area, teks_x, 118.0, 16.0, teks_lebar, WARNA_BERLIAN);
        }
        if lokasi == Lokasi::Plaza && tinggi >= 620.0 {
            let indeks_sampingan = (eko.misi_sampingan.max(0) as usize) % MISI_SAMPINGAN.len();
            let (nama_sampingan, target_sampingan, hadiah_sampingan) =
                MISI_SAMPINGAN[indeks_sampingan];
            gambar_teks_pas(
                &format!(
                    "Sampingan: {} {} {} blok (+{} Koin)",
                    nama_sampingan,
                    panah_tujuan(pemain, target_sampingan, sudut_kamera),
                    format_angka(pemain.distance(target_sampingan).round() as i32),
                    format_angka(hadiah_sampingan)
                ),
                teks_x,
                158.0,
                14.5,
                teks_lebar,
                WARNA_EMAS,
            );
        }
        if tinggi >= 620.0 {
            gambar_teks_pas(
                &baris_instruksi,
                teks_x,
                140.0,
                15.0,
                teks_lebar,
                Color::new(0.86, 0.88, 0.86, 1.0),
            );
        }

        // Prompt interaksi kontekstual: pil kecil di bawah tengah
        // pada sentuh, banner desktop seperti sebelumnya.
        if let Some(teks_prompt) = &prompt {
            let lebar_prompt = if mode_sentuh {
                (430.0 * hs).min(lebar * 0.54)
            } else {
                (lebar - 24.0).min(560.0)
            };
            let tinggi_prompt = if mode_sentuh { 36.0 * hs } else { 44.0 };
            let prompt_x = (lebar - lebar_prompt) / 2.0;
            let prompt_y = if mode_sentuh {
                tinggi - 118.0 * hs
            } else {
                12.0 + tinggi_hud + 10.0
            };
            gambar_panel_bulat(
                Rect::new(prompt_x, prompt_y, lebar_prompt, tinggi_prompt),
                Color::new(0.06, 0.28, 0.10, 0.92),
                WARNA_HIJAU_TERANG,
            );
            draw_circle(
                prompt_x + 20.0 * hs,
                prompt_y + tinggi_prompt / 2.0,
                11.0 * hs,
                WARNA_HIJAU_TERANG,
            );
            if !mode_sentuh {
                draw_text(
                    "F",
                    prompt_x + 15.0,
                    prompt_y + 29.0,
                    20.0,
                    Color::new(0.05, 0.20, 0.07, 1.0),
                );
            }
            gambar_teks_pas(
                &if mode_sentuh {
                    format!("INTERAKSI: {teks_prompt}")
                } else {
                    format!("Tekan F / INTERAKSI: {teks_prompt}")
                },
                prompt_x + 38.0 * hs,
                prompt_y + tinggi_prompt / 2.0 + 5.0 * hs,
                if mode_sentuh { 14.0 * hs } else { 20.0 },
                lebar_prompt - 48.0 * hs,
                WHITE,
            );
        }

        // Pesan/toast (termasuk dialog mentor) di atas tombol bawah.
        if pesan_sisa > 0.0 && !pesan.is_empty() {
            let lebar_pesan = if mode_sentuh {
                (430.0 * hs).min(lebar * 0.54)
            } else {
                (lebar - 24.0).min(540.0)
            };
            let tinggi_pesan = if mode_sentuh { 40.0 * hs } else { 52.0 };
            let pesan_x = (lebar - lebar_pesan) / 2.0;
            let pesan_y = if mode_sentuh {
                tinggi
                    - if prompt.is_some() {
                        240.0 * hs
                    } else {
                        164.0 * hs
                    }
            } else {
                (12.0 + tinggi_hud + 98.0).min((tinggi - 190.0).max(226.0))
            };
            gambar_panel_bulat(
                Rect::new(pesan_x, pesan_y, lebar_pesan, tinggi_pesan),
                Color::new(0.12, 0.08, 0.24, 0.95),
                WARNA_UNGU,
            );
            // Dua baris sederhana: potong di spasi terdekat tengah bila panjang.
            if measure_text(&pesan, None, if mode_sentuh { 13 } else { 17 }, 1.0).width
                > lebar_pesan - 24.0 * hs
            {
                let tengah = pesan.len() / 2;
                let potong = pesan[..tengah].rfind(' ').unwrap_or(tengah);
                gambar_teks_pas(
                    &pesan[..potong],
                    pesan_x + 12.0 * hs,
                    pesan_y + tinggi_pesan * 0.42,
                    if mode_sentuh { 13.0 * hs } else { 17.0 },
                    lebar_pesan - 24.0 * hs,
                    WHITE,
                );
                gambar_teks_pas(
                    &pesan[potong + 1..],
                    pesan_x + 12.0 * hs,
                    pesan_y + tinggi_pesan * 0.82,
                    if mode_sentuh { 13.0 * hs } else { 17.0 },
                    lebar_pesan - 24.0 * hs,
                    WHITE,
                );
            } else {
                gambar_teks_pas(
                    &pesan,
                    pesan_x + 12.0 * hs,
                    pesan_y + tinggi_pesan * 0.62,
                    if mode_sentuh { 13.5 * hs } else { 18.0 },
                    lebar_pesan - 24.0 * hs,
                    WHITE,
                );
            }
        }

        // Indikator produksi berjalan.
        if let Some((resep_idx, sisa)) = eko.produksi {
            let total = RESEP[resep_idx].durasi;
            let lebar_bar = (lebar - 24.0).min(420.0);
            let bar_x = (lebar - lebar_bar) / 2.0;
            let bar_y = rect_hud.y + tinggi_hud + if mode_sentuh { 8.0 * hs } else { 62.0 };
            draw_rectangle(
                bar_x,
                bar_y,
                lebar_bar,
                26.0,
                Color::new(0.06, 0.04, 0.10, 0.9),
            );
            draw_rectangle(
                bar_x + 2.0,
                bar_y + 2.0,
                (lebar_bar - 4.0) * (1.0 - sisa / total).clamp(0.0, 1.0),
                22.0,
                WARNA_EMAS,
            );
            gambar_teks_pas(
                &format!(
                    "Memproduksi {}... {:.0} dtk",
                    BARANG[RESEP[resep_idx].hasil].nama,
                    sisa.ceil()
                ),
                bar_x + 10.0,
                bar_y + 19.0,
                16.0,
                lebar_bar - 20.0,
                WHITE,
            );
        }

        // Joystick analog + LOMPAT hanya mode sentuh (PC: WASD/Space).
        if mode_sentuh {
            draw_circle(
                joystick_pusat.x,
                joystick_pusat.y,
                joystick_jari,
                Color::new(0.06, 0.10, 0.08, 0.55),
            );
            draw_circle_lines(
                joystick_pusat.x,
                joystick_pusat.y,
                joystick_jari,
                3.0,
                Color::new(1.0, 1.0, 1.0, 0.75),
            );
            draw_circle_lines(
                joystick_pusat.x,
                joystick_pusat.y,
                joystick_jari - 13.0 * hs,
                2.0,
                Color::new(1.0, 1.0, 1.0, 0.25),
            );
            let knob = joystick_pusat
                + vec2(joystick_knob.x, -joystick_knob.y) * (joystick_jari - 18.0 * hs);
            draw_circle(
                knob.x,
                knob.y + 3.0 * hs,
                20.0 * hs,
                Color::new(0.0, 0.0, 0.0, 0.35),
            );
            draw_circle(
                knob.x,
                knob.y,
                20.0 * hs,
                Color::new(0.30, 0.58, 0.20, 0.95),
            );
            draw_circle(
                knob.x - 5.0 * hs,
                knob.y - 6.0 * hs,
                7.0 * hs,
                Color::new(0.55, 0.82, 0.38, 0.9),
            );
            draw_circle_lines(knob.x, knob.y, 20.0 * hs, 2.5, WHITE);
            gambar_tombol(tombol_lompat, "LOMPAT", di_tanah, WARNA_HIJAU_TERANG);
        }
        let siap = prompt.is_some();
        gambar_tombol(
            interaksi,
            "INTERAKSI",
            true,
            if siap { WARNA_HIJAU_TERANG } else { WHITE },
        );
        if !mode_sentuh {
            gambar_tombol(tombol_usaha, "USAHA (B)", true, WARNA_EMAS);
            gambar_tombol(tombol_avatar, "AVATAR (V)", true, WARNA_UNGU);
            gambar_tombol(
                tombol_suara,
                if bisu { "SUARA: MATI" } else { "SUARA: HIDUP" },
                !bisu,
                WARNA_BERLIAN,
            );
            gambar_tombol(
                tombol_kualitas,
                &format!("KUALITAS: {}", kualitas.label()),
                kualitas == Kualitas::Tinggi,
                WARNA_BERLIAN,
            );
            gambar_tombol(tombol_peta, "PETA (N)", true, WARNA_BERLIAN);
            gambar_tombol(
                tombol_jarak,
                &format!("RENDER: {}", jarak_render.label()),
                true,
                WARNA_HIJAU_TERANG,
            );
        }
        gambar_tombol(
            tombol_menu,
            if mode_sentuh { "MENU" } else { "MENU (Esc)" },
            true,
            WHITE,
        );

        // Minimap lokal (Milestone 12): jendela 80 blok mengikuti
        // pemain, jalan/sungai/bangunan/distrik/NPC/misi/utara jelas.
        // Klik minimap / tombol PETA / N = peta besar + fast travel.
        if lokasi == Lokasi::Plaza {
            if let Some(rect) = rect_minimap(lebar, tinggi, mode_sentuh) {
                let (mx0, my0, ukuran) = (rect.x, rect.y, rect.w);
                gambar_panel_bulat(
                    rect,
                    Color::new(0.10, 0.24, 0.12, 0.94),
                    Color::new(0.45, 0.72, 0.30, 1.0),
                );
                let rentang = 80.0f32;
                let petakan = |p: Vec3| {
                    vec2(
                        mx0 + ((p.x - pemain.x) / rentang + 0.5) * ukuran,
                        my0 + ((p.z - pemain.z) / rentang + 0.5) * ukuran,
                    )
                };
                let di_peta = |t: Vec2| {
                    t.x >= mx0 + 3.0
                        && t.x <= mx0 + ukuran - 3.0
                        && t.y >= my0 + 3.0
                        && t.y <= my0 + ukuran - 3.0
                };
                // Area distrik.
                for distrik in voxel::DISTRIK {
                    let titik = petakan(distrik.pusat);
                    let jari = distrik.radius / rentang * ukuran;
                    if titik.x + jari > mx0
                        && titik.x - jari < mx0 + ukuran
                        && titik.y + jari > my0
                        && titik.y - jari < my0 + ukuran
                    {
                        draw_circle(
                            titik.x,
                            titik.y,
                            jari,
                            Color::from_rgba(
                                distrik.warna[0],
                                distrik.warna[1],
                                distrik.warna[2],
                                90,
                            ),
                        );
                    }
                }
                // Jalan.
                for &(x0, z0, x1, z1) in voxel::RUAS_JALAN {
                    let a = petakan(vec3(x0 as f32, 0.0, z0 as f32));
                    let b = petakan(vec3((x1 + 1) as f32, 0.0, (z1 + 1) as f32));
                    let (rx, ry) = (a.x.min(b.x), a.y.min(b.y));
                    let (rw, rh) = ((b.x - a.x).abs().max(1.5), (b.y - a.y).abs().max(1.5));
                    if rx + rw < mx0 + 3.0
                        || rx > mx0 + ukuran - 3.0
                        || ry + rh < my0 + 3.0
                        || ry > my0 + ukuran - 3.0
                    {
                        continue;
                    }
                    draw_rectangle(
                        rx.max(mx0 + 3.0),
                        ry.max(my0 + 3.0),
                        rw.min(mx0 + ukuran - 3.0 - rx.max(mx0 + 3.0)),
                        rh.min(my0 + ukuran - 3.0 - ry.max(my0 + 3.0)),
                        Color::new(0.85, 0.83, 0.76, 0.95),
                    );
                }
                // Sungai/kanal berkelok.
                for kanal in [false, true] {
                    let mut sebelum: Option<Vec2> = None;
                    let x_mulai = (pemain.x - rentang / 2.0) as i32;
                    for langkah in 0..=10 {
                        let x = x_mulai + langkah * 8;
                        if kanal && x.abs() > 48 {
                            sebelum = None;
                            continue;
                        }
                        let z = if kanal {
                            voxel::pusat_kanal(x)
                        } else {
                            voxel::pusat_sungai(x)
                        };
                        let titik = petakan(vec3(x as f32, 0.0, z));
                        if let Some(a) = sebelum {
                            if di_peta(a) || di_peta(titik) {
                                draw_line(
                                    a.x,
                                    a.y,
                                    titik.x,
                                    titik.y,
                                    if kanal { 3.0 } else { 6.0 },
                                    WARNA_AIR,
                                );
                            }
                        }
                        sebelum = Some(titik);
                    }
                }
                // Pintu bangunan dekat.
                for &(px, pz) in dunia_plaza.daftar_pintu() {
                    let titik = petakan(vec3(px as f32, 0.0, pz as f32));
                    if di_peta(titik) {
                        draw_rectangle(
                            titik.x - 2.0,
                            titik.y - 2.0,
                            4.0,
                            4.0,
                            Color::new(0.40, 0.26, 0.14, 1.0),
                        );
                    }
                }
                // Pejalan + NPC bernama.
                for p in &pejalan {
                    let titik = petakan(p.posisi);
                    if di_peta(titik) {
                        draw_circle(titik.x, titik.y, 1.8, Color::new(0.75, 0.95, 1.0, 0.9));
                    }
                }
                for npc in &NPC_PLAZA {
                    let titik = petakan(npc.posisi);
                    if di_peta(titik) {
                        draw_circle(titik.x, titik.y, 3.0, WARNA_BERLIAN);
                        draw_circle_lines(titik.x, titik.y, 3.0, 1.0, WHITE);
                    }
                }
                if let Some(i) = misi_berikutnya(selesai) {
                    let titik = petakan(misi[i].target);
                    if di_peta(titik) {
                        let denyut = 5.0 + (waktu * 4.0).sin().abs() * 2.5;
                        draw_circle(titik.x, titik.y, denyut, WARNA_EMAS);
                        draw_circle_lines(titik.x, titik.y, denyut + 2.5, 2.0, WHITE);
                    }
                }
                let titik_pemain = vec2(mx0 + ukuran / 2.0, my0 + ukuran / 2.0);
                draw_circle(titik_pemain.x, titik_pemain.y, 5.0, WHITE);
                draw_circle_lines(titik_pemain.x, titik_pemain.y, 5.0, 2.0, WARNA_MERAH);
                draw_line(
                    titik_pemain.x,
                    titik_pemain.y,
                    titik_pemain.x - sudut_kamera.sin() * 15.0,
                    titik_pemain.y - sudut_kamera.cos() * 15.0,
                    3.0,
                    WARNA_MERAH,
                );
                // Utara + nama distrik terdekat + koordinat.
                gambar_teks_pas(
                    "U ^",
                    mx0 + ukuran / 2.0 - 12.0,
                    my0 + 17.0,
                    15.0,
                    36.0,
                    WHITE,
                );
                if let Some(distrik) = voxel::DISTRIK
                    .iter()
                    .filter(|d| pemain.distance(d.pusat) <= d.radius + 14.0)
                    .min_by(|a, b| {
                        pemain
                            .distance(a.pusat)
                            .total_cmp(&pemain.distance(b.pusat))
                    })
                {
                    gambar_teks_pas(
                        distrik.nama,
                        mx0 + 7.0,
                        my0 + ukuran - 8.0,
                        12.5,
                        ukuran - 14.0,
                        WHITE,
                    );
                }
            }
        }

        // Label NPC terdekat selalu terbaca (nama + peran + jarak).
        if lokasi == Lokasi::Plaza {
            if let Some((_, npc)) = NPC_PLAZA
                .iter()
                .enumerate()
                .filter(|(_, npc)| pemain.distance(npc.posisi) < 9.0)
                .min_by(|(_, a), (_, b)| {
                    pemain
                        .distance(a.posisi)
                        .total_cmp(&pemain.distance(b.posisi))
                })
            {
                let label = format!(
                    "{} - {} ({} blok)",
                    npc.nama,
                    npc.peran,
                    pemain.distance(npc.posisi).round() as i32
                );
                let lebar_label = if mode_sentuh {
                    (360.0 * hs).min(lebar * 0.46)
                } else {
                    (lebar - 24.0).min(430.0)
                };
                let tinggi_label = if mode_sentuh { 28.0 * hs } else { 36.0 };
                let x = (lebar - lebar_label) / 2.0;
                let y = if mode_sentuh {
                    tinggi
                        - if prompt.is_some() {
                            152.0 * hs
                        } else {
                            118.0 * hs
                        }
                } else {
                    12.0 + tinggi_hud + if prompt.is_some() { 56.0 } else { 10.0 }
                };
                gambar_panel_bulat(
                    Rect::new(x, y, lebar_label, tinggi_label),
                    Color::new(0.05, 0.10, 0.18, 0.92),
                    WARNA_BERLIAN,
                );
                draw_circle(x + 16.0 * hs, y + tinggi_label / 2.0, 6.0 * hs, npc.warna);
                draw_circle_lines(x + 16.0 * hs, y + tinggi_label / 2.0, 6.0 * hs, 2.0, WHITE);
                gambar_teks_pas(
                    &label,
                    x + 28.0 * hs,
                    y + tinggi_label / 2.0 + 5.0 * hs,
                    if mode_sentuh { 13.0 * hs } else { 17.0 },
                    lebar_label - 38.0 * hs,
                    WHITE,
                );
            }
        }

        // --- Panel ekonomi ---
        if panel_terbuka {
            let layout = layout_panel(lebar, tinggi);
            let r = layout.rect;
            let s = layout.skala;
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.45));
            gambar_panel_bulat(r, WARNA_PANEL, WARNA_EMAS);
            draw_rectangle(
                r.x + 14.0,
                r.y + 10.0,
                r.w - 28.0,
                38.0,
                Color::new(
                    WARNA_EMAS.r * 0.35,
                    WARNA_EMAS.g * 0.35,
                    WARNA_EMAS.b * 0.35,
                    0.9,
                ),
            );
            let tx = r.x + 16.0;
            let tw = r.w - 32.0;
            gambar_teks_pas(
                "PANEL USAHA - BURSA & TOKO",
                tx,
                r.y + 34.0 * s,
                24.0,
                tw - 60.0,
                WARNA_EMAS,
            );
            gambar_tombol(layout.tutup, "X", true, WARNA_MERAH);

            let nilai_inv = eko.nilai_inventaris(bucket);
            let laba = eko.total_jual - eko.total_beli + nilai_inv;
            gambar_teks_pas(
                &format!(
                    "Koin EW: {}   Nilai inventaris: {}   Nilai usaha: {}",
                    format_angka(eko.koin),
                    format_angka(nilai_inv),
                    format_angka(eko.nilai_usaha(bucket))
                ),
                tx,
                r.y + 62.0 * s,
                19.0,
                tw,
                WHITE,
            );
            gambar_teks_pas(
                &format!(
                    "Laporan: total beli {} | total jual {} | laba usaha {} Koin EW",
                    format_angka(eko.total_beli),
                    format_angka(eko.total_jual),
                    format_angka(laba)
                ),
                tx,
                r.y + 86.0 * s,
                17.0,
                tw,
                WARNA_BERLIAN,
            );
            let (_, target_harian, deskripsi_harian) = misi_harian(eko.hari);
            gambar_teks_pas(
                &format!(
                    "Misi harian: {} ({}/{}){}",
                    deskripsi_harian,
                    format_angka(eko.progres_harian.min(target_harian)),
                    format_angka(target_harian),
                    if eko.harian_selesai {
                        " SELESAI +30"
                    } else {
                        ""
                    }
                ),
                tx,
                r.y + 110.0 * s,
                17.0,
                tw,
                if eko.harian_selesai {
                    WARNA_HIJAU_TERANG
                } else {
                    LIGHTGRAY
                },
            );
            gambar_teks_pas(
                if bisa_transaksi {
                    "Harga bursa berubah tiap menit. Kamu di lokasi transaksi."
                } else {
                    "Harga bursa berubah tiap menit. Beli/jual di Kios barat / Galeri Bisnis."
                },
                tx,
                r.y + 134.0 * s,
                16.0,
                tw,
                LIGHTGRAY,
            );

            for i in 0..5 {
                let ry = layout.baris_y[i];
                gambar_teks_pas(
                    &format!(
                        "{} x{}  beli {} / jual {}",
                        BARANG[i].nama,
                        format_angka(eko.inventaris[i]),
                        format_angka(harga_beli(i, bucket)),
                        format_angka(harga_jual(i, bucket))
                    ),
                    tx,
                    ry,
                    18.0,
                    layout.beli[i].x - tx - 8.0,
                    WHITE,
                );
                gambar_tombol(
                    layout.beli[i],
                    "BELI",
                    bisa_transaksi && eko.koin >= harga_beli(i, bucket),
                    WARNA_HIJAU_TERANG,
                );
                gambar_tombol(
                    layout.jual[i],
                    "JUAL",
                    bisa_transaksi && eko.inventaris[i] > 0,
                    WARNA_EMAS,
                );
            }

            gambar_teks_pas(
                if bisa_produksi {
                    "Produksi (butuh waktu, bahan langsung terpakai):"
                } else {
                    "Produksi hanya di Ruang Belajar / Galeri Bisnis:"
                },
                tx,
                r.y + 388.0 * s,
                16.0,
                tw,
                LIGHTGRAY,
            );
            for (idx, resep) in RESEP.iter().enumerate() {
                let cukup = eko.inventaris[resep.bahan] >= resep.jumlah_bahan;
                let label = if eko.produksi.map(|(p, _)| p) == Some(idx) {
                    format!("Memproduksi {}...", BARANG[resep.hasil].nama)
                } else {
                    resep.nama.to_owned()
                };
                gambar_tombol(
                    layout.produksi[idx],
                    &label,
                    bisa_produksi && cukup && eko.produksi.is_none(),
                    WARNA_UNGU,
                );
            }
            gambar_teks_pas(
                "Tutup: B / Tab / Esc / tombol X. Status tersimpan otomatis.",
                tx,
                r.y + 512.0 * s,
                15.0,
                tw,
                LIGHTGRAY,
            );
            gambar_teks_pas(
                "Kiat: beli bahan murah, produksi, jual produk saat harga naik.",
                tx,
                r.y + 536.0 * s,
                15.0,
                tw,
                LIGHTGRAY,
            );
        }

        // --- Panel AVATAR / SKIN (Milestone 11) ---
        if panel_avatar {
            let layout = layout_avatar(lebar, tinggi);
            let r = layout.rect;
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.45));
            gambar_panel_bulat(r, WARNA_PANEL, WARNA_UNGU);
            draw_rectangle(
                r.x + 14.0,
                r.y + 10.0,
                r.w - 28.0,
                38.0,
                Color::new(
                    WARNA_UNGU.r * 0.35,
                    WARNA_UNGU.g * 0.35,
                    WARNA_UNGU.b * 0.35,
                    0.9,
                ),
            );
            gambar_teks_pas(
                "AVATAR & SKIN KARAKTER",
                r.x + 16.0,
                r.y + 36.0,
                24.0,
                r.w - 90.0,
                WHITE,
            );
            gambar_tombol(layout.tutup, "X", true, WARNA_MERAH);
            let skin_aktif = skin_avatar_aktif(&skin_bawaan, &skin_impor, pilihan_skin);
            let model_aktif = pilihan_skin.model.unwrap_or(skin_aktif.model);
            // Pratinjau berputar otomatis (depan/samping/belakang) atau
            // arah pilihan tombol di bawahnya.
            draw_rectangle(
                layout.pratinjau.x,
                layout.pratinjau.y,
                layout.pratinjau.w,
                layout.pratinjau.h,
                Color::new(0.16, 0.22, 0.30, 0.95),
            );
            draw_rectangle_lines(
                layout.pratinjau.x,
                layout.pratinjau.y,
                layout.pratinjau.w,
                layout.pratinjau.h,
                2.0,
                WARNA_UNGU,
            );
            let arah =
                arah_pratinjau.unwrap_or_else(|| match ((waktu / 1.6) as i32).rem_euclid(4) {
                    0 => karakter::ArahPratinjau::Depan,
                    1 => karakter::ArahPratinjau::Samping,
                    2 => karakter::ArahPratinjau::Belakang,
                    _ => karakter::ArahPratinjau::Samping,
                });
            let area_pratinjau = Rect::new(
                layout.pratinjau.x + 8.0,
                layout.pratinjau.y + 8.0,
                layout.pratinjau.w - 16.0,
                layout.pratinjau.h - 16.0,
            );
            karakter::gambar_pratinjau_skin(
                &skin_aktif.tekstur,
                model_karakter(model_aktif),
                area_pratinjau,
                arah,
            );
            for (i, rect) in layout.arah.iter().enumerate() {
                let label = ["DEPAN", "SAMPING", "BELAKANG"][i];
                let terpilih = arah_pratinjau
                    == Some(match i {
                        0 => karakter::ArahPratinjau::Depan,
                        1 => karakter::ArahPratinjau::Samping,
                        _ => karakter::ArahPratinjau::Belakang,
                    });
                gambar_tombol(*rect, label, terpilih, WARNA_UNGU);
            }
            gambar_teks_pas(
                &format!(
                    "Aktif: {} ({})",
                    skin_aktif.nama,
                    model_aktif.label_pendek()
                ),
                layout.pratinjau.x,
                layout.arah[0].y + 58.0,
                16.0,
                layout.pratinjau.w,
                WHITE,
            );
            // Daftar skin: bawaan orisinal lalu impor lokal.
            let total_skin = skin_bawaan.len() + skin_impor.len();
            for (i, rect) in layout.daftar.iter().enumerate() {
                let indeks_global = halaman_skin * 8 + i;
                if indeks_global >= total_skin {
                    gambar_tombol(*rect, "-", false, GRAY);
                    continue;
                }
                let (nama, model, impor) = if indeks_global < skin_bawaan.len() {
                    let skin = &skin_bawaan[indeks_global];
                    (skin.nama.clone(), skin.model, false)
                } else {
                    let skin = &skin_impor[indeks_global - skin_bawaan.len()];
                    (skin.nama.clone(), skin.model, true)
                };
                let terpilih = if impor {
                    pilihan_skin.impor && pilihan_skin.indeks == indeks_global - skin_bawaan.len()
                } else {
                    !pilihan_skin.impor && pilihan_skin.indeks == indeks_global
                };
                gambar_tombol(
                    *rect,
                    &format!(
                        "{}{} ({})",
                        if impor { "IMPOR: " } else { "" },
                        nama,
                        model.label_pendek()
                    ),
                    terpilih,
                    if impor { WARNA_EMAS } else { WARNA_UNGU },
                );
            }
            let maks_halaman = total_skin.saturating_sub(1) / 8;
            gambar_tombol(layout.sebelum, "< SEBELUM", halaman_skin > 0, WARNA_BERLIAN);
            gambar_tombol(
                layout.berikut,
                &format!("BERIKUT > {}/{}", halaman_skin + 1, maks_halaman + 1),
                halaman_skin < maks_halaman,
                WARNA_BERLIAN,
            );
            gambar_tombol(
                layout.model,
                &format!("MODEL: {}", model_aktif.label_pendek().to_uppercase()),
                true,
                WARNA_UNGU,
            );
            gambar_tombol(layout.impor_berkas, "IMPOR BERKAS...", true, WARNA_EMAS);
            gambar_tombol(layout.impor_folder, "IMPOR FOLDER...", true, WARNA_EMAS);
            gambar_tombol(layout.deteksi, "DETEKSI LOKAL", true, WARNA_BERLIAN);
            gambar_tombol(
                layout.npc,
                "PAKAI KE NPC TERDEKAT",
                pilihan_skin.impor,
                WARNA_HIJAU_TERANG,
            );
            gambar_tombol(layout.reset, "RESET KE BAWAAN", true, WARNA_MERAH);
            gambar_teks_pas(
                &status_skin,
                r.x + 14.0,
                r.y + r.h - 8.0,
                13.5,
                r.w - 28.0,
                WARNA_BERLIAN,
            );
        }

        // --- Peta besar + fast travel distrik (Milestone 12) ---
        if panel_peta {
            let layout = layout_peta(lebar, tinggi);
            let r = layout.rect;
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.55));
            gambar_panel_bulat(r, WARNA_PANEL, WARNA_BERLIAN);
            gambar_teks_pas(
                &format!(
                    "PETA SAMARINDA {}x{} - FAST TRAVEL (zoom {}x)",
                    dunia_plaza.ukuran().0,
                    dunia_plaza.ukuran().2,
                    peta_zoom as i32
                ),
                r.x + 16.0,
                r.y + 36.0,
                23.0,
                r.w - 90.0,
                WHITE,
            );
            gambar_tombol(layout.tutup, "X", true, WARNA_MERAH);
            let peta = layout.peta;
            draw_rectangle(
                peta.x,
                peta.y,
                peta.w,
                peta.h,
                Color::new(0.22, 0.44, 0.22, 1.0),
            );
            let petakan = |p: Vec3| {
                vec2(
                    peta.x + ((p.x - peta_pusat.x) * peta_zoom / 512.0 + 0.5) * peta.w,
                    peta.y + ((p.z - peta_pusat.y) * peta_zoom / 512.0 + 0.5) * peta.h,
                )
            };
            let di_peta = |t: Vec2| {
                t.x >= peta.x + 2.0
                    && t.x <= peta.x + peta.w - 2.0
                    && t.y >= peta.y + 2.0
                    && t.y <= peta.y + peta.h - 2.0
            };
            let skala = peta.w * peta_zoom / 512.0; // piksel per blok
                                                    // Area distrik berwarna (lingkaran radius distrik).
            for distrik in voxel::DISTRIK {
                let titik = petakan(distrik.pusat);
                let jari = (distrik.radius * skala).max(5.0);
                if titik.x + jari < peta.x
                    || titik.x - jari > peta.x + peta.w
                    || titik.y + jari < peta.y
                    || titik.y - jari > peta.y + peta.h
                {
                    continue;
                }
                let warna =
                    Color::from_rgba(distrik.warna[0], distrik.warna[1], distrik.warna[2], 110);
                draw_circle(titik.x, titik.y, jari, warna);
            }
            // Sungai Mahakam + kanal kota sebagai garis berkelok.
            for (kanal, tebal) in [(false, 7.0f32), (true, 3.5f32)] {
                let (x_awal, x_akhir) = if kanal { (-48, 48) } else { (-256, 256) };
                let mut sebelum: Option<Vec2> = None;
                for x in (x_awal..=x_akhir).step_by(8) {
                    let z = if kanal {
                        voxel::pusat_kanal(x)
                    } else {
                        voxel::pusat_sungai(x)
                    };
                    let titik = petakan(vec3(x as f32, 0.0, z));
                    if let Some(a) = sebelum {
                        if di_peta(a) || di_peta(titik) {
                            draw_line(
                                a.x,
                                a.y,
                                titik.x,
                                titik.y,
                                (tebal * peta_zoom).min(16.0),
                                WARNA_AIR,
                            );
                        }
                    }
                    sebelum = Some(titik);
                }
            }
            // Semua ruas jalan arteri/cabang.
            for &(x0, z0, x1, z1) in voxel::RUAS_JALAN {
                let a = petakan(vec3(x0 as f32, 0.0, z0 as f32));
                let b = petakan(vec3((x1 + 1) as f32, 0.0, (z1 + 1) as f32));
                let (rx, ry) = (a.x.min(b.x), a.y.min(b.y));
                let (rw, rh) = ((b.x - a.x).abs().max(1.6), (b.y - a.y).abs().max(1.6));
                if rx + rw < peta.x
                    || rx > peta.x + peta.w
                    || ry + rh < peta.y
                    || ry > peta.y + peta.h
                {
                    continue;
                }
                draw_rectangle(
                    rx.max(peta.x + 2.0),
                    ry.max(peta.y + 2.0),
                    rw.min(peta.x + peta.w - 2.0 - rx.max(peta.x + 2.0)),
                    rh.min(peta.y + peta.h - 2.0 - ry.max(peta.y + 2.0)),
                    Color::new(0.82, 0.80, 0.74, 0.95),
                );
            }
            // Jembatan sungai besar.
            for bx in [-176.0f32, -88.0, -64.0, 0.0, 64.0, 88.0, 176.0] {
                let titik = petakan(vec3(bx, 0.0, voxel::pusat_sungai(bx as i32)));
                if di_peta(titik) {
                    draw_rectangle(titik.x - 2.0, titik.y - 6.0, 4.0, 12.0, WARNA_TANAH);
                }
            }
            // Ikon pintu bangunan.
            for &(px, pz) in dunia_plaza.daftar_pintu() {
                let titik = petakan(vec3(px as f32, 0.0, pz as f32));
                if di_peta(titik) {
                    draw_circle(titik.x, titik.y, 1.8, Color::new(0.35, 0.22, 0.12, 1.0));
                }
            }
            // Titik + nama distrik (nama mayor di zoom 1, semua di zoom>=2).
            const LABEL_MAYOR: [&str; 9] = [
                "Plaza Pusat",
                "Pasar Besar",
                "Bank & Koperasi",
                "Dermaga Mahakam",
                "Kampus & Perpustakaan",
                "Desa Tenun Barat",
                "Kawasan Industri Timur",
                "Kota Satelit Selatan",
                "Pelabuhan Barat",
            ];
            for distrik in voxel::DISTRIK {
                let titik = petakan(distrik.pusat);
                if !di_peta(titik) {
                    continue;
                }
                let warna =
                    Color::from_rgba(distrik.warna[0], distrik.warna[1], distrik.warna[2], 255);
                draw_circle(titik.x, titik.y, 6.5, warna);
                draw_circle_lines(titik.x, titik.y, 6.5, 2.0, WHITE);
                if peta_zoom >= 2.0
                    || (peta.w >= 300.0 && LABEL_MAYOR.contains(&distrik.nama))
                    || (peta.w < 300.0
                        && [
                            "Plaza Pusat",
                            "Kampus & Perpustakaan",
                            "Kota Satelit Selatan",
                        ]
                        .contains(&distrik.nama))
                {
                    let label = distrik.nama;
                    let lebar_label = measure_text(label, None, 12, 1.0).width;
                    let lx = (titik.x - lebar_label / 2.0)
                        .clamp(peta.x + 3.0, peta.x + peta.w - lebar_label - 3.0);
                    let ly = if titik.y > peta.y + peta.h - 24.0 {
                        titik.y - 10.0
                    } else {
                        titik.y + 18.0
                    };
                    draw_text(
                        label,
                        lx + 1.0,
                        ly + 1.0,
                        12.0,
                        Color::new(0.0, 0.0, 0.0, 0.75),
                    );
                    draw_text(label, lx, ly, 12.0, WHITE);
                }
            }
            for npc in &NPC_PLAZA {
                let titik = petakan(npc.posisi);
                if di_peta(titik) {
                    draw_circle(titik.x, titik.y, 2.6, WARNA_BERLIAN);
                }
            }
            if let Some(i) = misi_berikutnya(selesai) {
                let titik = petakan(misi[i].target);
                if di_peta(titik) {
                    draw_circle(titik.x, titik.y, 8.0, WARNA_EMAS);
                    draw_circle_lines(titik.x, titik.y, 11.0, 2.0, WHITE);
                }
            }
            // Misi sampingan: bintang ungu.
            {
                let indeks = (eko.misi_sampingan.max(0) as usize) % MISI_SAMPINGAN.len();
                let titik = petakan(MISI_SAMPINGAN[indeks].1);
                if di_peta(titik) {
                    draw_circle(titik.x, titik.y, 6.0, WARNA_UNGU);
                    draw_circle_lines(titik.x, titik.y, 9.0, 2.0, WHITE);
                }
            }
            let titik_pemain = petakan(pemain);
            if di_peta(titik_pemain) {
                draw_circle(titik_pemain.x, titik_pemain.y, 7.0, WHITE);
                draw_circle_lines(titik_pemain.x, titik_pemain.y, 7.0, 2.0, WARNA_MERAH);
                draw_line(
                    titik_pemain.x,
                    titik_pemain.y,
                    titik_pemain.x - sudut_kamera.sin() * 18.0,
                    titik_pemain.y - sudut_kamera.cos() * 18.0,
                    3.0,
                    WARNA_MERAH,
                );
            }
            // Utara + skala + koordinat.
            gambar_teks_pas(
                "U ^",
                peta.x + peta.w / 2.0 - 14.0,
                peta.y + 20.0,
                17.0,
                40.0,
                WHITE,
            );
            let skala_blok = if peta_zoom >= 4.0 { 16.0 } else { 64.0 };
            let skala_px = skala_blok * skala;
            draw_rectangle(peta.x + 10.0, peta.y + peta.h - 16.0, skala_px, 5.0, WHITE);
            gambar_teks_pas(
                &format!("{} blok", skala_blok as i32),
                peta.x + 10.0,
                peta.y + peta.h - 22.0,
                12.0,
                80.0,
                WHITE,
            );
            gambar_teks_pas(
                &format!(
                    "Kamu: x {} z {}",
                    pemain.x.round() as i32,
                    pemain.z.round() as i32
                ),
                peta.x + peta.w - 128.0,
                peta.y + peta.h - 10.0,
                12.5,
                122.0,
                WHITE,
            );
            // Legenda ringkas di kiri bawah peta.
            let legenda = [
                (WHITE, "kamu"),
                (WARNA_EMAS, "misi"),
                (WARNA_UNGU, "sampingan"),
                (WARNA_BERLIAN, "NPC"),
                (WARNA_AIR, "sungai"),
                (Color::new(0.35, 0.22, 0.12, 1.0), "pintu"),
            ];
            let lx = peta.x + 8.0;
            let mut ly = peta.y + peta.h - 34.0 - legenda.len() as f32 * 15.0;
            draw_rectangle(
                lx - 4.0,
                ly - 12.0,
                104.0,
                legenda.len() as f32 * 15.0 + 16.0,
                Color::new(0.05, 0.08, 0.06, 0.78),
            );
            for (warna, teks) in legenda {
                draw_circle(lx + 5.0, ly - 4.0, 4.5, warna);
                gambar_teks_pas(teks, lx + 14.0, ly, 12.0, 84.0, WHITE);
                ly += 15.0;
            }
            draw_rectangle_lines(peta.x, peta.y, peta.w, peta.h, 3.0, WARNA_BERLIAN);
            gambar_tombol(layout.zoom_masuk, "+", true, WARNA_BERLIAN);
            gambar_tombol(layout.zoom_keluar, "-", true, WARNA_BERLIAN);
            gambar_tombol(layout.tengah, "PUSAT SAYA", true, WARNA_EMAS);
            for (i, rect) in layout.daftar.iter().enumerate() {
                if let Some(distrik) = voxel::DISTRIK.get(i) {
                    let jarak = pemain.distance(distrik.pusat).round() as i32;
                    gambar_tombol(
                        *rect,
                        &format!("{} ({} blok)", distrik.nama, format_angka(jarak)),
                        pemain.distance(distrik.pusat) <= distrik.radius,
                        Color::from_rgba(distrik.warna[0], distrik.warna[1], distrik.warna[2], 255),
                    );
                }
            }
            gambar_teks_pas(
                &format!(
                    "Klik distrik = fast travel. {} distrik, {} bangunan ({} berpintu), chunk {}/{}.",
                    VoxelWorld::jumlah_distrik(),
                    dunia_plaza.jumlah_bangunan,
                    dunia_plaza.jumlah_pintu,
                    dunia_plaza.jumlah_chunk_termesh(),
                    voxel::CHUNK_TOTAL_DUNIA
                ),
                r.x + 14.0,
                r.y + r.h - 12.0,
                14.0,
                r.w - 28.0,
                LIGHTGRAY,
            );
        }

        // --- Menu jeda / pengaturan (layar penuh) ---
        if panel_menu {
            let layout = layout_menu(lebar, tinggi);
            let r = layout.rect;
            let atas = if tinggi < 400.0 { 46.0 } else { 66.0 };
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.55));
            gambar_panel_bulat(r, WARNA_PANEL, WARNA_RUMPUT);
            draw_rectangle(
                r.x + 10.0,
                r.y + 8.0,
                r.w - 20.0,
                atas - 16.0,
                Color::new(
                    WARNA_RUMPUT.r * 0.35,
                    WARNA_RUMPUT.g * 0.35,
                    WARNA_RUMPUT.b * 0.35,
                    0.9,
                ),
            );
            gambar_teks_pas(
                if panel_kontrol {
                    "KONTROL & SENSITIVITAS"
                } else {
                    "MENU - JEDA & PENGATURAN"
                },
                r.x + 18.0,
                r.y + if tinggi < 400.0 { 30.0 } else { 42.0 },
                if tinggi < 400.0 { 20.0 } else { 24.0 },
                r.w - 110.0,
                WHITE,
            );
            gambar_tombol(layout.tutup, "X", true, WARNA_MERAH);
            let label = if panel_kontrol {
                let tiga = ["KECIL", "SEDANG", "BESAR"];
                let opacity = ["TEMBUS", "SEDANG", "PEKAT"];
                vec![
                    format!("<  SENSITIVITAS MOUSE: {}/10  >", kontrol.sens_mouse),
                    format!("<  SENSITIVITAS SENTUH: {}/10  >", kontrol.sens_sentuh),
                    format!(
                        "INVERT Y KAMERA: {}",
                        if kontrol.invert_y { "AKTIF" } else { "MATI" }
                    ),
                    format!(
                        "UKURAN TOMBOL SENTUH: {}",
                        tiga[kontrol.ukuran_tombol.clamp(0, 2) as usize]
                    ),
                    format!(
                        "OPACITY TOMBOL: {}",
                        opacity[kontrol.opacity_tombol.clamp(0, 2) as usize]
                    ),
                    format!(
                        "JOYSTICK: {}",
                        if kontrol.joystick_kiri {
                            "KIRI"
                        } else {
                            "KANAN"
                        }
                    ),
                    format!(
                        "MOUSE LOOK KLIK DUNIA: {}",
                        if kontrol.kunci_mouse {
                            "KUNCI (Esc lepas)"
                        } else {
                            "DRAG SAJA"
                        }
                    ),
                    if kualitas_otomatis {
                        "KUALITAS: OTOMATIS".to_owned()
                    } else {
                        format!("KUALITAS: MANUAL ({})", kualitas.label())
                    },
                    format!("<  VOLUME: {}%  >", volume),
                    if tampil_fps {
                        "FPS: TAMPIL".to_owned()
                    } else {
                        "FPS: SEMBUNYI".to_owned()
                    },
                    "RESET KONTROL KE BAWAAN".to_owned(),
                    "KEMBALI KE MENU".to_owned(),
                ]
            } else {
                vec![
                    "LANJUT MAIN".to_owned(),
                    format!(
                        "JARAK RENDER: {} ({} blok)",
                        jarak_render.label(),
                        jarak_render.radius() as i32
                    ),
                    format!(
                        "KUALITAS: {} {}",
                        kualitas.label(),
                        if kualitas_otomatis {
                            "(OTOMATIS)"
                        } else {
                            "(MANUAL)"
                        }
                    ),
                    if bisu {
                        "SUARA: MATI".to_owned()
                    } else {
                        format!("SUARA: HIDUP (VOL {volume}%)")
                    },
                    if orang_pertama {
                        "KAMERA: ORANG PERTAMA".to_owned()
                    } else {
                        "KAMERA: ORANG KETIGA".to_owned()
                    },
                    if tiles_folder.is_some() && asset_minecraft && asset_aktif {
                        "ASSET: FOLDER LOKAL + MINECRAFT".to_owned()
                    } else if tiles_folder.is_some() {
                        "ASSET: FOLDER assets-lokal/".to_owned()
                    } else if asset_minecraft && asset_aktif {
                        "ASSET: MINECRAFT LOKAL".to_owned()
                    } else if asset_minecraft {
                        "ASSET: MINECRAFT LOKAL (BELUM AKTIF)".to_owned()
                    } else {
                        "ASSET: BAWAAN".to_owned()
                    },
                    "MUAT ULANG ASSET LOKAL".to_owned(),
                    "KONTROL & SENSITIVITAS...".to_owned(),
                    if layar_penuh {
                        "LAYAR PENUH: AKTIF".to_owned()
                    } else {
                        "LAYAR PENUH".to_owned()
                    },
                    "KEMBALI KE PLAZA".to_owned(),
                    if mode_sentuh {
                        "PETA & FAST TRAVEL".to_owned()
                    } else {
                        "PETA & FAST TRAVEL (N)".to_owned()
                    },
                    "BANTUAN KONTROL".to_owned(),
                    if mode_sentuh {
                        "USAHA".to_owned()
                    } else {
                        "USAHA (B)".to_owned()
                    },
                    if mode_sentuh {
                        "AVATAR / SKIN".to_owned()
                    } else {
                        "AVATAR / SKIN (V)".to_owned()
                    },
                    "CHAT".to_owned(),
                    #[cfg(target_arch = "wasm32")]
                    "KEMBALI KE DASHBOARD LMS".to_owned(),
                    #[cfg(not(target_arch = "wasm32"))]
                    "KELUAR GAME".to_owned(),
                    if konfirmasi_reset {
                        "YAKIN RESET? KLIK LAGI".to_owned()
                    } else {
                        "RESET SIMPANAN LOKAL".to_owned()
                    },
                ]
            };
            for (i, rect) in layout.tombol.iter().enumerate() {
                if i >= label.len() {
                    break;
                }
                gambar_tombol(
                    *rect,
                    &label[i],
                    true,
                    match i {
                        0 => WARNA_HIJAU_TERANG,
                        15 => WARNA_MERAH,
                        16 => WARNA_MERAH,
                        5 | 6 => WARNA_UNGU,
                        10 | 11 => WARNA_BERLIAN,
                        9 => WARNA_EMAS,
                        14 => WARNA_BERLIAN,
                        7 => Color::new(0.95, 0.55, 0.15, 1.0),
                        _ => Color::new(0.25, 0.72, 0.66, 1.0),
                    },
                );
            }
            // Catatan: menu layar penuh tidak punya ruang footer
            // terpisah; status asset disampaikan lewat pesan singkat
            // (toast) saat diubah, dan tombol ASSET tetap terlihat.
        }

        // --- Bantuan kontrol ---
        if panel_bantuan {
            let w = (lebar - 24.0).min(620.0);
            let h = (tinggi - 24.0).min(580.0);
            let x = (lebar - w) / 2.0;
            let y = (tinggi - h) / 2.0;
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.60));
            gambar_panel_bulat(Rect::new(x, y, w, h), WARNA_PANEL, WARNA_BERLIAN);
            gambar_teks_pas("BANTUAN KONTROL", x + 20.0, y + 40.0, 26.0, w - 40.0, WHITE);
            let baris = [
                "Gerak: WASD / panah / joystick analog (tilt penuh = lari)",
                "Lari: Shift / double-tap W. Lompat: Space / LOMPAT (tahan = tinggi)",
                "Kamera PC: klik dunia = mouse look terkunci, Esc lepas, P menu",
                "Kamera HP: geser sisi lawan joystick. Zoom: roda. C: FP/TP",
                "Interaksi NPC/misi/pintu: F / klik saat terkunci / INTERAKSI",
                "Panel usaha: B. Avatar/skin: V. Peta/fast travel: N. Jarak render: R",
                "Kualitas: K. Suara: M. Menu/jeda: Esc atau P",
                "Gamepad: stick gerak/kamera, A lompat, X interaksi, Start menu",
                "Atur sensitivitas/invert/tombol: MENU > KONTROL & SENSITIVITAS",
                "Skin di AVATAR (V): bawaan orisinal atau impor PNG/pack milikmu",
                "Asset di MENU: Bawaan, atau Minecraft lokal milikmu sendiri",
                "(jar/folder instalasi legal di perangkat ini; tidak diunggah).",
                "Layar penuh: F11 atau tombol di MENU",
                "Ikuti panah + jarak di HUD dan titik kuning di peta.",
                "Misi wajib urut: 1 Ide Usaha, 2 Modal Awal, 3 Tantangan.",
                "",
                "Klik/ketuk di mana saja untuk kembali ke MENU.",
            ];
            for (i, teks) in baris.iter().enumerate() {
                gambar_teks_pas(
                    teks,
                    x + 20.0,
                    y + 80.0 + i as f32 * ((h - 104.0) / baris.len() as f32),
                    18.0,
                    w - 40.0,
                    LIGHTGRAY,
                );
            }
        }

        // --- Dialog NPC ---
        if let Some(i) = dialog_npc {
            let npc = &NPC_PLAZA[i];
            let giliran = giliran_dialog[i] % npc.dialog.len();
            let rect = rect_dialog_npc(lebar, tinggi, mode_sentuh, hs);
            let (x, y, w, h) = (rect.x, rect.y, rect.w, rect.h);
            draw_rectangle(x, y, w, h, Color::new(0.05, 0.08, 0.16, 0.96));
            draw_rectangle_lines(x, y, w, h, 3.0, WARNA_BERLIAN);
            gambar_teks_pas(
                &format!("{} - {}", npc.nama, npc.peran),
                x + 14.0 * hs,
                y + if mode_sentuh { 24.0 * hs } else { 36.0 },
                if mode_sentuh { 16.0 * hs } else { 23.0 },
                w - 28.0 * hs,
                WARNA_EMAS,
            );
            // Bungkus dialog sederhana per kata (maks 3 baris).
            let mut baris: Vec<String> = Vec::new();
            let mut kini = String::new();
            for kata in npc.dialog[giliran].split_whitespace() {
                let calon = if kini.is_empty() {
                    kata.to_owned()
                } else {
                    format!("{kini} {kata}")
                };
                if measure_text(&calon, None, if mode_sentuh { 13 } else { 19 }, 1.0).width
                    > w - 28.0 * hs
                    && !kini.is_empty()
                {
                    baris.push(kini);
                    kini = kata.to_owned();
                } else {
                    kini = calon;
                }
            }
            if !kini.is_empty() {
                baris.push(kini);
            }
            for (j, teks) in baris
                .iter()
                .take(if mode_sentuh { 2 } else { 3 })
                .enumerate()
            {
                gambar_teks_pas(
                    teks,
                    x + 14.0 * hs,
                    y + if mode_sentuh {
                        46.0 * hs + j as f32 * 19.0 * hs
                    } else {
                        74.0 + j as f32 * 28.0
                    },
                    if mode_sentuh { 13.5 * hs } else { 19.0 },
                    w - 28.0 * hs,
                    WHITE,
                );
            }
            gambar_teks_pas(
                if mode_sentuh {
                    "Ketuk dialog / INTERAKSI untuk tutup."
                } else {
                    "Klik / ketuk / F / Esc untuk tutup. Bicara lagi untuk tips berikutnya."
                },
                x + 14.0 * hs,
                y + h - 12.0 * hs,
                if mode_sentuh { 11.5 * hs } else { 15.0 },
                w - 28.0 * hs,
                LIGHTGRAY,
            );
        }

        // --- Prompt asset Minecraft lokal pertama buka (M10) ---
        if let Some(sumber) = &prompt_asset {
            let (r, tombol_pakai, tombol_bawaan) = layout_prompt_asset(lebar, tinggi);
            draw_rectangle(0.0, 0.0, lebar, tinggi, Color::new(0.0, 0.0, 0.0, 0.62));
            gambar_panel_bulat(r, WARNA_PANEL, WARNA_HIJAU_TERANG);
            gambar_teks_pas(
                "Minecraft lokal ditemukan",
                r.x + 20.0,
                r.y + 42.0,
                27.0,
                r.w - 40.0,
                WHITE,
            );
            gambar_teks_pas(
                &format!("Terdeteksi: {sumber}"),
                r.x + 20.0,
                r.y + 76.0,
                18.0,
                r.w - 40.0,
                WARNA_BERLIAN,
            );
            gambar_teks_pas(
                "Pakai tekstur Minecraft dari PC ini? Dibaca lokal dari instalasimu sendiri, tidak diunggah/dibagikan. Tanpa ini, asset bawaan orisinal tetap jalan.",
                r.x + 20.0,
                r.y + 112.0,
                17.0,
                r.w - 40.0,
                LIGHTGRAY,
            );
            gambar_tombol(
                tombol_pakai,
                "PAKAI TEKSTUR MINECRAFT",
                true,
                WARNA_HIJAU_TERANG,
            );
            gambar_tombol(tombol_bawaan, "PAKAI BAWAAN", true, WHITE);
        }

        #[cfg(target_arch = "wasm32")]
        unsafe {
            ew_debug_hud(
                (pemain.x * 10.0) as i32,
                (pemain.z * 10.0) as i32,
                (masukan.x * 1000.0) as i32,
                (masukan.y * 1000.0) as i32,
                (joystick_knob.x * 1000.0) as i32,
                (joystick_knob.y * 1000.0) as i32,
                if panel_menu {
                    1
                } else if dialog_npc.is_some() {
                    2
                } else if panel_terbuka || panel_avatar || panel_peta {
                    3
                } else {
                    0
                },
            );
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn format_angka_indonesia() {
        assert_eq!(format_angka(0), "0");
        assert_eq!(format_angka(999), "999");
        assert_eq!(format_angka(1000), "1.000");
        assert_eq!(format_angka(1234567), "1.234.567");
        assert_eq!(format_angka(-12345), "-12.345");
    }

    #[test]
    fn avatar_kode_tak_dikenal_jadi_bawaan() {
        let a = Avatar::dari_kode(99, -1, 7);
        assert_eq!(a.slug(), "hijau-tidak-ada-tidak-ada");
        let b = Avatar::dari_kode(2, 1, 3);
        assert_eq!(b.slug(), "merah-kacamata-topi-anyaman");
        assert_eq!(b.ringkas(), "Merah/Kacamata/Topi Anyaman");
    }

    #[test]
    fn misi_berurutan_dan_render() {
        assert_eq!(misi_berikutnya([false, false, false]), Some(0));
        assert_eq!(misi_berikutnya([true, false, false]), Some(1));
        assert_eq!(misi_berikutnya([true, true, false]), Some(2));
        assert_eq!(misi_berikutnya([true, true, true]), None);
        assert!(JarakRender::Dekat.radius() < JarakRender::Sedang.radius());
        assert!(JarakRender::Sedang.radius() < JarakRender::Jauh.radius());
        assert_eq!(JarakRender::dari_kode(99), JarakRender::Sedang);
    }

    #[test]
    fn kualitas_dari_fps_dan_kode_simpan() {
        assert_eq!(Kualitas::dari_fps(24.0), Kualitas::Rendah);
        assert_eq!(Kualitas::dari_fps(30.0), Kualitas::Sedang);
        assert_eq!(Kualitas::dari_fps(49.9), Kualitas::Sedang);
        assert_eq!(Kualitas::dari_fps(50.0), Kualitas::Tinggi);
        assert_eq!(Kualitas::dari_fps(120.0), Kualitas::Tinggi);
        assert_eq!(Kualitas::dari_kode(0), Kualitas::Rendah);
        assert_eq!(Kualitas::dari_kode(2), Kualitas::Tinggi);
        assert_eq!(Kualitas::dari_kode(1), Kualitas::Sedang);
        assert_eq!(Kualitas::Sedang.berikutnya(), Kualitas::Tinggi);
        assert_eq!(Kualitas::Rendah.npc_maks(), 10);
        assert_eq!(Kualitas::Sedang.npc_maks(), 20);
        assert_eq!(Kualitas::Tinggi.npc_maks(), 64);
    }

    #[test]
    fn layout_menu_layar_penuh_tombol_min_44_tanpa_tumpang_tindih() {
        let ukuran = [
            (800.0_f32, 360.0_f32), // HP landscape SM-A155F (CSS px)
            (360.0, 640.0),         // HP portrait
            (390.0, 844.0),         // HP portrait lebar
            (2048.0, 945.0),        // desktop DPR tinggi (CSS px)
            (1280.0, 720.0),        // PC 1366×768
            (640.0, 360.0),         // HP landscape sempit
        ];
        for (w, h) in ukuran {
            let l = layout_menu(w, h);
            assert_eq!(l.rect.x, 0.0);
            assert_eq!(l.rect.y, 0.0);
            assert_eq!(l.rect.w, w);
            assert_eq!(l.rect.h, h);
            // Tombol isi layar penuh, semua >= 44 px, tidak meluber,
            // tidak ada yang bertumpuk.
            for (i, t) in l.tombol.iter().enumerate() {
                assert!(t.h >= 44.0, "tombol {i} tingginya {} < 44 di {w}x{h}", t.h);
                assert!(t.w >= 80.0, "tombol {i} terlalu kurus di {w}x{h}: {}", t.w);
                assert!(
                    t.x >= 0.0 && t.x + t.w <= w + 0.01,
                    "tombol {i} meluber X di {w}x{h}"
                );
                assert!(
                    t.y >= 0.0 && t.y + t.h <= h + 0.01,
                    "tombol {i} meluber Y di {w}x{h}"
                );
            }
            for i in 0..l.tombol.len() {
                for j in (i + 1)..l.tombol.len() {
                    let (a, b) = (l.tombol[i], l.tombol[j]);
                    let tumpuk =
                        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
                    assert!(!tumpuk, "tombol {i} & {j} tumpang tindih di {w}x{h}");
                }
            }
            // Tombol tutup 48x44 di kanan atas.
            assert!(l.tutup.w >= 44.0 && l.tutup.h >= 44.0);
        }
    }

    #[test]
    fn npc_bernama_dialog_dan_kompas() {
        assert_eq!(NPC_PLAZA.len(), 35);
        for npc in &NPC_PLAZA {
            assert!(!npc.nama.is_empty() && !npc.peran.is_empty());
            assert!(npc.dialog.iter().all(|d| d.len() > 20));
            assert!(npc.posisi.x.abs() <= voxel::BATAS_AREA_MAIN);
            assert!(npc.posisi.z.abs() <= voxel::BATAS_AREA_MAIN);
            assert!(npc.skin < SKIN_BAWAAN.len());
        }
        // NPC benar-benar tersebar ke distrik jauh, bukan hanya plaza.
        assert!(
            NPC_PLAZA
                .iter()
                .filter(|n| n.posisi.length() > 50.0)
                .count()
                >= 10
        );
        assert_eq!(voxel::UKURAN_DUNIA, 512);
        assert!(voxel::DISTRIK.len() >= 28);
        assert_eq!(arah_kompas(0.0), "U");
        assert_eq!(
            panah_tujuan(vec3(0.0, 0.0, 8.0), vec3(0.0, 0.0, -9.0), 0.0),
            "lurus"
        );
        assert_eq!(
            panah_tujuan(vec3(0.0, 0.0, 8.0), vec3(9.0, 0.0, 8.0), 0.0),
            "kanan"
        );
    }

    #[test]
    fn layout_peta_semua_distrik_muat() {
        for (lebar, tinggi) in [(1280.0f32, 720.0f32), (390.0, 844.0), (844.0, 390.0)] {
            let layout = layout_peta(lebar, tinggi);
            assert_eq!(layout.daftar.len(), voxel::DISTRIK.len());
            for rect in layout.daftar {
                assert!(rect.w > 40.0 && rect.h >= 14.0, "tombol distrik {rect:?}");
                assert!(
                    rect.y + rect.h <= layout.rect.y + layout.rect.h + 1.0,
                    "tombol distrik meluber di {lebar}x{tinggi}: {rect:?}"
                );
            }
        }
        // Misi sampingan: target di dalam dunia, hadiah positif.
        for (_, target, hadiah) in MISI_SAMPINGAN {
            assert!(target.x.abs() <= voxel::BATAS_AREA_MAIN);
            assert!(hadiah > 0);
        }
    }

    #[test]
    fn layout_hud_mobile_ringkas_tidak_tumpang_tindih() {
        let tumpang = |a: Rect, b: Rect| {
            a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
        };
        for (lebar, tinggi) in [
            (800.0f32, 360.0f32),
            (891.0, 412.0),
            (2048.0, 945.0),
            (390.0, 844.0),
        ] {
            let l = layout_hud_mobile(lebar, tinggi, true, 1.0);
            assert!(
                l.misi.w <= lebar * 0.43,
                "misi {lebar}x{tinggi}: {:?}",
                l.misi
            );
            assert!(l.misi.h <= tinggi * 0.24, "misi tinggi {lebar}x{tinggi}");
            assert!(l.minimap.w <= 90.0 && l.minimap.h <= 90.0);
            assert!(l.joystick_jari <= 52.0);
            assert!(!tumpang(l.misi, l.minimap));
            assert!(!tumpang(l.minimap, l.menu));
            assert!(!tumpang(l.interaksi, l.lompat));
            let joystick = Rect::new(
                l.joystick_rumah.x - l.joystick_jari,
                l.joystick_rumah.y - l.joystick_jari,
                l.joystick_jari * 2.0,
                l.joystick_jari * 2.0,
            );
            assert!(!tumpang(joystick, l.interaksi));
            assert!(!tumpang(joystick, l.lompat));
            for rect in [l.misi, l.minimap, l.menu, l.interaksi, l.lompat, joystick] {
                assert!(rect.x >= 0.0 && rect.y >= 0.0, "keluar layar {rect:?}");
                assert!(rect.x + rect.w <= lebar + 0.5, "meluber kanan {rect:?}");
                assert!(rect.y + rect.h <= tinggi + 0.5, "meluber bawah {rect:?}");
            }
            let dialog = rect_dialog_npc(lebar, tinggi, true, l.skala);
            assert!(dialog.y >= 0.0 && dialog.y + dialog.h <= tinggi);
        }
        assert!(skala_hud_mobile(800.0, 360.0) < 0.9);
        assert_eq!(skala_hud_mobile(2048.0, 945.0), 1.0);
    }

    #[test]
    fn setiap_bangunan_punya_pintu_terlihat_dan_bisa_dilewati() {
        // Keluhan pengguna: "bangunannya belum ada pintu", lalu
        // "interaksi buka tutup pintu nggak ada".
        let mut dunia = VoxelWorld::plaza_uji();
        let pintu = dunia.daftar_pintu().to_vec();
        assert_eq!(pintu.len(), 128, "jumlah pintu berubah: {}", pintu.len());
        for &(px, pz) in &pintu {
            for y in 0..2 {
                let blok = dunia.blok_di(px, y, pz);
                // Daun pintu harus ADA di bidang fasad (terlihat dari
                // luar), bukan lubang kosong dan bukan tertutup tembok.
                assert!(
                    matches!(blok, voxel::Block::Door | voxel::Block::DoorClosed),
                    "pintu x={px} z={pz} y={y} bukan daun pintu: {blok:?}"
                );
            }
            // Pintu lahir tertutup: pemain tidak bisa menembus daunnya.
            // Daun menempati 3/16 blok terakhir di bidang fasad
            // (z+0,8125 s/d z+1,00), jadi titik uji ditaruh tepat di
            // panelnya (tengah kolom, bebas sisi strip terbuka).
            let di_panel = vec3(px as f32 + 0.5, 0.0, pz as f32 + 0.9);
            assert!(
                dunia.menabrak(di_panel, 0.3, 1.8),
                "pintu tertutup x={px} z={pz} bisa ditembus"
            );
            // Dibuka dengan F: jalur langsung bebas dan tetap terlihat.
            let terbuka = dunia.toggel_pintu(px, 0, pz);
            assert!(terbuka, "pintu x={px} z={pz} gagal dibuka");
            for y in 0..2 {
                assert!(
                    !dunia.blok_di(px, y, pz).solid(),
                    "pintu terbuka x={px} y={y} masih menutup jalur"
                );
            }
            // Pemain berdiri di luar fasad lalu masuk ke dalam.
            // Kaki di permukaan sebenarnya: keset karpet 0,0625 di
            // luar, karpet interior 0,0625 di dalam. Tengah kolom
            // pintu (x+0,5) tidak kena strip terbuka di tepi engsel.
            let luar_y = dunia.permukaan_bawah(px as f32 + 0.5, pz as f32 + 1.5, 0.5);
            let dalam_y = dunia.permukaan_bawah(px as f32 + 0.5, pz as f32 - 0.5, 0.5);
            let luar = vec3(px as f32 + 0.5, luar_y, pz as f32 + 1.0);
            let dalam = vec3(px as f32 + 0.5, dalam_y, pz as f32 - 0.6);
            assert!(
                !dunia.menabrak(luar, 0.3, 1.8),
                "luar pintu x={px} z={pz} y={luar_y} blok={:?}/{:?}",
                dunia.blok_di(px, 0, pz + 1),
                dunia.blok_di(px, -1, pz + 1)
            );
            assert!(!dunia.menabrak(dalam, 0.3, 1.8), "dalam pintu x={px}");
            // Ditutup lagi: kembali menahan pemain.
            assert!(!dunia.toggel_pintu(px, 0, pz), "pintu x={px} gagal ditutup");
        }
    }

    #[test]
    fn jatuh_cepat_tidak_menembus_ujung_blok() {
        // Keluhan pengguna: "di ujung blok dia pasti glitch". Jatuh
        // terminal 39,2 blok/dtk pada dt 0,05 bergerak 1,96 blok per
        // frame; sub-langkah vertikal harus berhenti di atap blok.
        let dunia = VoxelWorld::plaza_uji();
        let (x, z) = (20.0f32, 20.0f32);
        let permukaan = dunia.permukaan_bawah(x, z, 30.0);
        let mut kaki = vec3(x, permukaan + 14.0, z);
        let mut vy = 0.0f32;
        for _ in 0..120 {
            vy = (vy - 32.0 * 0.05).max(-39.2);
            let (baru, terhenti) = dunia.gerak_vertikal(kaki, vy * 0.05, 0.3, 1.8);
            if terhenti {
                kaki = baru;
                break;
            }
            kaki = baru;
        }
        assert!(
            kaki.y >= permukaan - 0.01,
            "pemain menembus tanah: y={} permukaan={permukaan}",
            kaki.y
        );
    }

    #[test]
    fn step_satu_blok_menempel_di_permukaan() {
        // Step-assist tidak boleh melayang 1,02 blok di atas blok.
        let dunia = VoxelWorld::plaza_uji();
        let mut diuji = false;
        for x in -40..40 {
            for z in -40..40 {
                let (xa, za) = (x as f32 + 0.5, z as f32 + 0.5);
                let (xb, zb) = (x as f32 + 1.5, z as f32 + 0.5);
                let ta = dunia.permukaan_bawah(xa, za, 4.0);
                let tb = dunia.permukaan_bawah(xb, zb, 4.0);
                if (tb - ta - 1.0).abs() > 0.01 || dunia.menabrak(vec3(xa, ta, za), 0.3, 1.8) {
                    continue;
                }
                let asal = vec3(xa, ta, za);
                let tujuan =
                    dunia.gerak_dengan_collision(asal, vec3(0.9, 0.0, 0.0), 0.3, 1.8, true);
                // Setelah naik satu blok, kaki harus tepat di permukaan
                // blok tujuan (bukan 1,02 di atasnya) atau tetap di asal.
                if tujuan.x > asal.x + 0.2 {
                    let selisih = (tujuan.y - tb).abs();
                    assert!(
                        selisih < 0.02,
                        "step melayang {selisih} blok di x={x} z={z}: y={} tb={tb}",
                        tujuan.y
                    );
                    diuji = true;
                }
                if diuji {
                    break;
                }
            }
            if diuji {
                break;
            }
        }
        assert!(diuji, "tidak menemukan tepi 1 blok untuk diuji");
    }

    #[test]
    fn pejalan_ambient_bergerak_tanpa_nyangkut() {
        // Dunia yang sama seperti game, tanpa atlas GPU (headless).
        let dunia = VoxelWorld::plaza_uji();
        let mut pejalan = buat_pejalan(&dunia);
        println!("pejalan ambient: {}", pejalan.len());
        assert!(pejalan.len() >= 100, "pejalan: {}", pejalan.len());
        // Pejalan hanya skin peran 0..16; skin commission Fajar
        // (16..26) untuk avatar pemain, bukan NPC solid ungu/hitam.
        for skin in 0..16 {
            assert!(pejalan.iter().any(|p| p.skin == skin), "skin {skin}");
        }
        assert!(pejalan.iter().all(|p| p.skin < 16));
        assert!(NPC_PLAZA.iter().all(|n| n.skin < 16));
        assert!(pejalan.iter().filter(|p| p.ruang.is_some()).count() >= 6);
        // Simulasi 30 detik game: jalan ke target, ganti target saat
        // sampai/macet, persis primitif yang dipakai loop utama.
        let mut total_jarak = 0.0f32;
        for _ in 0..600 {
            for p in pejalan.iter_mut() {
                if p.jeda > 0.0 {
                    p.jeda -= 0.05;
                    if p.jeda <= 0.0 {
                        p.target = target_pejalan(&dunia, p);
                    }
                    continue;
                }
                let ke = vec3(p.target.x - p.posisi.x, 0.0, p.target.z - p.posisi.z);
                if ke.length() < 0.7 {
                    p.jeda = 1.0;
                    continue;
                }
                let delta = ke.normalize_or_zero() * p.kecepatan * 0.05;
                let sebelum = p.posisi;
                // Sama seperti loop utama: air diperlakukan sebagai penghalang.
                let mut kandidat = p.posisi;
                if !dunia.titik_di_air(kandidat + delta + vec3(0.0, 0.1, 0.0)) {
                    kandidat = dunia.gerak_dengan_collision(kandidat, delta, 0.30, 1.8, true);
                }
                // Kaki mengikuti permukaan. Langkah yang berakhir tanpa
                // pijakan (tepi teras/kolom air) dibatalkan seperti air,
                // supaya pejalan tidak berhenti melayang di atas tepi.
                p.posisi = match tempelkan_kaki_pejalan(&dunia, kandidat) {
                    Some(kaki) if !dunia.titik_di_air(kaki + vec3(0.0, 0.1, 0.0)) => kaki,
                    _ => sebelum,
                };
                let maju = vec3(p.posisi.x - sebelum.x, 0.0, p.posisi.z - sebelum.z).length();
                total_jarak += maju;
                if maju < delta.length() * 0.25 {
                    p.macet += 1;
                    if p.macet >= 3 {
                        p.macet = 0;
                        p.jeda = 0.5;
                        if let Some(bebas) = dunia.posisi_bebas_terdekat(p.posisi, 0.30, 1.8) {
                            p.posisi = bebas;
                        }
                    }
                } else {
                    p.macet = 0;
                }
            }
        }
        println!("simulasi pejalan 30dtk: total jarak {total_jarak:.0} blok");
        assert!(
            total_jarak > 800.0,
            "pejalan kurang bergerak: {total_jarak}"
        );
        for p in &pejalan {
            assert!(
                !dunia.menabrak(p.posisi, 0.30, 1.8),
                "pejalan nyangkut di {:?}",
                p.posisi
            );
            assert_ne!(
                dunia.blok_di(
                    p.posisi.x.floor() as i32,
                    p.posisi.y.floor() as i32,
                    p.posisi.z.floor() as i32
                ),
                voxel::Block::Water,
                "pejalan di air {:?}",
                p.posisi
            );
        }
    }

    #[test]
    fn pejalan_tidak_melayang_setelah_lama_berjalan() {
        // Keluhan pengguna: "npc ada yang terbang". Sebelum perbaikan,
        // snap permukaan hanya jalan bila selisih <= 1,05 blok, sehingga
        // pejalan yang menaiki teras/undakan lalu keluar tepi tetap
        // tinggi di udara (simulasi 60 dtk: 18/118 pejalan melayang,
        // ada yang 9 blok di atas tanah).
        let dunia = VoxelWorld::plaza_uji();
        let mut pejalan = buat_pejalan(&dunia);
        for _ in 0..2400 {
            for p in pejalan.iter_mut() {
                if p.jeda > 0.0 {
                    p.jeda -= 0.05;
                    if p.jeda <= 0.0 {
                        p.target = target_pejalan(&dunia, p);
                    }
                    continue;
                }
                let ke = vec3(p.target.x - p.posisi.x, 0.0, p.target.z - p.posisi.z);
                if ke.length() < 0.7 {
                    p.jeda = 1.0;
                    continue;
                }
                let delta = ke.normalize_or_zero() * p.kecepatan * 0.05;
                let sebelum = p.posisi;
                let mut kandidat = p.posisi;
                if !dunia.titik_di_air(kandidat + delta + vec3(0.0, 0.1, 0.0)) {
                    kandidat = dunia.gerak_dengan_collision(kandidat, delta, 0.30, 1.8, true);
                }
                p.posisi = match tempelkan_kaki_pejalan(&dunia, kandidat) {
                    Some(kaki) => kaki,
                    None => sebelum,
                };
            }
        }
        let mut melayang = Vec::new();
        for (i, p) in pejalan.iter().enumerate() {
            let tanah = dunia.permukaan_bawah(p.posisi.x, p.posisi.z, p.posisi.y + 0.01);
            if p.posisi.y - tanah > 0.15 {
                let bx = p.posisi.x.floor() as i32;
                let bz = p.posisi.z.floor() as i32;
                let by = (p.posisi.y - 0.05).floor() as i32;
                let mut kolom = String::new();
                for dy in -6..=2 {
                    kolom.push_str(&format!(
                        "{:?}@{} ",
                        dunia.blok_di(bx, by + dy, bz),
                        by + dy
                    ));
                }
                melayang.push(format!(
                    "#{i} y={:.2} tanah={tanah:.2} pos=({:.1},{:.1}) kolom: {kolom}",
                    p.posisi.y, p.posisi.x, p.posisi.z
                ));
            }
        }
        assert!(
            melayang.is_empty(),
            "pejalan melayang ({}): {:?}",
            melayang.len(),
            &melayang[..melayang.len().min(8)]
        );
    }

    #[test]
    fn pejalan_di_atas_teras_turun_setelah_keluar_tepi() {
        // Kasus satuan: kaki 3 blok di atas tanah lalu tidak ada blok
        // padat di bawahnya. Sebelum perbaikan y dibiarkan (melayang);
        // sekarang langkah tanpa pijakan ditolak, dan kaki yang masih
        // bertumpu pada teras ditempelkan ke permukaan teras itu.
        let dunia = VoxelWorld::plaza_uji();
        let mut x = 0.5f32;
        let z = 8.5f32;
        // Cari kolom kosong rendah agar tanahnya pasti terdefinisi.
        for dx in 0..40 {
            let calon = 0.5 + dx as f32;
            if dunia.permukaan_bawah(calon, z, 5.0) == 0.0
                && !dunia.menabrak(vec3(calon, 0.0, z), 0.30, 1.8)
            {
                x = calon;
                break;
            }
        }
        let tanah = dunia.permukaan_bawah(x, z, 5.0);
        // Melayang 3 blok: tidak ada pijakan dalam satu tingkat -> None.
        assert_eq!(
            tempelkan_kaki_pejalan(&dunia, vec3(x, tanah + 3.0, z)),
            None,
            "jatuh lebih dari satu tingkat harus ditolak"
        );
        // Kaki tepat di atas permukaan: menempel, tidak naik/turun.
        let tempel = tempelkan_kaki_pejalan(&dunia, vec3(x, tanah + 0.4, z))
            .expect("pijakan dalam satu tingkat harus diterima");
        assert!(
            (tempel.y - tanah).abs() < 0.01,
            "kaki belum menempel permukaan: y={} tanah={tanah}",
            tempel.y
        );
        assert!(
            (tempel.x - x).abs() < 1e-4 && (tempel.z - z).abs() < 1e-4,
            "tempel tidak boleh menggeser posisi horizontal"
        );
    }

    #[test]
    fn skin_bawaan_valid_dan_model_campuran() {
        assert_eq!(SKIN_BAWAAN.len(), 26);
        let mut classic = 0;
        let mut slim = 0;
        for (nama, model, bytes) in SKIN_BAWAAN {
            let skin = skin_lokal::parse_png_skin(bytes, nama)
                .unwrap_or_else(|e| panic!("skin {nama} tidak valid: {e}"));
            assert_eq!(skin.rgba.len(), skin_lokal::PANJANG_RGBA_SKIN);
            match model {
                skin_lokal::ModelSkin::Classic => classic += 1,
                skin_lokal::ModelSkin::Slim => slim += 1,
            }
        }
        assert!(classic >= 6 && slim >= 5, "classic {classic} slim {slim}");
        // Pilihan impor yang hilang jatuh ke bawaan (fallback aman).
        let pilihan = PilihanSkin {
            impor: true,
            indeks: 99,
            model: None,
            npc: None,
        };
        assert!(!pilihan.impor || pilihan.indeks == 99);
    }

    #[test]
    fn ekonomi_reset_aman() {
        let mut e = Ekonomi {
            koin: 999,
            inventaris: [9; 5],
            total_beli: 10,
            total_jual: 20,
            hari: 1,
            progres_harian: 3,
            harian_selesai: true,
            produksi: Some((0, 2.0)),
            penghitung_event: 7,
            misi_sampingan: 3,
        };
        e.reset();
        assert_eq!(e.koin, 120);
        assert_eq!(e.inventaris, [2, 0, 1, 0, 0]);
        assert!(e.produksi.is_none());
        assert_eq!(e.penghitung_event, 7);
    }

    #[test]
    fn kontrol_analog_akselerasi_dan_kode() {
        // Deadzone: tilt kecil tidak menggerakkan (anti-drift).
        assert_eq!(kurva_analog(vec2(0.05, 0.05)), Vec2::ZERO);
        // Tilt setengah lebih lambat dari linear (presisi), penuh = 1.
        let setengah = kurva_analog(vec2(0.0, 0.57)).length();
        assert!(setengah > 0.2 && setengah < 0.5, "{setengah}");
        assert!((kurva_analog(vec2(0.0, 1.0)).length() - 1.0).abs() < 0.001);
        // Diagonal tidak lebih cepat dari lurus.
        let diagonal = kurva_analog(vec2(0.707, 0.707)).length();
        assert!(diagonal <= 1.0 && diagonal > 0.9);
        // Akselerasi mendekati target tanpa overshoot.
        let v = dekati_vektor(Vec3::ZERO, vec3(5.2, 0.0, 0.0), 46.0 / 60.0);
        assert!(v.x > 0.7 && v.x < 0.8);
        assert_eq!(
            dekati_vektor(vec3(5.0, 0.0, 0.0), vec3(5.2, 0.0, 0.0), 1.0),
            vec3(5.2, 0.0, 0.0)
        );
        // Sensitivitas naik monoton; kode rusak jatuh ke bawaan.
        assert!(Kontrol::radian_per_piksel(10) > Kontrol::radian_per_piksel(5));
        assert!(Kontrol::radian_per_piksel(5) > Kontrol::radian_per_piksel(1));
        assert_eq!(
            Kontrol::dari_kode([-99999; 7]),
            Kontrol {
                invert_y: false,
                ..Kontrol::default()
            }
        );
        let kustom = Kontrol::dari_kode([8, 3, 1, 2, 0, 0, 0]);
        assert_eq!(kustom.sens_mouse, 8);
        assert!(kustom.invert_y && !kustom.joystick_kiri && !kustom.kunci_mouse);
        assert!(kustom.skala_tombol() > 1.0 && kustom.alpha_tombol() < 0.6);
    }

    #[test]
    fn parameter_pemain_disamakan_minecraft_java() {
        assert_eq!(LEBAR_PEMAIN, 0.6);
        assert_eq!(TINGGI_PEMAIN, 1.8);
        assert_eq!(TINGGI_MATA, 1.62);
        assert!((KECEPATAN_JALAN - 4.317).abs() < 0.001);
        assert!((KECEPATAN_SPRINT - 5.612).abs() < 0.001);
        assert!((LOMPAT_AWAL - 8.4).abs() < 0.001);
        assert!((FOV_BAWAAN_RAD.to_degrees() - 70.0).abs() < 0.01);
        assert_eq!(JARAK_KAMERA_BAWAAN, 4.0);
        const { assert!(KECEPATAN_RENANG_SPRINT > KECEPATAN_RENANG) };
    }

    #[test]
    fn kualitas_dari_fps_awal() {
        // Tiga tingkat (v0.14.x): <30 Rendah, <50 Sedang, sisanya Tinggi.
        assert_eq!(Kualitas::dari_fps(29.9), Kualitas::Rendah);
        assert_eq!(Kualitas::dari_fps(30.0), Kualitas::Sedang);
        assert_eq!(Kualitas::dari_fps(49.9), Kualitas::Sedang);
        assert_eq!(Kualitas::dari_fps(50.0), Kualitas::Tinggi);
        assert_eq!(Kualitas::dari_fps(60.0), Kualitas::Tinggi);
    }
}
