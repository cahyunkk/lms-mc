//! LMS Mulai Usaha dari Nol di Samarinda — rombak ulang Rust dari nol.
//! Axum + SQLite (rusqlite) + template server-rendered (Maud).
//! Milestone 2: registrasi, enrollment, CSRF, CRUD kelola + persetujuan,
//! video YouTube, kuis PG+essay ber-timer, sertifikat PDF, misi praktik
//! Entrepreneur World, forum per kursus, dan notifikasi.
//! Milestone 3: unggah PDF/video lokal + streaming Range, edit soal,
//! registrasi instruktur (bisa login, belum bisa kelola sampai disetujui
//! admin), profil, papan peringkat, jadwal belajar, chatbot Asisten Usaha
//! lokal, dan API ringkasan ekonomi game idempoten.
//! Milestone 4 (server+deploy): kustomisasi avatar profil yang diteruskan
//! ke iframe game, lokalisasi tampilan, mode produksi (cookie Secure,
//! header keamanan/CSP, pembatas laju, batas sesi, seed demo dan admin
//! awal dari env), /healthz + /readyz, log terstruktur key=value,
//! graceful shutdown, dan cache statis aman. Paket deploy ada di
//! deploy/DEPLOY.md; server live tidak disentuh dari kode ini.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::body::Body;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Form, Json, Multipart, Path as UrlPath, Query, State,
};
use axum::http::{header, HeaderMap, HeaderValue, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use maud::{html, Markup, PreEscaped, DOCTYPE};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

mod metaverse;

const CSS: &str = include_str!("../../../static/app.css");
const COOKIE_SESI: &str = "sesi_lms";

#[derive(Clone)]
struct AppState {
    db: Arc<Mutex<Connection>>,
    static_dir: PathBuf,
    /// Direktori data unggahan (env LMS_DATA_DIR, default `data/`).
    data_dir: PathBuf,
    config: Konfigurasi,
    /// Pembatas laju in-memory (per IP/pengguna). Cukup untuk satu
    /// instance; bila kelak multi-instance, pindahkan ke penyimpanan
    /// bersama atau batasi di reverse proxy.
    pembatas: Arc<Mutex<PembatasLaju>>,
    /// Hub dunia bersama multiplayer (WebSocket /ws).
    metaverse: Arc<Mutex<metaverse::Hub>>,
}

/// Konfigurasi dari variabel lingkungan. Rahasia (kata sandi admin awal)
/// hanya dibaca dari env saat start dan tidak pernah dicatat ke log.
#[derive(Clone)]
struct Konfigurasi {
    /// LMS_ENV=production: cookie Secure + HSTS, seed demo mati.
    produksi: bool,
    cookie_secure: bool,
    /// Seed akun/kursus demo: hanya non-produksi, atau eksplisit
    /// LMS_SEED_DEMO=1.
    seed_demo: bool,
    /// Percaya X-Forwarded-For untuk IP klien (hanya di belakang
    /// reverse proxy lokal yang menimpa header itu).
    percaya_proxy: bool,
    /// Umur maksimum sesi (detik), juga Max-Age cookie.
    sesi_maks_detik: i64,
    /// Jumlah sesi aktif maksimum per pengguna (tertua dicabut).
    sesi_maks_per_pengguna: i64,
    /// (nama, email, kata sandi) admin awal dari env, bila diatur.
    admin_awal: Option<(String, String, String)>,
}

fn env_bool(nilai: Option<&str>) -> Option<bool> {
    match nilai.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "true" | "ya" | "yes" | "on") => Some(true),
        Some("0" | "false" | "tidak" | "no" | "off") => Some(false),
        _ => None,
    }
}

impl Konfigurasi {
    fn dari_env() -> Self {
        match Self::dari_sumber(|k| std::env::var(k).ok()) {
            Ok(c) => c,
            Err(pesan) => panic!("konfigurasi tidak valid: {pesan}"),
        }
    }

    fn dari_sumber<F: Fn(&str) -> Option<String>>(ambil: F) -> Result<Self, String> {
        let produksi = matches!(
            ambil("LMS_ENV")
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str(),
            "production" | "prod" | "produksi"
        );
        let cookie_secure = env_bool(ambil("LMS_COOKIE_SECURE").as_deref()).unwrap_or(produksi);
        let seed_demo = env_bool(ambil("LMS_SEED_DEMO").as_deref()).unwrap_or(!produksi);
        let percaya_proxy = env_bool(ambil("LMS_TRUST_PROXY").as_deref()).unwrap_or(false);
        let sesi_maks_detik = match ambil("LMS_SESSION_MAX_AGE_SECS") {
            Some(v) => v
                .trim()
                .parse::<i64>()
                .map_err(|_| "LMS_SESSION_MAX_AGE_SECS harus angka detik".to_string())?,
            None => match ambil("LMS_SESSION_TTL_DAYS") {
                Some(v) => {
                    v.trim()
                        .parse::<i64>()
                        .map_err(|_| "LMS_SESSION_TTL_DAYS harus angka hari".to_string())?
                        * 86_400
                }
                None => 7 * 86_400,
            },
        }
        .clamp(3_600, 30 * 86_400);
        let sesi_maks_per_pengguna = match ambil("LMS_SESSION_MAX_PER_USER") {
            Some(v) => v
                .trim()
                .parse::<i64>()
                .map_err(|_| "LMS_SESSION_MAX_PER_USER harus angka".to_string())?,
            None => 5,
        }
        .clamp(1, 20);
        // Admin awal: email + kata sandi wajib berpasangan; nama opsional.
        let email_admin = ambil("LMS_ADMIN_EMAIL")
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty());
        let sandi_admin = ambil("LMS_ADMIN_PASSWORD").filter(|v| !v.is_empty());
        let admin_awal = match (email_admin, sandi_admin) {
            (None, None) => None,
            (Some(email), Some(sandi)) => {
                if !email_valid(&email) {
                    return Err("LMS_ADMIN_EMAIL bukan email yang valid".into());
                }
                let minimum = if produksi { 12 } else { 8 };
                if sandi.chars().count() < minimum || sandi.chars().count() > 128 {
                    return Err(format!("LMS_ADMIN_PASSWORD harus {minimum}-128 karakter"));
                }
                let nama = ambil("LMS_ADMIN_NAME")
                    .map(|v| v.trim().to_string())
                    .filter(|v| (2..=80).contains(&v.chars().count()))
                    .unwrap_or_else(|| "Admin Samarinda".to_string());
                Some((nama, email, sandi))
            }
            _ => {
                return Err(
                    "LMS_ADMIN_EMAIL dan LMS_ADMIN_PASSWORD harus diatur berpasangan".into(),
                )
            }
        };
        Ok(Self {
            produksi,
            cookie_secure,
            seed_demo,
            percaya_proxy,
            sesi_maks_detik,
            sesi_maks_per_pengguna,
            admin_awal,
        })
    }

    /// Konfigurasi pengembangan (seed demo aktif) untuk uji lama.
    #[cfg(test)]
    fn pengembangan() -> Self {
        Self::dari_sumber(|_| None).expect("konfigurasi pengembangan valid")
    }
}

/// Pembatas laju jendela geser in-memory: kunci -> waktu kejadian (epoch
/// detik). Kejadian di luar jendela dibuang; kunci kosong dibersihkan
/// berkala agar peta tidak tumbuh tanpa batas.
#[derive(Default)]
struct PembatasLaju {
    kejadian: HashMap<String, VecDeque<i64>>,
}

impl PembatasLaju {
    /// Catat satu percobaan; `true` bila masih dalam batas.
    fn izinkan(&mut self, kunci: &str, batas: u32, jendela_detik: i64, sekarang: i64) -> bool {
        if self.kejadian.len() > 10_000 {
            self.kejadian.retain(|_, antre| {
                while antre
                    .front()
                    .is_some_and(|t| *t <= sekarang - jendela_detik)
                {
                    antre.pop_front();
                }
                !antre.is_empty()
            });
        }
        let antre = self.kejadian.entry(kunci.to_string()).or_default();
        while antre
            .front()
            .is_some_and(|t| *t <= sekarang - jendela_detik)
        {
            antre.pop_front();
        }
        if antre.len() >= batas as usize {
            false
        } else {
            antre.push_back(sekarang);
            true
        }
    }
}

/// Periksa beberapa aturan sekaligus (mis. per IP kasar + per
/// IP+email/pengguna). Semua aturan yang lolos dicatat.
fn batas_lolos(state: &AppState, aturan: &[(&str, String, u32, i64)]) -> bool {
    let sekarang = epoch_sekarang();
    let mut pembatas = state.pembatas.lock().unwrap();
    aturan.iter().all(|(nama, kunci, batas, jendela)| {
        pembatas.izinkan(&format!("{nama}:{kunci}"), *batas, *jendela, sekarang)
    })
}

fn respons_batas_laju(jendela_detik: i64) -> Response {
    let mut resp = pesan_page(
        StatusCode::TOO_MANY_REQUESTS,
        "Terlalu banyak percobaan",
        "Batas percobaan tercapai. Tunggu beberapa saat lalu coba lagi.",
        None,
    );
    resp.headers_mut().insert(
        header::RETRY_AFTER,
        HeaderValue::from_str(&jendela_detik.to_string()).unwrap(),
    );
    resp
}

/// IP klien untuk pembatas laju. X-Forwarded-For hanya dipercaya bila
/// LMS_TRUST_PROXY=1 (di belakang reverse proxy lokal yang menimpa
/// header tersebut, lihat deploy/DEPLOY.md).
fn ip_klien(state: &AppState, headers: &HeaderMap, alamat: SocketAddr) -> String {
    if state.config.percaya_proxy {
        if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            if let Some(ip) = xff
                .split(',')
                .next()
                .and_then(|v| v.trim().parse::<IpAddr>().ok())
            {
                return ip.to_string();
            }
        }
    }
    alamat.ip().to_string()
}

// ---------- avatar profil (daftar putih) ----------

/// (slug, label, warna hex pratinjau). Slug inilah yang diteruskan ke
/// game sebagai bagian parameter `?avatar=<warna>-<aksesori>-<topi>`.
const AVATAR_PAKAIAN: [(&str, &str, &str); 6] = [
    ("hijau", "Hijau rumput", "#3f6b1c"),
    ("biru", "Biru sungai", "#2456a6"),
    ("merah", "Merah bata", "#b03a2e"),
    ("kuning", "Kuning emas", "#d9a514"),
    ("ungu", "Ungu obsidian", "#6c3483"),
    ("hitam", "Hitam arang", "#2d2d2d"),
];
const AVATAR_AKSESORI: [(&str, &str); 4] = [
    ("tidak-ada", "Tidak ada aksesori"),
    ("kacamata", "Kacamata"),
    ("syal", "Syal"),
    ("ransel", "Ransel"),
];
const AVATAR_TOPI: [(&str, &str); 4] = [
    ("tidak-ada", "Tidak ada topi"),
    ("cap", "Topi pet"),
    ("kupluk", "Kupluk"),
    ("topi-anyaman", "Topi anyaman"),
];

#[derive(Clone, PartialEq, Eq, Debug)]
struct Avatar {
    pakaian: String,
    aksesori: String,
    topi: String,
}

impl Default for Avatar {
    fn default() -> Self {
        Self {
            pakaian: "hijau".into(),
            aksesori: "tidak-ada".into(),
            topi: "tidak-ada".into(),
        }
    }
}

impl Avatar {
    /// Hanya kombinasi daftar putih yang diterima; nilai asing dari
    /// formulir/DB ditolak (bukan diteruskan mentah ke game/CSS).
    fn validasi(pakaian: &str, aksesori: &str, topi: &str) -> Option<Self> {
        let pakaian_ok = AVATAR_PAKAIAN.iter().any(|(slug, _, _)| *slug == pakaian);
        let aksesori_ok = AVATAR_AKSESORI.iter().any(|(slug, _)| *slug == aksesori);
        let topi_ok = AVATAR_TOPI.iter().any(|(slug, _)| *slug == topi);
        (pakaian_ok && aksesori_ok && topi_ok).then(|| Self {
            pakaian: pakaian.to_string(),
            aksesori: aksesori.to_string(),
            topi: topi.to_string(),
        })
    }

    /// Kontrak parameter iframe game: `<warna>-<aksesori>-<topi>`,
    /// contoh `hijau-kacamata-topi-anyaman`.
    /// Parse parameter game dengan pencocokan kombinasi daftar putih
    /// (slug "tidak-ada"/"topi-anyaman" mengandung strip).
    fn dari_parameter(param: &str) -> Option<Self> {
        for (pakaian, _, _) in AVATAR_PAKAIAN {
            for (aksesori, _) in AVATAR_AKSESORI {
                for (topi, _) in AVATAR_TOPI {
                    if param == format!("{pakaian}-{aksesori}-{topi}") {
                        return Self::validasi(pakaian, aksesori, topi);
                    }
                }
            }
        }
        None
    }

    fn parameter(&self) -> String {
        format!("{}-{}-{}", self.pakaian, self.aksesori, self.topi)
    }

    fn warna_hex(&self) -> &'static str {
        AVATAR_PAKAIAN
            .iter()
            .find(|(slug, _, _)| *slug == self.pakaian)
            .map(|(_, _, hex)| *hex)
            .unwrap_or("#3f6b1c")
    }

    fn label_pakaian(&self) -> &'static str {
        AVATAR_PAKAIAN
            .iter()
            .find(|(slug, _, _)| *slug == self.pakaian)
            .map(|(_, label, _)| *label)
            .unwrap_or("Hijau rumput")
    }

    fn label_aksesori(&self) -> &'static str {
        AVATAR_AKSESORI
            .iter()
            .find(|(slug, _)| *slug == self.aksesori)
            .map(|(_, label)| *label)
            .unwrap_or("Tanpa aksesori")
    }

    fn label_topi(&self) -> &'static str {
        AVATAR_TOPI
            .iter()
            .find(|(slug, _)| *slug == self.topi)
            .map(|(_, label)| *label)
            .unwrap_or("Tanpa topi")
    }

    fn ringkasan(&self) -> String {
        format!(
            "pakaian {}, {}, {}",
            self.label_pakaian().to_lowercase(),
            self.label_aksesori().to_lowercase(),
            self.label_topi().to_lowercase()
        )
    }
}

/// Pratinjau avatar murni CSS (blok kotak sesuai Blocky Voxel).
/// Semua kelas/warna berasal dari daftar putih tervalidasi.
fn pratinjau_avatar(avatar: &Avatar, nama: &str) -> Markup {
    html! {
        div.avatar-pratinjau role="img"
            aria-label=(format!("Pratinjau avatar {}: {}", nama, avatar.ringkasan())) {
            div.avatar-figur {
                span.avatar-topi.(format!("topi-{}", avatar.topi)) {}
                span.avatar-kepala {
                    span.avatar-mata.kiri {}
                    span.avatar-mata.kanan {}
                    @if avatar.aksesori == "kacamata" { span.avatar-kacamata {} }
                }
                @if avatar.aksesori == "syal" { span.avatar-syal {} }
                span.avatar-badan style=(format!("background:{}", avatar.warna_hex())) {
                }
                @if avatar.aksesori == "ransel" { span.avatar-ransel {} }
                span.avatar-kaki.kiri {}
                span.avatar-kaki.kanan {}
            }
            p.meta { "Avatar: " (avatar.ringkasan()) }
        }
    }
}

#[derive(Clone)]
struct Pengguna {
    id: i64,
    nama: String,
    email: String,
    role: String,
    csrf: String,
    /// 'aktif' | 'menunggu' | 'ditolak' (instruktur baru = menunggu).
    status: String,
    bio: String,
    kota: String,
    avatar: Avatar,
}

impl Pengguna {
    fn admin(&self) -> bool {
        self.role == "admin" && self.status == "aktif"
    }
    /// Instruktur yang belum disetujui admin BISA login (melihat dashboard,
    /// profil, jadwal, asisten) tetapi BELUM bisa mengelola kursus.
    fn pengelola(&self) -> bool {
        self.status == "aktif" && (self.role == "admin" || self.role == "instruktur")
    }
}

/// Metadata berkas unggahan materi (PDF atau video lokal).
#[derive(Clone)]
struct Berkas {
    /// Nama simpan acak di disk: `<uuid>.<ekstensi>`.
    nama_simpan: String,
    nama_asli: String,
    mime: String,
    ukuran: i64,
}

#[derive(Clone)]
struct Kursus {
    id: i64,
    judul: String,
    slug: String,
    deskripsi: String,
    kategori: String,
    instruktur_id: Option<i64>,
    status: String,
}

#[derive(Clone)]
struct Materi {
    id: i64,
    kursus_id: i64,
    judul: String,
    isi: String,
    video_url: Option<String>,
    urutan: i64,
    status: String,
    selesai: bool,
    pdf: Option<Berkas>,
    video_lokal: Option<Berkas>,
}

#[derive(Clone)]
struct Kuis {
    id: i64,
    kursus_id: i64,
    judul: String,
    deskripsi: String,
    nilai_lulus: i64,
    durasi_menit: i64,
}

#[derive(Clone)]
struct Soal {
    id: i64,
    pertanyaan: String,
    pilihan: [String; 4],
    jenis: String,
    poin: i64,
}

#[derive(Clone)]
struct Misi {
    id: i64,
    slug: String,
    judul: String,
    instruksi: String,
    ruangan: String,
    hadiah: i64,
    materi_id: Option<i64>,
}

#[derive(Clone)]
struct Notifikasi {
    id: i64,
    judul: String,
    isi: String,
    dibaca: bool,
    dibuat_pada: String,
}

// ---------- database: skema dasar + migrasi aman Milestone 2 ----------

fn tambah_kolom(conn: &Connection, tabel: &str, kolom: &str, definisi: &str) {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({tabel})"))
        .expect("pragma table_info");
    let ada = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .expect("baca table_info")
        .filter_map(|r| r.ok())
        .any(|nama| nama == kolom);
    if !ada {
        conn.execute_batch(&format!(
            "ALTER TABLE {tabel} ADD COLUMN {kolom} {definisi}"
        ))
        .expect("tambah kolom migrasi");
    }
}

#[cfg(test)]
fn buka_db(path: &Path) -> Connection {
    buka_db_dengan_konfigurasi(path, &Konfigurasi::pengembangan())
}

/// Buka DB + migrasi idempoten (aman diulang di DB lama maupun baru),
/// lalu seed sesuai konfigurasi: demo hanya bila diizinkan, admin
/// awal dari env, misi/FAQ sebagai konten produk.
fn buka_db_dengan_konfigurasi(path: &Path, config: &Konfigurasi) -> Connection {
    let conn = Connection::open(path).expect("gagal membuka database SQLite");
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS pengguna(
            id INTEGER PRIMARY KEY, nama TEXT NOT NULL, email TEXT NOT NULL UNIQUE,
            kata_sandi_hash TEXT NOT NULL, role TEXT NOT NULL DEFAULT 'siswa');
        CREATE TABLE IF NOT EXISTS sesi(
            token TEXT PRIMARY KEY, pengguna_id INTEGER NOT NULL REFERENCES pengguna(id),
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE IF NOT EXISTS kursus(
            id INTEGER PRIMARY KEY, judul TEXT NOT NULL, slug TEXT NOT NULL UNIQUE,
            deskripsi TEXT NOT NULL, kategori TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS pendaftaran(
            pengguna_id INTEGER NOT NULL, kursus_id INTEGER NOT NULL,
            PRIMARY KEY(pengguna_id, kursus_id));
        CREATE TABLE IF NOT EXISTS materi(
            id INTEGER PRIMARY KEY, kursus_id INTEGER NOT NULL REFERENCES kursus(id),
            judul TEXT NOT NULL, isi TEXT NOT NULL, urutan INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS progres_materi(
            pengguna_id INTEGER NOT NULL, materi_id INTEGER NOT NULL,
            selesai_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY(pengguna_id, materi_id));
        CREATE TABLE IF NOT EXISTS kuis(
            id INTEGER PRIMARY KEY, kursus_id INTEGER NOT NULL REFERENCES kursus(id),
            judul TEXT NOT NULL, deskripsi TEXT NOT NULL, nilai_lulus INTEGER NOT NULL DEFAULT 70);
        CREATE TABLE IF NOT EXISTS soal(
            id INTEGER PRIMARY KEY, kuis_id INTEGER NOT NULL REFERENCES kuis(id),
            pertanyaan TEXT NOT NULL, pilihan_a TEXT NOT NULL, pilihan_b TEXT NOT NULL,
            pilihan_c TEXT NOT NULL, pilihan_d TEXT NOT NULL, jawaban_benar TEXT NOT NULL,
            urutan INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS percobaan_kuis(
            id INTEGER PRIMARY KEY, pengguna_id INTEGER NOT NULL, kuis_id INTEGER NOT NULL,
            nilai INTEGER NOT NULL, lulus INTEGER NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);",
    )
    .expect("migrasi dasar gagal");
    // Kolom baru Milestone 2 (aman untuk DB Milestone 1 yang sudah ada).
    tambah_kolom(&conn, "kursus", "instruktur_id", "INTEGER");
    tambah_kolom(
        &conn,
        "kursus",
        "status",
        "TEXT NOT NULL DEFAULT 'menunggu'",
    );
    tambah_kolom(&conn, "materi", "video_url", "TEXT");
    tambah_kolom(
        &conn,
        "materi",
        "status",
        "TEXT NOT NULL DEFAULT 'menunggu'",
    );
    tambah_kolom(&conn, "kuis", "durasi_menit", "INTEGER NOT NULL DEFAULT 10");
    tambah_kolom(&conn, "soal", "jenis", "TEXT NOT NULL DEFAULT 'pg'");
    tambah_kolom(&conn, "soal", "poin", "INTEGER NOT NULL DEFAULT 10");
    tambah_kolom(&conn, "sesi", "csrf", "TEXT");
    tambah_kolom(
        &conn,
        "percobaan_kuis",
        "status",
        "TEXT NOT NULL DEFAULT 'selesai'",
    );
    tambah_kolom(
        &conn,
        "percobaan_kuis",
        "poin_pg",
        "REAL NOT NULL DEFAULT 0",
    );
    tambah_kolom(
        &conn,
        "percobaan_kuis",
        "total_poin",
        "INTEGER NOT NULL DEFAULT 0",
    );
    // Kolom baru Milestone 3 (aman untuk DB Milestone 2 yang sudah ada;
    // pengguna lama berstatus 'aktif' lewat DEFAULT).
    tambah_kolom(&conn, "pengguna", "status", "TEXT NOT NULL DEFAULT 'aktif'");
    tambah_kolom(&conn, "pengguna", "bio", "TEXT NOT NULL DEFAULT ''");
    tambah_kolom(&conn, "pengguna", "kota", "TEXT NOT NULL DEFAULT ''");
    // Kolom Milestone 4: avatar profil (daftar putih divalidasi di
    // aplikasi) + kedaluwarsa sesi. Pengguna/sesi lama mendapat nilai
    // bawaan yang aman lewat DEFAULT/backfill di bawah.
    tambah_kolom(
        &conn,
        "pengguna",
        "avatar_pakaian",
        "TEXT NOT NULL DEFAULT 'hijau'",
    );
    tambah_kolom(
        &conn,
        "pengguna",
        "avatar_aksesori",
        "TEXT NOT NULL DEFAULT 'tidak-ada'",
    );
    tambah_kolom(
        &conn,
        "pengguna",
        "avatar_topi",
        "TEXT NOT NULL DEFAULT 'tidak-ada'",
    );
    tambah_kolom(&conn, "sesi", "dibuat_epoch", "INTEGER");
    tambah_kolom(&conn, "sesi", "kedaluwarsa_epoch", "INTEGER");
    // Backfill sesi lama: dibuat_epoch dari dibuat_pada (UTC), lalu
    // kedaluwarsa = dibuat + umur maksimum konfigurasi. Sesi yang
    // sudah lewat umur akan ditolak+dihapus saat dipakai.
    conn.execute(
        "UPDATE sesi SET dibuat_epoch=COALESCE(dibuat_epoch,
            CAST(strftime('%s', dibuat_pada) AS INTEGER), ?1)
         WHERE dibuat_epoch IS NULL",
        params![epoch_sekarang()],
    )
    .ok();
    conn.execute(
        "UPDATE sesi SET kedaluwarsa_epoch=dibuat_epoch + ?1
         WHERE kedaluwarsa_epoch IS NULL",
        params![config.sesi_maks_detik],
    )
    .ok();
    for (kolom, definisi) in [
        ("pdf_nama", "TEXT"),
        ("pdf_asli", "TEXT"),
        ("pdf_mime", "TEXT"),
        ("pdf_ukuran", "INTEGER"),
        ("video_nama", "TEXT"),
        ("video_asli", "TEXT"),
        ("video_mime", "TEXT"),
        ("video_ukuran", "INTEGER"),
    ] {
        tambah_kolom(&conn, "materi", kolom, definisi);
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS jadwal(
            id INTEGER PRIMARY KEY,
            pengguna_id INTEGER NOT NULL REFERENCES pengguna(id),
            judul TEXT NOT NULL, tanggal TEXT NOT NULL,
            jam_mulai TEXT NOT NULL, jam_selesai TEXT NOT NULL,
            catatan TEXT NOT NULL DEFAULT '',
            kursus_id INTEGER REFERENCES kursus(id));
        CREATE TABLE IF NOT EXISTS faq(
            id INTEGER PRIMARY KEY, pertanyaan TEXT NOT NULL UNIQUE,
            jawaban TEXT NOT NULL, kata_kunci TEXT NOT NULL DEFAULT '',
            urutan INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE IF NOT EXISTS riwayat_chat(
            id INTEGER PRIMARY KEY, pengguna_id INTEGER NOT NULL,
            peran TEXT NOT NULL, isi TEXT NOT NULL,
            sumber TEXT NOT NULL DEFAULT '',
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE IF NOT EXISTS ringkasan_ekonomi(
            pengguna_id INTEGER PRIMARY KEY,
            koin INTEGER NOT NULL, nilai_usaha INTEGER NOT NULL,
            misi_harian_selesai INTEGER NOT NULL,
            diperbarui_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE IF NOT EXISTS event_ekonomi(
            pengguna_id INTEGER NOT NULL, event_id TEXT NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY(pengguna_id, event_id));",
    )
    .expect("migrasi tabel Milestone 3 gagal");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS jawaban_essay(
            id INTEGER PRIMARY KEY,
            percobaan_id INTEGER NOT NULL REFERENCES percobaan_kuis(id),
            soal_id INTEGER NOT NULL REFERENCES soal(id),
            pengguna_id INTEGER NOT NULL,
            jawaban TEXT NOT NULL DEFAULT '',
            nilai INTEGER, umpan_balik TEXT NOT NULL DEFAULT '',
            dinilai_pada TEXT);
        CREATE TABLE IF NOT EXISTS sertifikat(
            id INTEGER PRIMARY KEY, pengguna_id INTEGER NOT NULL, kursus_id INTEGER NOT NULL,
            kode TEXT NOT NULL UNIQUE,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(pengguna_id, kursus_id));
        CREATE TABLE IF NOT EXISTS misi(
            id INTEGER PRIMARY KEY, slug TEXT NOT NULL UNIQUE, judul TEXT NOT NULL,
            instruksi TEXT NOT NULL, ruangan TEXT NOT NULL, hadiah INTEGER NOT NULL,
            materi_id INTEGER REFERENCES materi(id));
        CREATE TABLE IF NOT EXISTS progres_game(
            id INTEGER PRIMARY KEY, pengguna_id INTEGER NOT NULL,
            misi_id INTEGER NOT NULL REFERENCES misi(id),
            event_id TEXT NOT NULL, hadiah INTEGER NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(pengguna_id, event_id), UNIQUE(pengguna_id, misi_id));
        CREATE TABLE IF NOT EXISTS mulai_kuis(
            pengguna_id INTEGER NOT NULL, kuis_id INTEGER NOT NULL,
            mulai_epoch INTEGER NOT NULL,
            PRIMARY KEY(pengguna_id, kuis_id));
        CREATE TABLE IF NOT EXISTS forum_post(
            id INTEGER PRIMARY KEY, kursus_id INTEGER NOT NULL REFERENCES kursus(id),
            pengguna_id INTEGER NOT NULL, isi TEXT NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE IF NOT EXISTS notifikasi(
            id INTEGER PRIMARY KEY, pengguna_id INTEGER NOT NULL,
            judul TEXT NOT NULL, isi TEXT NOT NULL,
            dibaca INTEGER NOT NULL DEFAULT 0,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);",
    )
    .expect("migrasi tabel Milestone 2 gagal");
    // Unifikasi LMS x Entrepreneur World (v0.14.0): inventaris game
    // (5 slot barang dagangan) ikut tersimpan di SATU database yang
    // sama dengan akun/materi/kuis/sertifikat/misi/koin/badge/peringkat.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS inventaris(
            pengguna_id INTEGER PRIMARY KEY,
            inv0 INTEGER NOT NULL DEFAULT 0,
            inv1 INTEGER NOT NULL DEFAULT 0,
            inv2 INTEGER NOT NULL DEFAULT 0,
            inv3 INTEGER NOT NULL DEFAULT 0,
            inv4 INTEGER NOT NULL DEFAULT 0,
            diperbarui_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);",
    )
    .expect("migrasi inventaris unifikasi gagal");
    metaverse::inisialisasi(&conn);
    seed(&conn, config);
    conn
}

fn hash_kata_sandi(kata_sandi: &str) -> String {
    let acak = uuid::Uuid::new_v4().as_bytes().to_owned();
    let salt = SaltString::encode_b64(&acak).expect("salt valid");
    Argon2::default()
        .hash_password(kata_sandi.as_bytes(), &salt)
        .expect("hash kata sandi")
        .to_string()
}

fn ada_baris(conn: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> bool {
    conn.query_row(sql, p, |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// Buat admin awal dari LMS_ADMIN_EMAIL/LMS_ADMIN_PASSWORD/
/// LMS_ADMIN_NAME bila email belum terdaftar. Bila sudah ada, tidak
/// mengubah apa pun (ganti kata sandi lewat halaman Profil setelah
/// masuk; lihat deploy/DEPLOY.md). Tidak mencatat kata sandi ke log.
fn seed_admin_awal(conn: &Connection, config: &Konfigurasi) {
    let Some((nama, email, sandi)) = &config.admin_awal else {
        if config.produksi {
            eprintln!(
                "level=warn event=admin_awal_belum_diatur pesan=atur_LMS_ADMIN_EMAIL_dan_LMS_ADMIN_PASSWORD"
            );
        }
        return;
    };
    if ada_baris(
        conn,
        "SELECT 1 FROM pengguna WHERE email=?1",
        &[email as &dyn rusqlite::ToSql],
    ) {
        eprintln!("level=info event=admin_awal_sudah_ada");
        return;
    }
    match conn.execute(
        "INSERT INTO pengguna(nama,email,kata_sandi_hash,role,status)
         VALUES(?1,?2,?3,'admin','aktif')",
        params![nama, email, hash_kata_sandi(sandi)],
    ) {
        Ok(_) => eprintln!("level=info event=admin_awal_dibuat"),
        Err(_) => eprintln!("level=warn event=admin_awal_gagal_dibuat"),
    }
}

fn seed(conn: &Connection, config: &Konfigurasi) {
    // Admin awal dari env dibuat lebih dulu (idempoten: hanya bila
    // email belum terdaftar; kata sandi tidak pernah ditimpa diam-diam).
    seed_admin_awal(conn, config);
    let jumlah: i64 = conn
        .query_row("SELECT COUNT(*) FROM pengguna", [], |r| r.get(0))
        .unwrap_or(0);
    // Seed demo (akun+kursus contoh) HANYA bila diizinkan konfigurasi:
    // non-produksi, atau LMS_SEED_DEMO=1 eksplisit. Di produksi tanpa
    // izin eksplisit tidak ada akun demo berkatasandi dikenal.
    if config.seed_demo && jumlah == 0 {
        // Akun demo meniru seed zip handover (hanya untuk lokal/demo).
        for (nama, email, sandi, role) in [
            (
                "Admin Samarinda",
                "admin@mulaiusaha.id",
                "admin123",
                "admin",
            ),
            (
                "Rina Wulandari",
                "instruktur@mulaiusaha.id",
                "instruktur123",
                "instruktur",
            ),
            ("Budi Santoso", "siswa@mulaiusaha.id", "siswa123", "siswa"),
        ] {
            conn.execute(
                "INSERT INTO pengguna(nama,email,kata_sandi_hash,role) VALUES(?1,?2,?3,?4)",
                params![nama, email, hash_kata_sandi(sandi), role],
            )
            .expect("seed pengguna");
        }
        conn.execute(
            "INSERT INTO kursus(id,judul,slug,deskripsi,kategori) VALUES(1,?1,?2,?3,?4)",
            params![
                "Mulai Usaha dari Nol di Samarinda",
                "mulai-usaha-dari-nol-di-samarinda",
                "Kursus dasar wirausaha untuk pemula di Samarinda: menemukan ide usaha, menghitung modal, mengurus izin sederhana, dan memulai penjualan pertama.",
                "Wirausaha"
            ],
        )
        .expect("seed kursus");
        for (judul, isi, urutan) in [
            (
                "Menemukan Ide Usaha di Sekitar Samarinda",
                "Ide usaha yang baik berangkat dari masalah sehari-hari di sekitar kita. Amati kebutuhan warga di lingkunganmu: antrean panjang di warung kopi, sulitnya mencari jasa servis, atau jajanan khas yang belum dijual secara daring. Catat 10 masalah, lalu pilih 3 yang paling sering terjadi dan bisa kamu selesaikan dengan keahlian atau modal yang kamu punya.",
                1,
            ),
            (
                "Menghitung Modal Awal Secara Sederhana",
                "Pisahkan modal menjadi tiga bagian: (1) modal peralatan yang dipakai berulang, (2) modal bahan untuk produksi pertama, dan (3) dana cadangan operasional satu bulan. Jumlahkan ketiganya, lalu tambahkan 10 persen untuk biaya tak terduga. Dengan cara ini kamu tahu angka pasti yang dibutuhkan sebelum mulai, bukan sekadar perkiraan.",
                2,
            ),
        ] {
            conn.execute(
                "INSERT INTO materi(kursus_id,judul,isi,urutan) VALUES(1,?1,?2,?3)",
                params![judul, isi, urutan],
            )
            .expect("seed materi");
        }
        conn.execute(
            "INSERT INTO kuis(id,kursus_id,judul,deskripsi,nilai_lulus) VALUES(1,1,?1,?2,70)",
            params![
                "Kuis Dasar: Ide dan Modal Usaha",
                "Uji pemahaman materi ide usaha dan modal awal."
            ],
        )
        .expect("seed kuis");
        for (tanya, a, b, c, d, benar, urutan) in [
            (
                "Dari mana sumber ide usaha yang paling baik untuk pemula?",
                "Meniru usaha yang sedang viral di kota lain",
                "Masalah sehari-hari yang sering terjadi di sekitar kita",
                "Usaha dengan modal paling besar",
                "Saran dari orang yang belum pernah berusaha",
                "B",
                1,
            ),
            (
                "Berikut ini yang BUKAN termasuk tiga bagian modal awal adalah...",
                "Modal peralatan",
                "Modal bahan produksi pertama",
                "Dana cadangan operasional satu bulan",
                "Biaya liburan setelah usaha berjalan",
                "D",
                2,
            ),
            (
                "Berapa persen tambahan yang disarankan untuk biaya tak terduga saat menghitung modal?",
                "1 persen",
                "5 persen",
                "10 persen",
                "50 persen",
                "C",
                3,
            ),
        ] {
            conn.execute(
                "INSERT INTO soal(kuis_id,pertanyaan,pilihan_a,pilihan_b,pilihan_c,pilihan_d,jawaban_benar,urutan)
                 VALUES(1,?1,?2,?3,?4,?5,?6,?7)",
                params![tanya, a, b, c, d, benar, urutan],
            )
            .expect("seed soal");
        }
    }
    // --- Seed idempoten demo Milestone 2 (aman dijalankan berulang,
    // hanya mode demo: jangan sentuh pengguna asli ber-id 2/3 di
    // produksi) ---
    if config.seed_demo
        && ada_baris(conn, "SELECT 1 FROM kursus WHERE id=1", &[])
        && ada_baris(conn, "SELECT 1 FROM pengguna WHERE id=2", &[])
    {
        conn.execute(
            "UPDATE kursus SET instruktur_id=2, status='terbit' WHERE id=1",
            [],
        )
        .ok();
        conn.execute(
            "UPDATE materi SET status='terbit' WHERE kursus_id=1 AND id IN (1,2)",
            [],
        )
        .ok();
    }
    if config.seed_demo
        && ada_baris(conn, "SELECT 1 FROM pengguna WHERE id=3", &[])
        && ada_baris(conn, "SELECT 1 FROM kursus WHERE id=1", &[])
    {
        conn.execute("INSERT OR IGNORE INTO pendaftaran VALUES(3,1)", [])
            .ok();
        if !ada_baris(
            conn,
            "SELECT 1 FROM notifikasi WHERE pengguna_id=3 AND judul='Selamat datang di Mulai Usaha Samarinda'",
            &[],
        ) {
            conn.execute(
                "INSERT INTO notifikasi(pengguna_id,judul,isi) VALUES(3,?1,?2)",
                params![
                    "Selamat datang di Mulai Usaha Samarinda",
                    "Kamu terdaftar di kursus Mulai Usaha dari Nol di Samarinda. Selesaikan materi, praktik misi di Entrepreneur World, lalu kerjakan kuis resmi untuk meraih sertifikat."
                ],
            )
            .ok();
        }
    }
    // Satu soal esai di kuis demo 1.
    if config.seed_demo
        && ada_baris(conn, "SELECT 1 FROM kuis WHERE id=1", &[])
        && !ada_baris(
            conn,
            "SELECT 1 FROM soal WHERE kuis_id=1 AND jenis='essay'",
            &[],
        )
    {
        conn.execute(
            "INSERT INTO soal(kuis_id,pertanyaan,pilihan_a,pilihan_b,pilihan_c,pilihan_d,jawaban_benar,urutan,jenis,poin)
             VALUES(1,?1,'','','','','',4,'essay',20)",
            params!["Ceritakan satu ide usaha yang bisa kamu mulai di Samarinda: masalah apa yang kamu selesaikan, siapa pelanggan pertamamu, dan berapa perkiraan modal awalnya? Jelaskan dengan singkat dan konkret."],
        )
        .ok();
    }
    // Tiga misi praktik Entrepreneur World (konten produk, selalu
    // di-seed idempoten; materi_id hanya bila materi demo ada).
    for (slug, judul, instruksi, ruangan, hadiah, materi_id) in [
        (
            "ide-usaha",
            "Misi Ide Usaha",
            "Masuk Galeri Usaha (Business Gallery) di Entrepreneur World, amati tiga etalase usaha khas Samarinda (kuliner, jasa, dan kerajinan), lalu pilih satu ide yang paling cocok dengan modal dan keahlianmu. Selesaikan misi di dalam game untuk mendapat lencana.",
            "Business Gallery",
            25_i64,
            Some(1_i64),
        ),
        (
            "modal-awal",
            "Misi Modal Awal",
            "Kunjungi Kios Modal, hitung kebutuhan modal peralatan, bahan, dan cadangan operasional untuk ide usahamu di Samarinda, lalu konfirmasi rencana modalmu di dalam game.",
            "Kios Modal",
            30,
            Some(2),
        ),
        (
            "tantangan-usaha",
            "Tantangan Usaha Samarinda",
            "Masuk Arena Tantangan (Challenge Arena) dan selesaikan tantangan keputusan usaha: hadapi pelanggan pertama, atur harga, dan jaga kas tetap sehat selama simulasi berjalan.",
            "Challenge Arena",
            40,
            None,
        ),
    ] {
        let materi_valid = materi_id.filter(|id| {
            ada_baris(conn, "SELECT 1 FROM materi WHERE id=?1", &[id as &dyn rusqlite::ToSql])
        });
        conn.execute(
            "INSERT OR IGNORE INTO misi(slug,judul,instruksi,ruangan,hadiah,materi_id)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![slug, judul, instruksi, ruangan, hadiah, materi_valid],
        )
        .ok();
    }
    seed_faq(conn);
}

/// FAQ Samarinda untuk Asisten Usaha (chatbot lokal). Idempoten:
/// pertanyaan unik, aman dijalankan berulang.
fn seed_faq(conn: &Connection) {
    let daftar: &[(&str, &str, &str)] = &[
        (
            "Bagaimana cara membuat NIB untuk usaha kecil di Samarinda?",
            "NIB (Nomor Induk Berusaha) dibuat gratis lewat sistem OSS (oss.go.id) dengan akun dan data KTP/NPWP. Untuk usaha mikro-kecil, NIB sekaligus menjadi perizinan dasar. Siapkan nama usaha, alamat di Samarinda, dan kode KBLI yang sesuai bidang usahamu. Bila kesulitan, datang ke DPMPTSP Kota Samarinda atau Mal Pelayanan Publik dengan membawa KTP dan KK.",
            "nib izin perizinan oss legalitas usaha daftar",
        ),
        (
            "Berapa modal awal untuk mulai usaha kuliner kecil?",
            "Hitung tiga bagian: peralatan (gerobak/etalase, kompor, wadah), bahan produksi pertama, dan cadangan operasional satu bulan, lalu tambah 10 persen biaya tak terduga. Usaha kuliner rumahan di Samarinda sering bisa mulai dari kisaran Rp2-10 juta bila memakai peralatan yang sudah ada; sewa lapak strategis tentu lebih besar. Materi modal awal di kursus ini memandu hitungannya langkah demi langkah.",
            "modal awal biaya kuliner gerobak lapak uang mulai",
        ),
        (
            "Bagaimana menentukan harga jual dan HPP produk?",
            "HPP = total biaya bahan + kemasan + gas/listrik + upah per unit dibagi jumlah unit yang dihasilkan. Harga jual umum: HPP dibagi (1 - margin yang diinginkan), misalnya margin 40 persen berarti harga = HPP / 0,6. Bandingkan juga dengan harga pesaing di sekitar Samarinda agar tetap masuk akal bagi pelanggan.",
            "harga jual hpp margin untung laba biaya produksi",
        ),
        (
            "Bagaimana promosi usaha baru agar dikenal warga Samarinda?",
            "Mulai dari lingkaran terdekat: status WhatsApp, grup RT/warga, dan titip brosur di warung sekitar. Buat akun Instagram/TikTok usaha, posting proses produksi dan testimoni pelanggan pertama. Beri promo pembukaan terbatas, misalnya gratis ongkir radius dekat atau beli dua gratis satu, lalu catat saluran mana yang paling banyak membawa pembeli.",
            "promosi pemasaran marketing iklan instagram tiktok whatsapp pelanggan",
        ),
        (
            "Di mana lokasi usaha yang ramai di Samarinda?",
            "Titik ramai antara lain sekitar Pasar Segiri dan Pasar Pagi, kawasan kampus (Unmul, UINSI, Polnes), Jalan Ahmad Yani, Jalan M. Yamin, dan area perumahan padat seperti Samarinda Seberang dan Sungai Kunjang. Amati jam ramai, arus pejalan kaki, dan pesaing sejenis sebelum menyewa; coba dulu lapak harian atau titip jual sebelum kontrak panjang.",
            "lokasi tempat lapak sewa pasar segiri ramai strategis",
        ),
        (
            "Apa izin untuk produk makanan rumahan seperti PIRT dan halal?",
            "Produk pangan olahan rumahan umumnya mengurus SPP-IRT (dulu PIRT) lewat OSS/Dinas Kesehatan, dan sertifikat halal lewat BPJPH (program self-declare untuk usaha mikro-kecil). Siapkan NIB, label produk dengan komposisi dan tanggal kedaluwarsa, serta jaga kebersihan produksi. Aturan rinci bisa berubah, cek kanal resmi Dinkes Samarinda dan halal.go.id.",
            "pirt halal makanan pangan izin bpom label kemasan",
        ),
        (
            "Bagaimana pajak untuk UMKM?",
            "UMKM orang pribadi dengan omzet sampai Rp500 juta per tahun tidak dikenai PPh final 0,5 persen (PP 55/2022); di atas itu tarif final 0,5 persen dari omzet untuk jangka waktu tertentu. Tetap catat omzet harian dan laporkan SPT tahunan. Ini informasi umum, bukan nasihat pajak; untuk kasusmu konsultasikan ke KPP Pratama Samarinda atau konsultan pajak.",
            "pajak umkm pph npwp spt omzet",
        ),
        (
            "Bagaimana mendapat pinjaman modal usaha seperti KUR?",
            "KUR (Kredit Usaha Rakyat) tersedia di bank penyalur seperti BRI, BNI, Mandiri, dan Bankaltimtara dengan bunga bersubsidi. Syarat umum: usaha berjalan minimal 6 bulan, punya NIB/izin usaha, KTP, KK, dan catatan penjualan sederhana. Rapikan pembukuan dulu agar pengajuan meyakinkan; hindari pinjaman daring ilegal berbunga tinggi.",
            "kur pinjaman kredit bank modal bankaltimtara utang",
        ),
        (
            "Bagaimana mencatat keuangan usaha sederhana?",
            "Pisahkan uang usaha dan uang pribadi, misalnya dompet/rekening khusus. Catat setiap pemasukan dan pengeluaran harian di buku atau spreadsheet: tanggal, keterangan, masuk, keluar, saldo. Setiap akhir pekan hitung laba kasar dan stok tersisa. Catatan rapi membantu menentukan harga, mengajukan KUR, dan tahu usaha benar-benar untung.",
            "keuangan pembukuan catatan kas laba rugi akuntansi uang",
        ),
        (
            "Bagaimana jualan daring lewat lokapasar (marketplace) dan ojek daring?",
            "Daftarkan produk di lokapasar (Shopee/Tokopedia) dan aplikasi pesan-antar (GoFood/GrabFood/ShopeeFood) yang aktif di Samarinda. Foto produk terang dan jujur, tulis deskripsi dan berat dengan benar, balas chat cepat, dan kemas rapi agar tidak rusak. Perhitungkan komisi platform ke dalam harga jual.",
            "online marketplace shopee tokopedia gofood grabfood jualan digital",
        ),
    ];
    for (i, (pertanyaan, jawaban, kata_kunci)) in daftar.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO faq(pertanyaan,jawaban,kata_kunci,urutan) VALUES(?1,?2,?3,?4)",
            params![pertanyaan, jawaban, kata_kunci, i as i64 + 1],
        )
        .ok();
    }
}

// ---------- helper validasi & format ----------

fn epoch_sekarang() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn slugify(teks: &str) -> String {
    let mut hasil = String::new();
    let mut strip_terakhir = true; // hindari strip di awal
    for c in teks.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            hasil.push(c);
            strip_terakhir = false;
        } else if !strip_terakhir {
            hasil.push('-');
            strip_terakhir = true;
        }
    }
    let hasil = hasil.trim_end_matches('-').to_string();
    let hasil: String = hasil.chars().take(80).collect();
    let hasil = hasil.trim_end_matches('-').to_string();
    if hasil.is_empty() {
        "kursus".to_string()
    } else {
        hasil
    }
}

fn slug_unik(conn: &Connection, dasar: &str) -> String {
    let mut kandidat = dasar.to_string();
    let mut n = 2;
    while ada_baris(
        conn,
        "SELECT 1 FROM kursus WHERE slug=?1",
        &[&kandidat as &dyn rusqlite::ToSql],
    ) {
        kandidat = format!("{dasar}-{n}");
        n += 1;
    }
    kandidat
}

/// Terima hanya URL YouTube tertentu; kembalikan URL embed youtube-nocookie.
fn video_embed(url: &str) -> Option<String> {
    let url = url.trim();
    let sisa = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let (host, path) = sisa.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let id_valid = |id: &str| {
        (6..=20).contains(&id.len())
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    let id: String = match host.as_str() {
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            let query = path.strip_prefix("watch?")?;
            query
                .split('&')
                .find_map(|kv| kv.strip_prefix("v="))?
                .to_string()
        }
        "youtu.be" | "www.youtu.be" => path
            .split(['?', '&', '#'])
            .next()?
            .trim_end_matches('/')
            .to_string(),
        "youtube-nocookie.com" | "www.youtube-nocookie.com" => path
            .strip_prefix("embed/")?
            .split(['?', '&', '#', '/'])
            .next()?
            .to_string(),
        _ => return None,
    };
    if id_valid(&id) {
        Some(format!("https://www.youtube-nocookie.com/embed/{id}"))
    } else {
        None
    }
}

/// Input video opsional: kosong -> None, valid -> embed, selain itu Err.
fn validasi_video(input: &str) -> Result<Option<String>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    if input.chars().count() > 300 {
        return Err("URL video terlalu panjang.".into());
    }
    video_embed(input).map(Some).ok_or_else(|| {
        "URL video harus berupa youtube.com/watch, youtu.be, atau embed youtube-nocookie.".into()
    })
}

fn email_valid(email: &str) -> bool {
    let email = email.trim();
    if email.len() > 120 || email.contains(char::is_whitespace) {
        return false;
    }
    let Some((lokal, domain)) = email.split_once('@') else {
        return false;
    };
    !lokal.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn pola_slug_valid(s: &str) -> bool {
    (3..=64).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn pola_event_valid(s: &str) -> bool {
    (8..=128).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

type FormMap = HashMap<String, String>;

fn field<'a>(form: &'a FormMap, kunci: &str) -> &'a str {
    form.get(kunci).map(|s| s.as_str()).unwrap_or("")
}

fn ambil_teks(
    form: &FormMap,
    kunci: &str,
    label: &str,
    min: usize,
    maks: usize,
) -> Result<String, String> {
    let nilai = field(form, kunci).trim().to_string();
    let panjang = nilai.chars().count();
    if panjang < min || panjang > maks {
        return Err(format!(
            "{label} harus {min}–{maks} karakter (sekarang {panjang})."
        ));
    }
    Ok(nilai)
}

fn ambil_angka(
    form: &FormMap,
    kunci: &str,
    label: &str,
    min: i64,
    maks: i64,
) -> Result<i64, String> {
    let mentah = field(form, kunci).trim();
    let nilai: i64 = mentah
        .parse()
        .map_err(|_| format!("{label} harus berupa angka."))?;
    if nilai < min || nilai > maks {
        return Err(format!("{label} harus antara {min} dan {maks}."));
    }
    Ok(nilai)
}

/// Hitung nilai akhir kuis: (nilai 0-100, semua essay sudah dinilai).
fn hitung_nilai(poin_pg: f64, essay: &[(i64, Option<i64>)], total_poin: i64) -> (i64, bool) {
    if total_poin <= 0 {
        return (0, true);
    }
    let mut diperoleh = poin_pg;
    let mut selesai = true;
    for (poin, nilai) in essay {
        match nilai {
            Some(n) => diperoleh += *poin as f64 * (*n as f64) / 100.0,
            None => selesai = false,
        }
    }
    let nilai = (diperoleh / total_poin as f64 * 100.0).round();
    (nilai.clamp(0.0, 100.0) as i64, selesai)
}

// ---------- logika murni Milestone 3 (diuji unit) ----------

const BATAS_PDF: u64 = 20 * 1024 * 1024;
const BATAS_VIDEO: u64 = 100 * 1024 * 1024;

/// Jenis berkas unggahan yang diterima beserta MIME kanonisnya.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum JenisBerkas {
    Pdf,
    Mp4,
    Webm,
}

impl JenisBerkas {
    fn ekstensi(&self) -> &'static str {
        match self {
            JenisBerkas::Pdf => "pdf",
            JenisBerkas::Mp4 => "mp4",
            JenisBerkas::Webm => "webm",
        }
    }
    fn mime(&self) -> &'static str {
        match self {
            JenisBerkas::Pdf => "application/pdf",
            JenisBerkas::Mp4 => "video/mp4",
            JenisBerkas::Webm => "video/webm",
        }
    }
    fn batas(&self) -> u64 {
        match self {
            JenisBerkas::Pdf => BATAS_PDF,
            _ => BATAS_VIDEO,
        }
    }
}

/// Validasi berkas unggahan: ekstensi + MIME deklarasi + magic bytes +
/// batas ukuran harus konsisten. `slot` = "pdf" atau "video".
fn validasi_berkas(
    slot: &str,
    nama_file: &str,
    mime_deklarasi: Option<&str>,
    isi: &[u8],
) -> Result<JenisBerkas, String> {
    let ekstensi = nama_file
        .rsplit('.')
        .next()
        .filter(|e| e.len() < nama_file.len())
        .unwrap_or("")
        .to_ascii_lowercase();
    let jenis = match (slot, ekstensi.as_str()) {
        ("pdf", "pdf") => JenisBerkas::Pdf,
        ("video", "mp4") => JenisBerkas::Mp4,
        ("video", "webm") => JenisBerkas::Webm,
        ("pdf", _) => return Err("Berkas PDF harus berekstensi .pdf.".into()),
        _ => return Err("Video lokal harus berekstensi .mp4 atau .webm.".into()),
    };
    let mime = mime_deklarasi.unwrap_or("").trim().to_ascii_lowercase();
    let mime = mime.split(';').next().unwrap_or("").trim();
    if mime != jenis.mime() {
        return Err(format!(
            "Tipe berkas {} tidak cocok (MIME {}), harus {}.",
            nama_file,
            if mime.is_empty() { "kosong" } else { mime },
            jenis.mime()
        ));
    }
    if isi.is_empty() {
        return Err("Berkas kosong.".into());
    }
    if isi.len() as u64 > jenis.batas() {
        return Err(format!(
            "Berkas terlalu besar: maksimal {} MB.",
            jenis.batas() / (1024 * 1024)
        ));
    }
    let magic_ok = match jenis {
        JenisBerkas::Pdf => isi.starts_with(b"%PDF-"),
        // MP4: kotak ftyp pada byte 4..8.
        JenisBerkas::Mp4 => isi.len() >= 12 && &isi[4..8] == b"ftyp",
        // WebM/Matroska: header EBML 1A 45 DF A3.
        JenisBerkas::Webm => isi.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
    };
    if !magic_ok {
        return Err(
            "Isi berkas tidak cocok dengan ekstensinya (magic bytes tidak dikenal).".into(),
        );
    }
    Ok(jenis)
}

/// Parse header Range satu rentang: `bytes=a-b`, `bytes=a-`, `bytes=-n`.
/// Ok(None) = tanpa header; Ok(Some((awal,akhir))) inklusif dan sudah
/// di-clamp ke ukuran berkas; Err(()) = tidak valid/tidak terpenuhi (416).
fn parse_range(header: Option<&str>, ukuran: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(nilai) = header else {
        return Ok(None);
    };
    if ukuran == 0 {
        return Err(());
    }
    let rentang = nilai.trim().strip_prefix("bytes=").ok_or(())?.trim();
    if rentang.contains(',') {
        // Multi-range tidak didukung server ini.
        return Err(());
    }
    let (awal_s, akhir_s) = rentang.split_once('-').ok_or(())?;
    let awal_s = awal_s.trim();
    let akhir_s = akhir_s.trim();
    if awal_s.is_empty() {
        // Suffix range: n byte terakhir.
        let n: u64 = akhir_s.parse().map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        let awal = ukuran.saturating_sub(n);
        return Ok(Some((awal, ukuran - 1)));
    }
    let awal: u64 = awal_s.parse().map_err(|_| ())?;
    if awal >= ukuran {
        return Err(());
    }
    let akhir = if akhir_s.is_empty() {
        ukuran - 1
    } else {
        let akhir: u64 = akhir_s.parse().map_err(|_| ())?;
        if akhir < awal {
            return Err(());
        }
        akhir.min(ukuran - 1)
    };
    Ok(Some((awal, akhir)))
}

/// Skor papan peringkat (transparan, ditampilkan rumusnya di halaman):
/// materi selesai x10 + kuis lulus x25 + badge misi x15 + nilai rata-rata.
fn skor_peringkat(materi_selesai: i64, kuis_lulus: i64, badge: i64, nilai_rata2: f64) -> i64 {
    materi_selesai.max(0) * 10
        + kuis_lulus.max(0) * 25
        + badge.max(0) * 15
        + nilai_rata2.clamp(0.0, 100.0).round() as i64
}

/// Token kata bermakna untuk pencarian chatbot (huruf kecil, >=3 huruf,
/// tanpa kata henti Bahasa Indonesia yang umum).
fn token_kata(teks: &str) -> Vec<String> {
    const HENTI: &[&str] = &[
        "yang",
        "dan",
        "atau",
        "untuk",
        "dari",
        "dengan",
        "saya",
        "aku",
        "kamu",
        "apa",
        "bagaimana",
        "gimana",
        "cara",
        "di",
        "ke",
        "ini",
        "itu",
        "ada",
        "bisa",
        "mau",
        "ingin",
        "tolong",
        "jelaskan",
        "tentang",
        "adalah",
        "tidak",
        "juga",
        "akan",
        "sudah",
        "belum",
        "pada",
        "dalam",
        "agar",
        "supaya",
        "kalau",
        "jika",
        "nya",
    ];
    let mut hasil: Vec<String> = Vec::new();
    for kata in teks
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|k| k.chars().count() >= 3 && !HENTI.contains(k))
    {
        if !hasil.iter().any(|h| h == kata) {
            hasil.push(kata.to_string());
        }
    }
    hasil
}

/// Skor kecocokan dokumen untuk chatbot: judul & kata kunci berbobot 3,
/// isi berbobot 1, per token pertanyaan yang muncul.
fn skor_teks(token: &[String], judul: &str, kata_kunci: &str, isi: &str) -> i64 {
    let judul = judul.to_lowercase();
    let kata_kunci = kata_kunci.to_lowercase();
    let isi = isi.to_lowercase();
    let mut skor = 0;
    for t in token {
        if judul.contains(t.as_str()) {
            skor += 3;
        }
        if kata_kunci.contains(t.as_str()) {
            skor += 3;
        }
        if isi.contains(t.as_str()) {
            skor += 1;
        }
    }
    skor
}

// ----- tanggal & jam jadwal (tanpa crate kalender) -----

fn kabisat(tahun: i64) -> bool {
    (tahun % 4 == 0 && tahun % 100 != 0) || tahun % 400 == 0
}

fn hari_dalam_bulan(tahun: i64, bulan: u32) -> u32 {
    match bulan {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if kabisat(tahun) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Hari sejak 1970-01-01 (algoritma civil Howard Hinnant).
fn hari_dari_tanggal(tahun: i64, bulan: u32, hari: u32) -> i64 {
    let y = if bulan <= 2 { tahun - 1 } else { tahun };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if bulan > 2 { bulan - 3 } else { bulan + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + hari as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn tanggal_dari_hari(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let hari = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let bulan = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if bulan <= 2 { y + 1 } else { y }, bulan, hari)
}

/// Validasi tanggal `YYYY-MM-DD` (tahun wajar 2020-2100).
fn tanggal_valid(teks: &str) -> Option<(i64, u32, u32)> {
    let mut bagian = teks.split('-');
    let tahun: i64 = bagian.next()?.parse().ok()?;
    let bulan: u32 = bagian.next()?.parse().ok()?;
    let hari: u32 = bagian.next()?.parse().ok()?;
    if bagian.next().is_some()
        || !(2020..=2100).contains(&tahun)
        || !(1..=12).contains(&bulan)
        || hari == 0
        || hari > hari_dalam_bulan(tahun, bulan)
        || teks.len() != 10
    {
        return None;
    }
    Some((tahun, bulan, hari))
}

/// Validasi jam `HH:MM` -> menit sejak tengah malam.
fn jam_valid(teks: &str) -> Option<i64> {
    let (j, m) = teks.split_once(':')?;
    if j.len() != 2 || m.len() != 2 {
        return None;
    }
    let jam: i64 = j.parse().ok()?;
    let menit: i64 = m.parse().ok()?;
    if (0..=23).contains(&jam) && (0..=59).contains(&menit) {
        Some(jam * 60 + menit)
    } else {
        None
    }
}

fn format_tanggal(tahun: i64, bulan: u32, hari: u32) -> String {
    format!("{tahun:04}-{bulan:02}-{hari:02}")
}

// ----- format tampilan Indonesia (lokalisasi) -----

/// Angka bulat ala Indonesia: pemisah ribuan titik (1.234.567).
fn format_angka_id(nilai: i64) -> String {
    let negatif = nilai < 0;
    let digit = nilai.unsigned_abs().to_string();
    let mut hasil = String::new();
    for (i, c) in digit.chars().enumerate() {
        if i > 0 && (digit.len() - i).is_multiple_of(3) {
            hasil.push('.');
        }
        hasil.push(c);
    }
    if negatif {
        format!("-{hasil}")
    } else {
        hasil
    }
}

/// Angka desimal ala Indonesia: koma sebagai pemisah desimal.
fn format_desimal_id(nilai: f64, desimal: usize) -> String {
    format!("{nilai:.desimal$}").replace('.', ",")
}

/// Ukuran berkas: B/KB/MB dengan koma desimal (mis. 1,5 MB).
fn format_ukuran_id(byte: i64) -> String {
    if byte < 1024 {
        format!("{byte} B")
    } else if byte < 1024 * 1024 {
        format!("{} KB", format_desimal_id(byte as f64 / 1024.0, 1))
    } else {
        format!(
            "{} MB",
            format_desimal_id(byte as f64 / (1024.0 * 1024.0), 1)
        )
    }
}

/// Nama ruangan game dalam Bahasa Indonesia (nama Inggris tetap
/// dikenal game; tampilan LMS memakai padanan Indonesia).
fn nama_ruangan_id(ruangan: &str) -> String {
    match ruangan {
        "Business Gallery" => "Galeri Usaha".to_string(),
        "Challenge Arena" => "Arena Tantangan".to_string(),
        "Learning Room" => "Ruang Belajar".to_string(),
        "AI Mentor Room" => "Ruang Mentor".to_string(),
        lain => lain.to_string(),
    }
}

/// `YYYY-MM-DD` -> `18 Desember 2026`. Nilai tak dikenal dikembalikan
/// apa adanya (data lama tidak hilang dari tampilan).
fn format_tanggal_id(teks: &str) -> String {
    match tanggal_valid(&teks[..teks.len().min(10)]) {
        Some((tahun, bulan, hari)) if teks.len() >= 10 => {
            format!("{hari} {} {tahun}", NAMA_BULAN[(bulan - 1) as usize])
        }
        _ => teks.to_string(),
    }
}

/// Cap waktu DB `YYYY-MM-DD HH:MM` (CURRENT_TIMESTAMP = UTC) ->
/// `18 Desember 2026 pukul 19.30 WITA` (Samarinda, UTC+8). Tanggal
/// saja diformat tanpa konversi zona.
fn format_waktu_id(teks: &str) -> String {
    let bersih = teks.trim();
    if bersih.len() < 16 {
        return format_tanggal_id(bersih);
    }
    let Some((tahun, bulan, hari)) = tanggal_valid(&bersih[..10]) else {
        return teks.to_string();
    };
    let Some(menit_utc) = jam_valid(&bersih[11..16]) else {
        return format_tanggal_id(bersih);
    };
    let total_menit = hari_dari_tanggal(tahun, bulan, hari) * 1440 + menit_utc + 8 * 60;
    let (t2, b2, h2) = tanggal_dari_hari(total_menit.div_euclid(1440));
    let menit_wita = total_menit.rem_euclid(1440);
    format!(
        "{} pukul {:02}.{:02} WITA",
        format_tanggal_id(&format_tanggal(t2, b2, h2)),
        menit_wita / 60,
        menit_wita % 60
    )
}

/// Hari ini di Samarinda (WITA, UTC+8) sebagai (tahun, bulan, hari).
fn hari_ini_wita() -> (i64, u32, u32) {
    let epoch_wita = epoch_sekarang() + 8 * 3600;
    tanggal_dari_hari(epoch_wita.div_euclid(86400))
}

/// Indeks hari dalam minggu: Senin=0 .. Minggu=6.
fn indeks_senin(tahun: i64, bulan: u32, hari: u32) -> i64 {
    // 1970-01-01 adalah Kamis; (hari + 3) mod 7 -> Senin=0.
    (hari_dari_tanggal(tahun, bulan, hari) + 3).rem_euclid(7)
}

fn notifikasi(conn: &Connection, pengguna_id: i64, judul: &str, isi: &str) {
    conn.execute(
        "INSERT INTO notifikasi(pengguna_id,judul,isi) VALUES(?1,?2,?3)",
        params![pengguna_id, judul, isi],
    )
    .ok();
}

// ---------- PDF sertifikat manual (A4 landscape) ----------

fn teks_pdf(teks: &str) -> String {
    teks.chars()
        .map(|c| match c {
            '(' => "\\(".to_string(),
            ')' => "\\)".to_string(),
            '\\' => "\\\\".to_string(),
            c if c.is_ascii() && !c.is_control() => c.to_string(),
            _ => "?".to_string(),
        })
        .collect()
}

fn buat_pdf_sertifikat(nama: &str, kursus: &str, kode: &str, tanggal: &str) -> Vec<u8> {
    // A4 landscape: 842 x 595 pt. Teks dipusatkan kira-kira dari lebar
    // rata-rata Helvetica-Bold (~0,55 x ukuran font per karakter).
    let baris = |teks: &str, ukuran: f64, y: i64, warna: &str| -> String {
        let lebar = teks.chars().count() as f64 * ukuran * 0.55;
        let x = ((842.0 - lebar) / 2.0).max(48.0);
        format!(
            "BT {warna} rg /F1 {ukuran} Tf {x:.0} {y} Td ({}) Tj ET\n",
            teks_pdf(teks)
        )
    };
    let mut isi = String::from(
        "0.06 0.04 0.10 rg 0 0 842 595 re f\n\
         0.36 0.61 0.18 rg 0 555 842 40 re f\n\
         0.96 0.94 0.88 rg 36 36 770 523 re f\n\
         0.96 0.77 0.09 rg 36 36 770 10 re f\n",
    );
    isi.push_str(&baris("SERTIFIKAT KELULUSAN", 30.0, 470, "0.06 0.04 0.10"));
    isi.push_str(&baris(
        "Mulai Usaha dari Nol di Samarinda x Entrepreneur World",
        14.0,
        430,
        "0.33 0.33 0.33",
    ));
    isi.push_str(&baris("Diberikan kepada:", 14.0, 390, "0.33 0.33 0.33"));
    isi.push_str(&baris(nama, 28.0, 345, "0.06 0.04 0.10"));
    isi.push_str(&baris(
        "atas kelulusan kursus:",
        14.0,
        305,
        "0.33 0.33 0.33",
    ));
    isi.push_str(&baris(kursus, 18.0, 268, "0.06 0.04 0.10"));
    isi.push_str(&baris(
        &format!("Kode verifikasi: {kode}"),
        12.0,
        205,
        "0.33 0.33 0.33",
    ));
    isi.push_str(&baris(
        &format!("Tanggal terbit: {tanggal}"),
        12.0,
        180,
        "0.33 0.33 0.33",
    ));
    let objek: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 595] \
         /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>"
            .into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
        format!("<< /Length {} >>\nstream\n{}endstream", isi.len(), isi),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offset = Vec::new();
    for (i, obj) in objek.iter().enumerate() {
        offset.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, obj));
    }
    let xref = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objek.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for o in &offset {
        pdf.push_str(&format!("{o:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objek.len() + 1
    ));
    pdf.into_bytes()
}

fn berkas_dari(
    nama: Option<String>,
    asli: Option<String>,
    mime: Option<String>,
    ukuran: Option<i64>,
) -> Option<Berkas> {
    Some(Berkas {
        nama_simpan: nama?,
        nama_asli: asli.unwrap_or_default(),
        mime: mime.unwrap_or_default(),
        ukuran: ukuran.unwrap_or(0),
    })
}

/// Kolom materi standar (alias m) untuk SELECT ... FROM materi m.
const KOLOM_MATERI: &str = "m.id,m.kursus_id,m.judul,m.isi,m.video_url,m.urutan,m.status,
    m.pdf_nama,m.pdf_asli,m.pdf_mime,m.pdf_ukuran,
    m.video_nama,m.video_asli,m.video_mime,m.video_ukuran";

fn materi_dari_baris(r: &rusqlite::Row, selesai: bool) -> rusqlite::Result<Materi> {
    Ok(Materi {
        id: r.get(0)?,
        kursus_id: r.get(1)?,
        judul: r.get(2)?,
        isi: r.get(3)?,
        video_url: r.get(4)?,
        urutan: r.get(5)?,
        status: r.get(6)?,
        selesai,
        pdf: berkas_dari(r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?),
        video_lokal: berkas_dari(r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?),
    })
}

// ---------- query bersama ----------

fn kursus_dari_baris(r: &rusqlite::Row) -> rusqlite::Result<Kursus> {
    Ok(Kursus {
        id: r.get(0)?,
        judul: r.get(1)?,
        slug: r.get(2)?,
        deskripsi: r.get(3)?,
        kategori: r.get(4)?,
        instruktur_id: r.get(5)?,
        status: r.get(6)?,
    })
}

const KOLOM_KURSUS: &str = "id,judul,slug,deskripsi,kategori,instruktur_id,status";

fn ambil_kursus_id(conn: &Connection, id: i64) -> Option<Kursus> {
    conn.query_row(
        &format!("SELECT {KOLOM_KURSUS} FROM kursus WHERE id=?1"),
        params![id],
        kursus_dari_baris,
    )
    .optional()
    .ok()
    .flatten()
}

fn ambil_kursus_slug(conn: &Connection, slug: &str) -> Option<Kursus> {
    conn.query_row(
        &format!("SELECT {KOLOM_KURSUS} FROM kursus WHERE slug=?1"),
        params![slug],
        kursus_dari_baris,
    )
    .optional()
    .ok()
    .flatten()
}

fn query_kursus(conn: &Connection, hanya_terbit: bool) -> Vec<Kursus> {
    let sql = if hanya_terbit {
        format!("SELECT {KOLOM_KURSUS} FROM kursus WHERE status='terbit' ORDER BY id")
    } else {
        format!("SELECT {KOLOM_KURSUS} FROM kursus ORDER BY id")
    };
    let mut stmt = conn.prepare(&sql).unwrap();
    stmt.query_map([], kursus_dari_baris)
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

fn terdaftar(conn: &Connection, pengguna_id: i64, kursus_id: i64) -> bool {
    ada_baris(
        conn,
        "SELECT 1 FROM pendaftaran WHERE pengguna_id=?1 AND kursus_id=?2",
        &[
            &pengguna_id as &dyn rusqlite::ToSql,
            &kursus_id as &dyn rusqlite::ToSql,
        ],
    )
}

fn boleh_kelola(p: &Pengguna, k: &Kursus) -> bool {
    p.admin() || (p.role == "instruktur" && p.status == "aktif" && k.instruktur_id == Some(p.id))
}

/// Boleh melihat isi materi/kuis/forum: pemilik/admin, atau siswa terdaftar
/// pada kursus terbit.
fn boleh_isi(conn: &Connection, p: &Pengguna, k: &Kursus) -> bool {
    boleh_kelola(p, k) || (k.status == "terbit" && terdaftar(conn, p.id, k.id))
}

fn progres_kursus(conn: &Connection, pengguna_id: i64, kursus_id: i64) -> (i64, i64, Option<i64>) {
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM materi WHERE kursus_id=?1 AND status='terbit'",
            params![kursus_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let selesai: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM progres_materi pm JOIN materi m ON m.id=pm.materi_id
             WHERE pm.pengguna_id=?1 AND m.kursus_id=?2 AND m.status='terbit'",
            params![pengguna_id, kursus_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let nilai: Option<i64> = conn
        .query_row(
            "SELECT MAX(pk.nilai) FROM percobaan_kuis pk JOIN kuis k ON k.id=pk.kuis_id
             WHERE pk.pengguna_id=?1 AND k.kursus_id=?2 AND pk.status='selesai'",
            params![pengguna_id, kursus_id],
            |r| r.get(0),
        )
        .unwrap_or(None);
    (selesai, total, nilai)
}

/// Syarat sertifikat: terdaftar + semua materi terbit selesai + semua kuis
/// kursus pernah lulus (percobaan terbaik berstatus selesai dan lulus).
fn kelayakan_sertifikat(conn: &Connection, pengguna_id: i64, kursus_id: i64) -> (bool, String) {
    if !terdaftar(conn, pengguna_id, kursus_id) {
        return (false, "Kamu belum terdaftar di kursus ini.".into());
    }
    let (selesai, total, _) = progres_kursus(conn, pengguna_id, kursus_id);
    if total == 0 || selesai < total {
        return (
            false,
            format!("Materi terbit yang selesai {selesai} dari {total}. Selesaikan semuanya dulu."),
        );
    }
    let mut stmt = conn
        .prepare("SELECT id,judul FROM kuis WHERE kursus_id=?1")
        .unwrap();
    let kuis: Vec<(i64, String)> = stmt
        .query_map(params![kursus_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .filter_map(|r| r.ok())
        .collect();
    for (kuis_id, judul) in kuis {
        let lulus = ada_baris(
            conn,
            "SELECT 1 FROM percobaan_kuis WHERE pengguna_id=?1 AND kuis_id=?2
             AND status='selesai' AND lulus=1",
            &[
                &pengguna_id as &dyn rusqlite::ToSql,
                &kuis_id as &dyn rusqlite::ToSql,
            ],
        );
        if !lulus {
            return (false, format!("Kuis \"{judul}\" belum lulus."));
        }
    }
    (true, "Semua syarat terpenuhi.".into())
}

// ---------- sesi, CSRF, Origin ----------

fn token_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    cookie.split(';').find_map(|bagian| {
        let (k, v) = bagian.trim().split_once('=')?;
        (k == COOKIE_SESI).then_some(v.to_owned())
    })
}

/// Token dari header `Authorization: Bearer <token>` (klien APK/EXE/
/// shell aplikasi yang tidak memakai cookie browser).
fn token_bearer(headers: &HeaderMap) -> Option<String> {
    let nilai = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = nilai.strip_prefix("Bearer ")?.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

/// Ambil pengguna dari token sesi (dipakai jalur cookie DAN Bearer —
/// SATU tabel sesi, SATU akun untuk website/APK/EXE).
fn pengguna_dari_token(state: &AppState, token: &str) -> Option<Pengguna> {
    let db = state.db.lock().ok()?;
    let hasil = db
        .query_row(
            "SELECT p.id,p.nama,p.email,p.role,s.csrf,p.status,p.bio,p.kota,
                    p.avatar_pakaian,p.avatar_aksesori,p.avatar_topi,
                    s.kedaluwarsa_epoch
             FROM sesi s JOIN pengguna p ON p.id=s.pengguna_id WHERE s.token=?1",
            params![token],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, Option<i64>>(11)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()?;
    let (
        id,
        nama,
        email,
        role,
        csrf,
        status,
        bio,
        kota,
        avatar_pakaian,
        avatar_aksesori,
        avatar_topi,
        kedaluwarsa_epoch,
    ) = hasil;
    // Sesi kedaluwarsa ditolak dan dicabut dari DB.
    if kedaluwarsa_epoch.is_some_and(|batas| batas <= epoch_sekarang()) {
        db.execute("DELETE FROM sesi WHERE token=?1", params![token])
            .ok();
        return None;
    }
    // Nilai avatar DB yang tidak ada di daftar putih jatuh ke bawaan.
    let avatar =
        Avatar::validasi(&avatar_pakaian, &avatar_aksesori, &avatar_topi).unwrap_or_default();
    // Sesi lama (Milestone 1) belum punya CSRF: buat dan simpan sekarang.
    let csrf = match csrf.filter(|c| !c.is_empty()) {
        Some(c) => c,
        None => {
            let baru = uuid::Uuid::new_v4().to_string();
            db.execute(
                "UPDATE sesi SET csrf=?1 WHERE token=?2",
                params![baru, token],
            )
            .ok();
            baru
        }
    };
    Some(Pengguna {
        id,
        nama,
        email,
        role,
        csrf,
        status,
        bio,
        kota,
        avatar,
    })
}

fn pengguna_dari_cookie(state: &AppState, headers: &HeaderMap) -> Option<Pengguna> {
    let token = token_cookie(headers)?;
    pengguna_dari_token(state, &token)
}

/// Autentikasi API lintas-perangkat: `Authorization: Bearer <token>`
/// (APK/EXE/shell, tanpa cookie) ATAU cookie sesi (website). Kedua
/// jalur memakai tabel sesi yang sama — satu akun, satu sesi, satu
/// database. `true` pada hasil kedua = memakai Bearer: penjaga Origin
/// dilonggarkan karena token bukan kredensial rentan CSRF (situs lain
/// tidak bisa membacanya; permintaan lintas-asal wajib membawa token
/// sendiri). Cookie tetap wajib Origin sama seperti sebelumnya.
fn pengguna_dari_auth(state: &AppState, headers: &HeaderMap) -> Option<(Pengguna, bool)> {
    if let Some(token) = token_bearer(headers) {
        return pengguna_dari_token(state, &token).map(|p| (p, true));
    }
    pengguna_dari_cookie(state, headers).map(|p| (p, false))
}

fn csrf_ok(form: &FormMap, p: &Pengguna) -> bool {
    let dikirim = field(form, "_csrf");
    !p.csrf.is_empty()
        && dikirim.len() == p.csrf.len()
        && dikirim
            .bytes()
            .zip(p.csrf.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

fn input_csrf(p: &Pengguna) -> Markup {
    html! { input type="hidden" name="_csrf" value=(p.csrf); }
}

/// POST publik / API: bila Origin atau Referer ada, host-nya harus sama
/// dengan header Host.
fn origin_ok(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    for nama in [header::ORIGIN, header::REFERER] {
        if let Some(nilai) = headers.get(nama).and_then(|v| v.to_str().ok()) {
            let tanpa_skema = nilai
                .strip_prefix("https://")
                .or_else(|| nilai.strip_prefix("http://"))
                .unwrap_or(nilai);
            let host_asal = tanpa_skema.split('/').next().unwrap_or("");
            if host.is_empty() || host_asal != host {
                return false;
            }
            return true;
        }
    }
    true
}

/// Seperti origin_ok tetapi Origin WAJIB ada (API ringkasan ekonomi).
fn origin_wajib_ok(headers: &HeaderMap) -> bool {
    headers.get(header::ORIGIN).is_some() && origin_ok(headers)
}

fn buat_sesi(state: &AppState, pengguna_id: i64) -> String {
    let token = uuid::Uuid::new_v4().to_string();
    let csrf = uuid::Uuid::new_v4().to_string();
    let sekarang = epoch_sekarang();
    let db = state.db.lock().unwrap();
    // Bersihkan sesi kedaluwarsa pengguna ini, lalu tegakkan batas
    // jumlah sesi aktif: sisakan (maks-1) sesi terbaru sebelum sesi
    // baru dibuat, sesi tertua dicabut.
    db.execute(
        "DELETE FROM sesi WHERE pengguna_id=?1
         AND kedaluwarsa_epoch IS NOT NULL AND kedaluwarsa_epoch<=?2",
        params![pengguna_id, sekarang],
    )
    .ok();
    let sisakan = (state.config.sesi_maks_per_pengguna - 1).max(0);
    db.execute(
        "DELETE FROM sesi WHERE pengguna_id=?1 AND token NOT IN (
            SELECT token FROM sesi WHERE pengguna_id=?1
            ORDER BY COALESCE(dibuat_epoch,0) DESC, rowid DESC LIMIT ?2)",
        params![pengguna_id, sisakan],
    )
    .ok();
    db.execute(
        "INSERT INTO sesi(token,pengguna_id,csrf,dibuat_epoch,kedaluwarsa_epoch)
         VALUES(?1,?2,?3,?4,?5)",
        params![
            token,
            pengguna_id,
            csrf,
            sekarang,
            sekarang + state.config.sesi_maks_detik
        ],
    )
    .ok();
    token
}

/// Nilai header Set-Cookie sesi: HttpOnly + SameSite=Lax selalu,
/// Secure di produksi (atau LMS_COOKIE_SECURE=1), Max-Age mengikuti
/// umur sesi konfigurasi.
fn cookie_sesi(config: &Konfigurasi, token: &str, maks_umur_detik: i64) -> String {
    let aman = if config.cookie_secure { "; Secure" } else { "" };
    format!(
        "{COOKIE_SESI}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={maks_umur_detik}{aman}"
    )
}

fn respons_dengan_cookie(state: &AppState, token: &str, tujuan: &str) -> Response {
    let mut resp = Redirect::to(tujuan).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        cookie_sesi(&state.config, token, state.config.sesi_maks_detik)
            .parse()
            .unwrap(),
    );
    resp
}

// ---------- layout & halaman pesan ----------

/// Suara klik tombol website (prosedural WebAudio, tanpa asset).
/// Berlaku untuk semua tombol/tautan; hormati mute/volume game yang
/// tersimpan di localStorage `ew-pengaturan-v2` (indeks 2=bisu,
/// 13=volume 0-100 bila ada). Nada pendek 660 Hz, volume rendah,
/// hanya sekali per klik (tanpa pengulangan).
const SKRIP_KLIK_TOMBOL: &str = r#"
(function(){
  var ctx=null;
  function atur(){
    try{
      var d=JSON.parse(window.localStorage.getItem('ew-pengaturan-v2')||'null');
      if(d&&typeof d[2]==='number'&&d[2]===1)return{bisu:true,vol:0};
      var v=(d&&typeof d[13]==='number')?d[13]:80;
      if(v<0)v=0;if(v>100)v=100;
      return{bisu:false,vol:v};
    }catch(e){return{bisu:false,vol:80};}
  }
  function klik(){
    var a=atur();if(a.bisu||a.vol<=0)return;
    try{
      if(!ctx){var AC=window.AudioContext||window.webkitAudioContext;if(!AC)return;ctx=new AC();}
      if(ctx.state==='suspended'){ctx.resume();}
      var o=ctx.createOscillator(),g=ctx.createGain();
      o.type='square';o.frequency.value=660;
      var t=ctx.currentTime;
      g.gain.setValueAtTime(0.0001,t);
      g.gain.exponentialRampToValueAtTime(0.02+(a.vol/100)*0.06,t+0.01);
      g.gain.exponentialRampToValueAtTime(0.0001,t+0.09);
      o.connect(g);g.connect(ctx.destination);
      o.start(t);o.stop(t+0.12);
    }catch(e){}
  }
  document.addEventListener('click',function(e){
    var t=e.target;
    if(t&&t.closest&&t.closest('a,button,summary,input[type="submit"],input[type="button"]')){klik();}
  },true);
})();
"#;

/// Tautan navigasi header dengan tanda aktif yang jelas (warna +
/// garis bawah emas + aria-current). `kunci` dibandingkan dengan
/// `aktif` dari pemanggil layout.
fn tautan_nav(href: &str, label: &str, aktif: &str, kunci: &str) -> Markup {
    if aktif == kunci {
        html! {
            a.aktif href=(href) aria-current="page" { (label) }
        }
    } else {
        html! {
            a href=(href) { (label) }
        }
    }
}

fn layout(judul: &str, pengguna: Option<&Pengguna>, isi: Markup, aktif: &str) -> Html<String> {
    let kelas_body = if aktif == "praktik" {
        "halaman-game"
    } else {
        ""
    };
    let halaman = html! {
        (DOCTYPE)
        html lang="id" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                title { (judul) " — Mulai Usaha Samarinda" }
                meta name="description" content="Platform belajar wirausaha untuk pemula di Samarinda, dengan praktik simulasi Entrepreneur World.";
                link rel="stylesheet" href="/static/app.css";
            }
            body class=(kelas_body) {
                header.top {
                    div.wrap.top-in {
                        a.logo href="/" { "MULAI USAHA " span { "SAMARINDA" } }
                        nav.main aria-label="Navigasi utama" {
                            (tautan_nav("/", "Beranda", aktif, "beranda"))
                            (tautan_nav("/kursus", "Kursus", aktif, "kursus"))
                            (tautan_nav("/peringkat", "Peringkat", aktif, "peringkat"))
                            @if let Some(p) = pengguna {
                                (tautan_nav("/dashboard", "Dasbor", aktif, "dashboard"))
                                (tautan_nav("/praktik", "Praktik Simulasi", aktif, "praktik"))
                                (tautan_nav("/jadwal", "Jadwal", aktif, "jadwal"))
                                (tautan_nav("/asisten", "Asisten Usaha", aktif, "asisten"))
                                (tautan_nav("/profil", "Profil", aktif, "profil"))
                                @if p.pengelola() {
                                    (tautan_nav("/kelola", "Kelola", aktif, "kelola"))
                                }
                                form method="post" action="/keluar" {
                                    (input_csrf(p))
                                    button type="submit" aria-label=(format!("Keluar dari akun {}", p.nama)) { "Keluar" }
                                }
                            } @else {
                                (tautan_nav("/masuk", "Masuk", aktif, "masuk"))
                                (tautan_nav("/daftar", "Daftar", aktif, "daftar"))
                            }
                        }
                    }
                }
                main { (isi) }
                footer {
                    div.wrap {
                        p { "Mulai Usaha dari Nol di Samarinda — belajar materinya, praktik bisnisnya di Entrepreneur World." }
                    }
                }
                script { (PreEscaped(SKRIP_KLIK_TOMBOL)) }
            }
        }
    };
    Html(halaman.into_string())
}

fn pesan_page(
    status: StatusCode,
    judul: &str,
    pesan: &str,
    pengguna: Option<&Pengguna>,
) -> Response {
    let mut resp = layout(
        judul,
        pengguna,
        html! {
            section { div.wrap {
                h1 { (judul) }
                div.galat role="alert" { (pesan) }
                p { a.btn.lembut href="/dashboard" { "KE DASBOR" } " " a.btn href="/kursus" { "LIHAT KURSUS" } }
            } }
        },
        "",
    )
    .into_response();
    *resp.status_mut() = status;
    resp
}

fn wajib_masuk(pengguna: Option<Pengguna>) -> Result<Pengguna, Response> {
    pengguna.ok_or_else(|| Redirect::to("/masuk").into_response())
}

fn wajib_pengelola(state: &AppState, headers: &HeaderMap) -> Result<Pengguna, Response> {
    let p = wajib_masuk(pengguna_dari_cookie(state, headers))?;
    if p.pengelola() {
        Ok(p)
    } else {
        Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Halaman kelola hanya untuk instruktur dan admin.",
            Some(&p),
        ))
    }
}

/// Gerbang POST terautentikasi: login + CSRF valid.
fn gerbang_post(
    state: &AppState,
    headers: &HeaderMap,
    form: &FormMap,
) -> Result<Pengguna, Response> {
    let p = wajib_masuk(pengguna_dari_cookie(state, headers))?;
    if csrf_ok(form, &p) {
        Ok(p)
    } else {
        Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Token keamanan tidak valid",
            "Formulir kedaluwarsa atau tidak sah. Muat ulang halaman lalu coba lagi.",
            Some(&p),
        ))
    }
}

// ---------- beranda, masuk, daftar, keluar ----------

async fn beranda(State(state): State<AppState>, headers: HeaderMap) -> Html<String> {
    let pengguna = pengguna_dari_cookie(&state, &headers);
    layout(
        "Beranda",
        pengguna.as_ref(),
        html! {
            div.hero {
                div.wrap {
                    span.badge { "PRAKTIK SIMULASI 3D" }
                    h1 { "Bangun Bisnis Impianmu dari Nol di Samarinda" }
                    p { "Pelajari riset pasar lokal, hitung modal awal, lalu praktik membuka toko di dunia blok Entrepreneur World sebelum penjualan pertamamu." }
                    p.aksi {
                        a.btn href="/kursus" { "LIHAT KURSUS" }
                        @if pengguna.is_none() {
                            a.btn.gelap href="/daftar" { "DAFTAR GRATIS" }
                        } @else {
                            a.btn.gelap href="/praktik" { "PRAKTIK SIMULASI" }
                        }
                    }
                }
            }
            section {
                div.wrap {
                    h2 { "Semua yang kamu butuhkan untuk mulai" }
                    div.grid {
                        div.kartu { h3 { "MATERI LOKAL" } p { "Modul bacaan dan video bisnis kuliner, jasa, dan perizinan UMKM Samarinda." } }
                        div.kartu { h3 { "PRAKTIK 3D" } p { "Masuk Entrepreneur World: selesaikan misi di Galeri Usaha, Kios Modal, dan Arena Tantangan, kumpulkan lencana praktik." } }
                        div.kartu { h3 { "KUIS & SERTIFIKAT" } p { "Nilai resmi berasal dari kuis LMS (pilihan ganda dan esai). Lulus semua kuis dan selesaikan materi untuk meraih sertifikat." } }
                    }
                }
            }
        },
        "beranda",
    )
}

fn halaman_masuk(galat: Option<&str>, tampil_demo: bool) -> Html<String> {
    layout(
        "Masuk",
        None,
        html! {
            section { div.wrap {
                h1 { "Masuk" }
                @if let Some(pesan) = galat { div.galat role="alert" { (pesan) } }
                form.kotak method="post" action="/masuk" {
                    label for="email" { "Email" }
                    input #email type="email" name="email" required autocomplete="email" maxlength="120";
                    label for="kata_sandi" { "Kata sandi" }
                    input #kata_sandi type="password" name="kata_sandi" required autocomplete="current-password" maxlength="128";
                    p { button.btn type="submit" { "MASUK" } }
                    p.meta { "Belum punya akun? " a href="/daftar" { "Daftar sebagai siswa" } "." }
                    @if tampil_demo {
                        p.meta { "Demo lokal: siswa@mulaiusaha.id / siswa123" }
                    }
                }
            } }
        },
        "masuk",
    )
}

async fn masuk_get(State(state): State<AppState>) -> Html<String> {
    halaman_masuk(None, state.config.seed_demo)
}

async fn masuk_post(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    if !origin_ok(&headers) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Permintaan ditolak",
            "Asal permintaan tidak cocok dengan situs ini.",
            None,
        );
    }
    let email = field(&form, "email").trim().to_lowercase();
    // Pembatas laju masuk: per IP+email (10/5 menit) dan per IP kasar
    // (60/5 menit, ramah NAT sekolah/kampus bersama).
    let ip = ip_klien(&state, &headers, alamat);
    if !batas_lolos(
        &state,
        &[
            ("masuk-ip", ip.clone(), 60, 300),
            ("masuk", format!("{ip}:{email}"), 10, 300),
        ],
    ) {
        return respons_batas_laju(300);
    }
    let kata_sandi = field(&form, "kata_sandi");
    if !email_valid(&email) || kata_sandi.is_empty() || kata_sandi.len() > 128 {
        return halaman_masuk(Some("Email atau kata sandi salah."), state.config.seed_demo)
            .into_response();
    }
    let hasil = {
        let db = state.db.lock().unwrap();
        db.query_row(
            "SELECT id,kata_sandi_hash FROM pengguna WHERE email=?1",
            params![email],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let Some((pengguna_id, hash)) = hasil else {
        return halaman_masuk(Some("Email atau kata sandi salah."), state.config.seed_demo)
            .into_response();
    };
    let Ok(parsed) = PasswordHash::new(&hash) else {
        return halaman_masuk(Some("Email atau kata sandi salah."), state.config.seed_demo)
            .into_response();
    };
    if Argon2::default()
        .verify_password(kata_sandi.as_bytes(), &parsed)
        .is_err()
    {
        return halaman_masuk(Some("Email atau kata sandi salah."), state.config.seed_demo)
            .into_response();
    }
    let token = buat_sesi(&state, pengguna_id);
    respons_dengan_cookie(&state, &token, "/dashboard")
}

fn halaman_daftar(galat: Option<&str>) -> Html<String> {
    layout(
        "Daftar",
        None,
        html! {
            section { div.wrap {
                h1 { "Daftar Akun" }
                @if let Some(pesan) = galat { div.galat role="alert" { (pesan) } }
                form.kotak method="post" action="/daftar" {
                    label for="nama" { "Nama lengkap" }
                    input #nama type="text" name="nama" required autocomplete="name" minlength="2" maxlength="80";
                    label for="email" { "Email" }
                    input #email type="email" name="email" required autocomplete="email" maxlength="120";
                    label for="kata_sandi" { "Kata sandi (minimal 8 karakter)" }
                    input #kata_sandi type="password" name="kata_sandi" required autocomplete="new-password" minlength="8" maxlength="128";
                    fieldset {
                        legend { "Daftar sebagai" }
                        label.pilihan {
                            input type="radio" name="peran" value="siswa" checked;
                            span { strong { "Siswa" } " — langsung aktif, bisa daftar kursus dan praktik." }
                        }
                        label.pilihan {
                            input type="radio" name="peran" value="instruktur";
                            span { strong { "Instruktur" } " — bisa masuk, tetapi belum bisa mengelola kursus sampai disetujui admin." }
                        }
                    }
                    p { button.btn type="submit" { "DAFTAR" } }
                    p.meta { "Sudah punya akun? " a href="/masuk" { "Masuk" } "." }
                }
            } }
        },
        "daftar",
    )
}

async fn daftar_get() -> Html<String> {
    halaman_daftar(None)
}

async fn daftar_post(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    if !origin_ok(&headers) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Permintaan ditolak",
            "Asal permintaan tidak cocok dengan situs ini.",
            None,
        );
    }
    let nama = match ambil_teks(&form, "nama", "Nama", 2, 80) {
        Ok(v) => v,
        Err(e) => return halaman_daftar(Some(&e)).into_response(),
    };
    let email = field(&form, "email").trim().to_lowercase();
    // Pembatas laju registrasi: per IP+email (5/jam), per IP (20/jam).
    let ip = ip_klien(&state, &headers, alamat);
    if !batas_lolos(
        &state,
        &[
            ("daftar-ip", ip.clone(), 20, 3600),
            ("daftar", format!("{ip}:{email}"), 5, 3600),
        ],
    ) {
        return respons_batas_laju(3600);
    }
    if !email_valid(&email) {
        return halaman_daftar(Some("Format email tidak valid.")).into_response();
    }
    let kata_sandi = field(&form, "kata_sandi");
    if kata_sandi.chars().count() < 8 || kata_sandi.chars().count() > 128 {
        return halaman_daftar(Some("Kata sandi harus 8–128 karakter.")).into_response();
    }
    let peran = field(&form, "peran").trim();
    let peran = if peran.is_empty() { "siswa" } else { peran };
    if peran != "siswa" && peran != "instruktur" {
        return halaman_daftar(Some("Peran harus siswa atau instruktur.")).into_response();
    }
    // Instruktur baru: status 'menunggu' — bisa login, belum bisa kelola.
    let status_awal = if peran == "instruktur" {
        "menunggu"
    } else {
        "aktif"
    };
    let hash = hash_kata_sandi(kata_sandi);
    let pengguna_id = {
        let db = state.db.lock().unwrap();
        if ada_baris(
            &db,
            "SELECT 1 FROM pengguna WHERE email=?1",
            &[&email as &dyn rusqlite::ToSql],
        ) {
            return halaman_daftar(Some("Email sudah terdaftar. Silakan masuk.")).into_response();
        }
        match db.execute(
            "INSERT INTO pengguna(nama,email,kata_sandi_hash,role,status) VALUES(?1,?2,?3,?4,?5)",
            params![nama, email, hash, peran, status_awal],
        ) {
            Ok(_) => db.last_insert_rowid(),
            Err(_) => {
                return halaman_daftar(Some("Email sudah terdaftar. Silakan masuk."))
                    .into_response()
            }
        }
    };
    {
        let db = state.db.lock().unwrap();
        if peran == "instruktur" {
            notifikasi(
                &db,
                pengguna_id,
                "Pendaftaran instruktur menunggu persetujuan",
                "Akun instrukturnya sudah bisa masuk, tetapi belum bisa mengelola kursus sampai admin menyetujui. Kamu akan menerima notifikasi setelah diputuskan.",
            );
            // Beri tahu semua admin aktif.
            let admin_ids: Vec<i64> = {
                let mut stmt = db
                    .prepare("SELECT id FROM pengguna WHERE role='admin' AND status='aktif'")
                    .unwrap();
                stmt.query_map([], |r| r.get(0))
                    .unwrap()
                    .filter_map(|r| r.ok())
                    .collect()
            };
            for admin_id in admin_ids {
                notifikasi(
                    &db,
                    admin_id,
                    "Instruktur baru menunggu persetujuan",
                    "Ada pendaftar instruktur baru. Setujui atau tolak di halaman Kelola.",
                );
            }
        } else {
            notifikasi(
                &db,
                pengguna_id,
                "Selamat datang di Mulai Usaha Samarinda",
                "Akun siswamu aktif. Pilih kursus terbit, daftar, lalu mulai belajar dan praktik di Entrepreneur World.",
            );
        }
    }
    let token = buat_sesi(&state, pengguna_id);
    respons_dengan_cookie(&state, &token, "/dashboard")
}

async fn keluar_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let _ = pengguna;
    if let Some(token) = token_cookie(&headers) {
        let db = state.db.lock().unwrap();
        db.execute("DELETE FROM sesi WHERE token=?1", params![token])
            .ok();
    }
    let mut resp = Redirect::to("/").into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        cookie_sesi(&state.config, "", 0).parse().unwrap(),
    );
    resp
}

// ---------- dashboard ----------

fn daftar_notifikasi(conn: &Connection, pengguna_id: i64) -> Vec<Notifikasi> {
    let mut stmt = conn
        .prepare(
            "SELECT id,judul,isi,dibaca,substr(dibuat_pada,1,16) FROM notifikasi
             WHERE pengguna_id=?1 ORDER BY id DESC LIMIT 20",
        )
        .unwrap();
    stmt.query_map(params![pengguna_id], |r| {
        Ok(Notifikasi {
            id: r.get(0)?,
            judul: r.get(1)?,
            isi: r.get(2)?,
            dibaca: r.get::<_, i64>(3)? != 0,
            dibuat_pada: r.get(4)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

fn bagian_notifikasi(p: &Pengguna, daftar: &[Notifikasi]) -> Markup {
    html! {
        h2 { "Notifikasi" }
        @if daftar.is_empty() {
            p.meta { "Belum ada notifikasi." }
        } @else {
            div.grid {
                @for n in daftar {
                    article.kartu.putih {
                        h3 { (n.judul) @if !n.dibaca { " " span.badge { "BARU" } } }
                        p { (n.isi) }
                        p.meta { (format_waktu_id(&n.dibuat_pada)) }
                        @if !n.dibaca {
                            form method="post" action=(format!("/notifikasi/{}/baca", n.id)) {
                                (input_csrf(p))
                                button.btn.lembut type="submit" { "TANDAI DIBACA" }
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn dashboard(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (kartu, badge, total_hadiah, notif, kelola_ringkas, ekonomi, inventaris) = {
        let db = state.db.lock().unwrap();
        let notif = daftar_notifikasi(&db, pengguna.id);
        // Badge misi praktik dari progres_game.
        let mut stmt = db
            .prepare(
                "SELECT m.judul,m.ruangan,pg.hadiah FROM progres_game pg
                 JOIN misi m ON m.id=pg.misi_id WHERE pg.pengguna_id=?1 ORDER BY pg.id",
            )
            .unwrap();
        let badge: Vec<(String, String, i64)> = stmt
            .query_map(params![pengguna.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        let total_hadiah: i64 = badge.iter().map(|b| b.2).sum();
        // Kursus yang diikuti siswa.
        let diikuti: Vec<Kursus> = {
            let mut stmt = db
                .prepare(&format!(
                    "SELECT {KOLOM_KURSUS} FROM kursus k
                     JOIN pendaftaran pd ON pd.kursus_id=k.id
                     WHERE pd.pengguna_id=?1 ORDER BY k.id"
                ))
                .unwrap();
            // KOLOM_KURSUS tanpa alias ambigu dengan pendaftaran? pendaftaran
            // hanya punya pengguna_id/kursus_id, aman.
            stmt.query_map(params![pengguna.id], kursus_dari_baris)
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };
        let mut kartu = Vec::new();
        for k in &diikuti {
            let (selesai, total, nilai) = progres_kursus(&db, pengguna.id, k.id);
            let persen = if total > 0 { selesai * 100 / total } else { 0 };
            let punya_sertifikat = ada_baris(
                &db,
                "SELECT 1 FROM sertifikat WHERE pengguna_id=?1 AND kursus_id=?2",
                &[
                    &pengguna.id as &dyn rusqlite::ToSql,
                    &k.id as &dyn rusqlite::ToSql,
                ],
            );
            let (layak, _) = kelayakan_sertifikat(&db, pengguna.id, k.id);
            kartu.push(html! {
                article.kartu.putih {
                    span.badge { (k.kategori) }
                    h2 { (k.judul) }
                    p.meta { "Materi selesai: " span.angka { (selesai) "/" (total) } " (" (persen) "%)" }
                    div.progres role="progressbar" aria-valuenow=(persen) aria-valuemin="0" aria-valuemax="100"
                        aria-label=(format!("Progres materi {} persen", persen)) {
                        i style=(format!("width:{}%", persen)) {}
                    }
                    @if let Some(n) = nilai {
                        p.meta { "Nilai kuis terbaik: " strong.angka { (n) } }
                    }
                    p.aksi {
                        a.btn href=(format!("/kursus/{}", k.slug)) { "LANJUT BELAJAR" }
                        a.btn.lembut href="/praktik" { "PRAKTIK" }
                        @if punya_sertifikat || layak {
                            a.btn.gelap href=(format!("/sertifikat/{}", k.id)) { "SERTIFIKAT" }
                        }
                    }
                }
            });
        }
        // Ringkasan kelola untuk instruktur/admin.
        let kelola_ringkas = if pengguna.pengelola() {
            let semua = query_kursus(&db, false);
            let milik: Vec<&Kursus> = semua
                .iter()
                .filter(|k| boleh_kelola(&pengguna, k))
                .collect();
            let menunggu: i64 = if pengguna.admin() {
                db.query_row(
                    "SELECT (SELECT COUNT(*) FROM kursus WHERE status='menunggu')
                          + (SELECT COUNT(*) FROM materi WHERE status='menunggu')
                          + (SELECT COUNT(*) FROM pengguna WHERE role='instruktur' AND status='menunggu')
                          + (SELECT COUNT(*) FROM jawaban_essay WHERE nilai IS NULL)",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0)
            } else {
                0
            };
            html! {
                article.kartu.gelap {
                    h2 { "KELOLA PEMBELAJARAN" }
                    p { "Kursus yang kamu kelola: " strong.angka { (milik.len()) } "." }
                    @if pengguna.admin() {
                        p { "Antrean persetujuan & esai menunggu: " strong.angka { (menunggu) } "." }
                    }
                    p.aksi {
                        a.btn href="/kelola" { "BUKA KELOLA" }
                        a.btn.lembut href="/kelola/kursus/baru" { "KURSUS BARU" }
                    }
                }
            }
        } else {
            html! {}
        };
        let ekonomi = ambil_ekonomi(&db, pengguna.id);
        // Inventaris game (5 slot barang) dari database yang sama.
        let inventaris = ambil_inventaris(&db, pengguna.id);
        (
            kartu,
            badge,
            total_hadiah,
            notif,
            kelola_ringkas,
            ekonomi,
            inventaris,
        )
    };
    layout(
        "Dasbor",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "PERAN: " (pengguna.role.to_uppercase()) }
                h1 { "Halo, " (pengguna.nama) }
                @if pengguna.status == "menunggu" {
                    div.galat role="status" {
                        "Akun instrukturnya menunggu persetujuan admin. Kamu sudah bisa masuk dan memakai profil, jadwal, serta Asisten Usaha, tetapi belum bisa mengelola kursus sampai disetujui."
                    }
                } @else if pengguna.status == "ditolak" {
                    div.galat role="status" {
                        "Pendaftaran instrukturnya ditolak admin, jadi akun ini tidak bisa mengelola kursus. Hubungi admin bila ini keliru."
                    }
                }
                p { "Masuk sebagai " (pengguna.email) ". Lanjutkan materi, kerjakan kuis resmi, lalu praktik misi di Entrepreneur World." }
                (kelola_ringkas)
                h2 { "Kursus yang kamu ikuti" }
                @if kartu.is_empty() {
                    p { "Kamu belum terdaftar di kursus apa pun." }
                    p { a.btn href="/kursus" { "LIHAT KURSUS TERBIT" } }
                } @else {
                    div.grid { @for k in &kartu { (k) } }
                }
                h2 { "Lencana Misi Praktik" }
                @if badge.is_empty() {
                    p.meta { "Belum ada lencana. Selesaikan misi di Entrepreneur World untuk mendapatkannya. Lencana tidak memengaruhi nilai atau sertifikat." }
                } @else {
                    p { "Total hadiah praktik: " strong.angka { (format_angka_id(total_hadiah)) } " EW Coin." }
                    div.grid {
                        @for (judul, ruangan, hadiah) in &badge {
                            article.kartu {
                                span.badge { "LENCANA" }
                                h3 { (judul) }
                                p.meta { (nama_ruangan_id(ruangan)) " — hadiah " (format_angka_id(*hadiah)) " EW Coin" }
                            }
                        }
                    }
                }
                (bagian_ekonomi(ekonomi.as_ref()))
                @if inventaris.iter().any(|&j| j > 0) {
                    h2 { "Inventaris Dagang (Entrepreneur World)" }
                    div.grid {
                        @for (i, nama) in ["Biji Kopi", "Kopi Sangrai", "Kain Tenun", "Kerajinan Samarinda", "Amplang Samarinda"].iter().enumerate() {
                            @if inventaris[i] > 0 {
                                article.kartu {
                                    span.badge { "STOK" }
                                    h3 { (nama) }
                                    p.meta { "Jumlah: " strong.angka { (inventaris[i]) } }
                                }
                            }
                        }
                    }
                }
                (bagian_notifikasi(&pengguna, &notif))
            } }
        },
        "dashboard",
    )
    .into_response()
}

async fn notifikasi_baca(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let db = state.db.lock().unwrap();
    db.execute(
        "UPDATE notifikasi SET dibaca=1 WHERE id=?1 AND pengguna_id=?2",
        params![id, pengguna.id],
    )
    .ok();
    Redirect::to("/dashboard").into_response()
}

// ---------- kursus: daftar, detail, enrollment, materi selesai ----------

async fn daftar_kursus(State(state): State<AppState>, headers: HeaderMap) -> Html<String> {
    let pengguna = pengguna_dari_cookie(&state, &headers);
    let (kursus, terdaftar_ids) = {
        let db = state.db.lock().unwrap();
        let kursus = query_kursus(&db, true);
        let ids: Vec<i64> = pengguna
            .as_ref()
            .map(|p| {
                kursus
                    .iter()
                    .filter(|k| terdaftar(&db, p.id, k.id))
                    .map(|k| k.id)
                    .collect()
            })
            .unwrap_or_default();
        (kursus, ids)
    };
    layout(
        "Kursus",
        pengguna.as_ref(),
        html! {
            section { div.wrap {
                h1 { "Kursus Terbit" }
                @if kursus.is_empty() {
                    p { "Belum ada kursus terbit." }
                }
                div.grid {
                    @for k in &kursus {
                        article.kartu.putih {
                            span.badge { (k.kategori) }
                            @if terdaftar_ids.contains(&k.id) { " " span.badge { "TERDAFTAR" } }
                            h2 { (k.judul) }
                            p { (k.deskripsi) }
                            p { a.btn href=(format!("/kursus/{}", k.slug)) { "BUKA KURSUS" } }
                        }
                    }
                }
            } }
        },
        "kursus",
    )
}

async fn detail_kursus(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(slug): UrlPath<String>,
) -> Response {
    let pengguna = pengguna_dari_cookie(&state, &headers);
    let data = {
        let db = state.db.lock().unwrap();
        let Some(kursus) = ambil_kursus_slug(&db, &slug) else {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Kursus tidak ditemukan",
                "Kursus yang kamu cari tidak ada.",
                pengguna.as_ref(),
            );
        };
        let pengelola = pengguna
            .as_ref()
            .map(|p| boleh_kelola(p, &kursus))
            .unwrap_or(false);
        if kursus.status != "terbit" && !pengelola {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Kursus tidak ditemukan",
                "Kursus yang kamu cari tidak ada atau belum terbit.",
                pengguna.as_ref(),
            );
        }
        let boleh = pengguna
            .as_ref()
            .map(|p| boleh_isi(&db, p, &kursus))
            .unwrap_or(false);
        let sudah_daftar = pengguna
            .as_ref()
            .map(|p| terdaftar(&db, p.id, kursus.id))
            .unwrap_or(false);
        let pengguna_id = pengguna.as_ref().map(|p| p.id).unwrap_or(0);
        // Pengelola melihat semua materi; siswa terdaftar hanya yang terbit.
        let sql_materi = if pengelola {
            format!(
                "SELECT {KOLOM_MATERI},
                    EXISTS(SELECT 1 FROM progres_materi pm WHERE pm.materi_id=m.id AND pm.pengguna_id=?2)
                 FROM materi m WHERE m.kursus_id=?1 ORDER BY m.urutan, m.id"
            )
        } else {
            format!(
                "SELECT {KOLOM_MATERI},
                    EXISTS(SELECT 1 FROM progres_materi pm WHERE pm.materi_id=m.id AND pm.pengguna_id=?2)
                 FROM materi m WHERE m.kursus_id=?1 AND m.status='terbit' ORDER BY m.urutan, m.id"
            )
        };
        let materi: Vec<Materi> = {
            let mut stmt = db.prepare(&sql_materi).unwrap();
            stmt.query_map(params![kursus.id, pengguna_id], |r| {
                materi_dari_baris(r, r.get::<_, i64>(15)? != 0)
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        let kuis: Vec<Kuis> = {
            let mut stmt = db
                .prepare(
                    "SELECT id,kursus_id,judul,deskripsi,nilai_lulus,durasi_menit
                     FROM kuis WHERE kursus_id=?1 ORDER BY id",
                )
                .unwrap();
            stmt.query_map(params![kursus.id], |r| {
                Ok(Kuis {
                    id: r.get(0)?,
                    kursus_id: r.get(1)?,
                    judul: r.get(2)?,
                    deskripsi: r.get(3)?,
                    nilai_lulus: r.get(4)?,
                    durasi_menit: r.get(5)?,
                })
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        // Misi per materi + status percobaan terakhir per kuis.
        let mut misi_materi: HashMap<i64, Misi> = HashMap::new();
        {
            let mut stmt = db
                .prepare(
                    "SELECT id,slug,judul,instruksi,ruangan,hadiah,materi_id FROM misi
                     WHERE materi_id IS NOT NULL",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |r| {
                    Ok(Misi {
                        id: r.get(0)?,
                        slug: r.get(1)?,
                        judul: r.get(2)?,
                        instruksi: r.get(3)?,
                        ruangan: r.get(4)?,
                        hadiah: r.get(5)?,
                        materi_id: r.get(6)?,
                    })
                })
                .unwrap();
            for m in rows.filter_map(|r| r.ok()) {
                if let Some(mid) = m.materi_id {
                    misi_materi.insert(mid, m);
                }
            }
        }
        let mut status_kuis: HashMap<i64, (i64, bool, String)> = HashMap::new();
        if pengguna.is_some() {
            for k in &kuis {
                if let Ok(Some(v)) = db
                    .query_row(
                        "SELECT nilai,lulus,status FROM percobaan_kuis
                         WHERE pengguna_id=?1 AND kuis_id=?2 ORDER BY id DESC LIMIT 1",
                        params![pengguna_id, k.id],
                        |r| {
                            Ok((
                                r.get::<_, i64>(0)?,
                                r.get::<_, i64>(1)? != 0,
                                r.get::<_, String>(2)?,
                            ))
                        },
                    )
                    .optional()
                {
                    status_kuis.insert(k.id, v);
                }
            }
        }
        let (layak_sertifikat, _) = if sudah_daftar {
            kelayakan_sertifikat(&db, pengguna_id, kursus.id)
        } else {
            (false, String::new())
        };
        let punya_sertifikat = pengguna.is_some()
            && ada_baris(
                &db,
                "SELECT 1 FROM sertifikat WHERE pengguna_id=?1 AND kursus_id=?2",
                &[
                    &pengguna_id as &dyn rusqlite::ToSql,
                    &kursus.id as &dyn rusqlite::ToSql,
                ],
            );
        (
            kursus,
            materi,
            kuis,
            boleh,
            pengelola,
            sudah_daftar,
            misi_materi,
            status_kuis,
            layak_sertifikat || punya_sertifikat,
        )
    };
    let (
        kursus,
        materi,
        kuis,
        boleh,
        pengelola,
        sudah_daftar,
        misi_materi,
        status_kuis,
        tampil_sertifikat,
    ) = data;
    layout(
        &kursus.judul,
        pengguna.as_ref(),
        html! {
            section { div.wrap {
                span.badge { (kursus.kategori) }
                @if pengelola { " " span.badge { "STATUS: " (kursus.status.to_uppercase()) } }
                h1 { (kursus.judul) }
                p { (kursus.deskripsi) }
                @if !boleh {
                    div.kartu.putih {
                        h2 { "Ringkasan Kursus" }
                        p { "Kursus ini punya " strong.angka { (materi.len()) } " materi terbit dan "
                            strong.angka { (kuis.len()) } " kuis resmi. Daftar untuk membuka isi materi, video, kuis, dan forum." }
                        ul {
                            @for m in &materi { li { (m.judul) } }
                        }
                        @if let Some(p) = &pengguna {
                            @if p.role == "siswa" && kursus.status == "terbit" {
                                form method="post" action=(format!("/kursus/{}/daftar-kursus", kursus.slug)) {
                                    (input_csrf(p))
                                    button.btn type="submit" { "DAFTAR KURSUS INI" }
                                }
                            }
                        } @else {
                            p.aksi {
                                a.btn href="/daftar" { "DAFTAR AKUN" }
                                a.btn.lembut href="/masuk" { "MASUK" }
                            }
                        }
                    }
                } @else {
                    @if sudah_daftar { p.sukses role="status" { "Kamu terdaftar di kursus ini." } }
                    p.aksi {
                        a.btn.lembut href=(format!("/kursus/{}/forum", kursus.slug)) { "FORUM KURSUS" }
                        @if tampil_sertifikat {
                            a.btn.gelap href=(format!("/sertifikat/{}", kursus.id)) { "SERTIFIKATKU" }
                        }
                    }
                    h2 { "Materi" }
                    div.grid {
                        @for m in &materi {
                            article.kartu.putih {
                                @if pengelola { span.badge { (m.status.to_uppercase()) } }
                                h3 { (m.judul) }
                                p { (m.isi) }
                                @if let Some(video) = &m.video_url {
                                    div.video {
                                        iframe src=(video) title=(format!("Video materi {}", m.judul))
                                            loading="lazy" allowfullscreen
                                            referrerpolicy="strict-origin-when-cross-origin" {}
                                    }
                                }
                                @if let Some(v) = &m.video_lokal {
                                    div.video {
                                        video controls preload="metadata"
                                            src=(format!("/materi/{}/berkas/video", m.id))
                                            aria-label=(format!("Video lokal materi {}", m.judul)) {}
                                    }
                                    p.meta { "Video lokal: " (v.nama_asli) " (" (format_ukuran_id(v.ukuran)) ")" }
                                }
                                @if let Some(pdf) = &m.pdf {
                                    p.aksi {
                                        a.btn.lembut href=(format!("/materi/{}/berkas/pdf", m.id))
                                            target="_blank" rel="noopener" { "BACA PDF" }
                                        a.btn.gelap href=(format!("/materi/{}/berkas/pdf?unduh=1", m.id)) { "UNDUH PDF" }
                                    }
                                    p.meta { "PDF: " (pdf.nama_asli) " (" (format_ukuran_id(pdf.ukuran)) ")" }
                                }
                                @if m.selesai {
                                    p.sukses { "Sudah selesai dibaca." }
                                } @else if let Some(p) = &pengguna {
                                    form method="post" action=(format!("/materi/{}/selesai", m.id)) {
                                        (input_csrf(p))
                                        button.btn type="submit" { "TANDAI SELESAI" }
                                    }
                                }
                                @if let Some(misi) = misi_materi.get(&m.id) {
                                    p { a.btn.gelap href=(format!("/praktik?misi={}", misi.slug)) {
                                        "PRAKTIK MISI: " (nama_ruangan_id(&misi.ruangan).to_uppercase())
                                    } }
                                }
                            }
                        }
                    }
                    h2 { "Kuis resmi" }
                    div.grid {
                        @for k in &kuis {
                            article.kartu.gelap {
                                h3 { (k.judul) }
                                p { (k.deskripsi) }
                                p.meta { "Nilai lulus: " (k.nilai_lulus) " • Durasi: " (k.durasi_menit) " menit" }
                                @if let Some((nilai, lulus, status)) = status_kuis.get(&k.id) {
                                    @if status == "menunggu" {
                                        p.meta { "Percobaan terakhir: menunggu penilaian essay (nilai sementara " (nilai) ")." }
                                    } @else if *lulus {
                                        p.meta { "Percobaan terakhir: lulus dengan nilai " (nilai) "." }
                                    } @else {
                                        p.meta { "Percobaan terakhir: nilai " (nilai) ", belum lulus." }
                                    }
                                }
                                p.aksi {
                                    a.btn href=(format!("/kuis/{}", k.id)) { "KERJAKAN KUIS" }
                                    a.btn.lembut href=(format!("/kuis/{}/hasil", k.id)) { "HASILKU" }
                                }
                            }
                        }
                        article.kartu {
                            h3 { "PRAKTIK SIMULASI" }
                            p { "Terapkan ide dan modal usaha di Entrepreneur World, termasuk Tantangan Usaha di Arena Tantangan." }
                            p.aksi {
                                a.btn href="/praktik?misi=tantangan-usaha" { "TANTANGAN USAHA" }
                                a.btn.lembut href="/praktik" { "SEMUA MISI" }
                            }
                        }
                    }
                }
            } }
        },
        "kursus",
    )
    .into_response()
}

async fn daftar_kursus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(slug): UrlPath<String>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let db = state.db.lock().unwrap();
    let Some(kursus) = ambil_kursus_slug(&db, &slug) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    if kursus.status != "terbit" {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Kursus belum terbit",
            "Kursus ini belum bisa didaftari.",
            Some(&pengguna),
        );
    }
    if pengguna.role != "siswa" {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Khusus siswa",
            "Pendaftaran kursus hanya untuk akun siswa.",
            Some(&pengguna),
        );
    }
    let baru = db
        .execute(
            "INSERT OR IGNORE INTO pendaftaran(pengguna_id,kursus_id) VALUES(?1,?2)",
            params![pengguna.id, kursus.id],
        )
        .unwrap_or(0);
    if baru > 0 {
        notifikasi(
            &db,
            pengguna.id,
            "Terdaftar di kursus baru",
            &format!(
                "Kamu terdaftar di kursus \"{}\". Selamat belajar!",
                kursus.judul
            ),
        );
    }
    Redirect::to(&format!("/kursus/{}", kursus.slug)).into_response()
}

async fn materi_selesai(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let db = state.db.lock().unwrap();
    let hasil = db
        .query_row(
            "SELECT m.kursus_id,m.status FROM materi m WHERE m.id=?1",
            params![materi_id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((kursus_id, status_materi)) = hasil else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Materi tidak ditemukan",
            "Materi yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    let Some(kursus) = ambil_kursus_id(&db, kursus_id) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus materi ini tidak ada.",
            Some(&pengguna),
        );
    };
    let pengelola = boleh_kelola(&pengguna, &kursus);
    if !pengelola
        && !(kursus.status == "terbit"
            && status_materi == "terbit"
            && terdaftar(&db, pengguna.id, kursus_id))
    {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Kamu harus terdaftar di kursus terbit ini untuk menandai materi selesai.",
            Some(&pengguna),
        );
    }
    db.execute(
        "INSERT OR IGNORE INTO progres_materi(pengguna_id,materi_id) VALUES(?1,?2)",
        params![pengguna.id, materi_id],
    )
    .ok();
    Redirect::to(&format!("/kursus/{}", kursus.slug)).into_response()
}

// ---------- berkas materi: akses terautentikasi + streaming Range ----------

#[derive(Deserialize)]
struct QueryBerkas {
    unduh: Option<String>,
}

/// GET /materi/{id}/berkas/{pdf|video} — hanya siswa terdaftar pada
/// kursus+materi terbit, instruktur pemilik, atau admin.
/// Video mendukung HTTP Range (206/416); PDF inline, ?unduh=1 attachment.
async fn berkas_materi(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath((materi_id, slot)): UrlPath<(i64, String)>,
    Query(query): Query<QueryBerkas>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if slot != "pdf" && slot != "video" {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Berkas tidak ditemukan",
            "Jenis berkas tidak dikenal.",
            Some(&pengguna),
        );
    }
    let (materi, kursus) = {
        let db = state.db.lock().unwrap();
        let Some(materi) = ambil_materi_id(&db, materi_id) else {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Materi tidak ditemukan",
                "Materi yang kamu cari tidak ada.",
                Some(&pengguna),
            );
        };
        let Some(kursus) = ambil_kursus_id(&db, materi.kursus_id) else {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Kursus tidak ditemukan",
                "Kursus materi ini tidak ada.",
                Some(&pengguna),
            );
        };
        let pengelola = boleh_kelola(&pengguna, &kursus);
        let siswa_berhak = kursus.status == "terbit"
            && materi.status == "terbit"
            && terdaftar(&db, pengguna.id, kursus.id);
        if !pengelola && !siswa_berhak {
            return pesan_page(
                StatusCode::FORBIDDEN,
                "Tidak diizinkan",
                "Berkas materi hanya untuk siswa terdaftar pada kursus terbit, instruktur pemilik, dan admin.",
                Some(&pengguna),
            );
        }
        (materi, kursus)
    };
    let _ = kursus;
    let berkas = if slot == "pdf" {
        materi.pdf.clone()
    } else {
        materi.video_lokal.clone()
    };
    let Some(berkas) = berkas else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Berkas tidak ditemukan",
            "Materi ini tidak punya berkas tersebut.",
            Some(&pengguna),
        );
    };
    // Nama simpan berasal dari DB kita (<uuid>.<ext>); tetap tolak traversal.
    if berkas.nama_simpan.contains('/')
        || berkas.nama_simpan.contains('\\')
        || berkas.nama_simpan.contains("..")
    {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Berkas tidak ditemukan",
            "Berkas tidak tersedia.",
            Some(&pengguna),
        );
    }
    let path = direktori_berkas(&state).join(&berkas.nama_simpan);
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Berkas tidak ditemukan",
                "Berkas fisik tidak tersedia di server.",
                Some(&pengguna),
            )
        }
    };
    let ukuran = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => {
            return pesan_page(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Gagal membaca berkas",
                "Coba lagi beberapa saat.",
                Some(&pengguna),
            )
        }
    };
    let range_header = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_string());
    let rentang = match parse_range(range_header.as_deref(), ukuran) {
        Ok(r) => r,
        Err(()) => {
            let mut resp = pesan_page(
                StatusCode::RANGE_NOT_SATISFIABLE,
                "Rentang tidak valid",
                "Rentang berkas (Range) tidak dapat dipenuhi untuk berkas ini.",
                Some(&pengguna),
            );
            resp.headers_mut().insert(
                header::CONTENT_RANGE,
                format!("bytes */{ukuran}").parse().unwrap(),
            );
            resp.headers_mut()
                .insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
            return resp;
        }
    };
    let (awal, akhir, status) = match rentang {
        Some((a, b)) => (a, b, StatusCode::PARTIAL_CONTENT),
        None => (0, ukuran.saturating_sub(1), StatusCode::OK),
    };
    let panjang = if ukuran == 0 { 0 } else { akhir - awal + 1 };
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    if file.seek(std::io::SeekFrom::Start(awal)).await.is_err() {
        return pesan_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal membaca berkas",
            "Coba lagi beberapa saat.",
            Some(&pengguna),
        );
    }
    let badan = Body::from_stream(tokio_util::io::ReaderStream::new(file.take(panjang)));
    let mut resp = Response::new(badan);
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, berkas.mime.parse().unwrap());
    h.insert(header::CONTENT_LENGTH, panjang.to_string().parse().unwrap());
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    if status == StatusCode::PARTIAL_CONTENT {
        h.insert(
            header::CONTENT_RANGE,
            format!("bytes {awal}-{akhir}/{ukuran}").parse().unwrap(),
        );
    }
    // PDF inline secara bawaan; ?unduh=1 memaksa attachment.
    // Nama unduhan dibersihkan dari karakter berbahaya untuk header.
    let nama_unduh: String = berkas
        .nama_asli
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let disposisi = if slot == "pdf" && query.unduh.as_deref() == Some("1") {
        format!("attachment; filename=\"{nama_unduh}\"")
    } else if slot == "pdf" {
        format!("inline; filename=\"{nama_unduh}\"")
    } else {
        "inline".to_string()
    };
    h.insert(header::CONTENT_DISPOSITION, disposisi.parse().unwrap());
    resp
}

// ---------- forum per kursus ----------

fn akses_forum(
    state: &AppState,
    headers: &HeaderMap,
    slug: &str,
) -> Result<(Pengguna, Kursus), Response> {
    let pengguna = wajib_masuk(pengguna_dari_cookie(state, headers))?;
    let db = state.db.lock().unwrap();
    let Some(kursus) = ambil_kursus_slug(&db, slug) else {
        return Err(pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(&pengguna),
        ));
    };
    if !boleh_isi(&db, &pengguna, &kursus) {
        return Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Forum terkunci",
            "Forum hanya untuk siswa terdaftar, instruktur pemilik, dan admin.",
            Some(&pengguna),
        ));
    }
    Ok((pengguna, kursus))
}

async fn forum_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(slug): UrlPath<String>,
) -> Response {
    let (pengguna, kursus) = match akses_forum(&state, &headers, &slug) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let posts: Vec<(String, String, String, String)> = {
        let db = state.db.lock().unwrap();
        let mut stmt = db
            .prepare(
                "SELECT p.nama,p.role,f.isi,substr(f.dibuat_pada,1,16)
                 FROM forum_post f JOIN pengguna p ON p.id=f.pengguna_id
                 WHERE f.kursus_id=?1 ORDER BY f.id ASC LIMIT 200",
            )
            .unwrap();
        stmt.query_map(params![kursus.id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
    };
    layout(
        &format!("Forum {}", kursus.judul),
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "FORUM KURSUS" }
                h1 { (kursus.judul) }
                p { a.btn.lembut href=(format!("/kursus/{}", kursus.slug)) { "KEMBALI KE KURSUS" } }
                @if posts.is_empty() {
                    p.meta { "Belum ada diskusi. Mulai pertanyaan pertamamu tentang usaha di Samarinda." }
                }
                @for (nama, role, isi, waktu) in &posts {
                    article.kartu.putih.forum-post {
                        p.meta { strong { (nama) } " (" (role) ") • " (format_waktu_id(waktu)) }
                        p { (isi) }
                    }
                }
                form.kotak.lebar method="post" action=(format!("/kursus/{}/forum", kursus.slug)) {
                    (input_csrf(&pengguna))
                    label for="isi" { "Tulis pesan forum (2–2000 karakter)" }
                    textarea #isi name="isi" required minlength="2" maxlength="2000" rows="4" {}
                    p { button.btn type="submit" { "KIRIM KE FORUM" } }
                }
            } }
        },
        "kursus",
    )
    .into_response()
}

async fn forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(slug): UrlPath<String>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let isi = match ambil_teks(&form, "isi", "Pesan forum", 2, 2000) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Pesan tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    let Some(kursus) = ambil_kursus_slug(&db, &slug) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    if !boleh_isi(&db, &pengguna, &kursus) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Forum terkunci",
            "Forum hanya untuk siswa terdaftar, instruktur pemilik, dan admin.",
            Some(&pengguna),
        );
    }
    db.execute(
        "INSERT INTO forum_post(kursus_id,pengguna_id,isi) VALUES(?1,?2,?3)",
        params![kursus.id, pengguna.id, isi],
    )
    .ok();
    Redirect::to(&format!("/kursus/{}/forum", kursus.slug)).into_response()
}

// ---------- kuis PG + essay ber-timer ----------

fn ambil_kuis(conn: &Connection, kuis_id: i64) -> Option<(Kuis, Vec<Soal>, Kursus)> {
    let kuis = conn
        .query_row(
            "SELECT id,kursus_id,judul,deskripsi,nilai_lulus,durasi_menit FROM kuis WHERE id=?1",
            params![kuis_id],
            |r| {
                Ok(Kuis {
                    id: r.get(0)?,
                    kursus_id: r.get(1)?,
                    judul: r.get(2)?,
                    deskripsi: r.get(3)?,
                    nilai_lulus: r.get(4)?,
                    durasi_menit: r.get(5)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten()?;
    let kursus = ambil_kursus_id(conn, kuis.kursus_id)?;
    let mut stmt = conn
        .prepare(
            "SELECT id,pertanyaan,pilihan_a,pilihan_b,pilihan_c,pilihan_d,jenis,poin
             FROM soal WHERE kuis_id=?1 ORDER BY urutan, id",
        )
        .unwrap();
    // Jawaban benar PG sengaja TIDAK diambil di sini agar tidak ke browser.
    let soal = stmt
        .query_map(params![kuis_id], |r| {
            Ok(Soal {
                id: r.get(0)?,
                pertanyaan: r.get(1)?,
                pilihan: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?],
                jenis: r.get(6)?,
                poin: r.get(7)?,
            })
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect();
    Some((kuis, soal, kursus))
}

fn akses_kuis(
    state: &AppState,
    headers: &HeaderMap,
    kuis_id: i64,
) -> Result<(Pengguna, Kuis, Vec<Soal>, Kursus), Response> {
    let pengguna = wajib_masuk(pengguna_dari_cookie(state, headers))?;
    let db = state.db.lock().unwrap();
    let Some((kuis, soal, kursus)) = ambil_kuis(&db, kuis_id) else {
        return Err(pesan_page(
            StatusCode::NOT_FOUND,
            "Kuis tidak ditemukan",
            "Kuis yang kamu cari tidak ada.",
            Some(&pengguna),
        ));
    };
    if !boleh_isi(&db, &pengguna, &kursus) {
        return Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Kuis terkunci",
            "Kuis hanya untuk siswa terdaftar di kursus terbit, instruktur pemilik, dan admin.",
            Some(&pengguna),
        ));
    }
    Ok((pengguna, kuis, soal, kursus))
}

async fn kuis_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
) -> Response {
    let (pengguna, kuis, soal, kursus) = match akses_kuis(&state, &headers, kuis_id) {
        Ok(v) => v,
        Err(r) => return r,
    };
    // Catat waktu mulai (sekali per percobaan; refresh tidak mereset timer).
    let sisa_detik = {
        let db = state.db.lock().unwrap();
        db.execute(
            "INSERT OR IGNORE INTO mulai_kuis(pengguna_id,kuis_id,mulai_epoch) VALUES(?1,?2,?3)",
            params![pengguna.id, kuis_id, epoch_sekarang()],
        )
        .ok();
        let mulai: i64 = db
            .query_row(
                "SELECT mulai_epoch FROM mulai_kuis WHERE pengguna_id=?1 AND kuis_id=?2",
                params![pengguna.id, kuis_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| epoch_sekarang());
        (kuis.durasi_menit * 60 - (epoch_sekarang() - mulai)).max(0)
    };
    let skrip = format!(
        "var sisa={sisa_detik};var el=document.getElementById('sisa-waktu');\
         function tampil(){{var m=Math.floor(sisa/60),d=sisa%60;\
         el.textContent=m+':'+String(d).padStart(2,'0');}}\
         tampil();var t=setInterval(function(){{sisa--;if(sisa<=0){{clearInterval(t);\
         tampil();document.getElementById('form-kuis').requestSubmit();}}else{{tampil();}}}},1000);"
    );
    layout(
        &kuis.judul,
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { (kursus.judul) }
                h1 { (kuis.judul) }
                p { (kuis.deskripsi) " Nilai lulus: " strong { (kuis.nilai_lulus) }
                    ". Durasi: " strong { (kuis.durasi_menit) " menit" } "." }
                p.timer role="timer" aria-label="Sisa waktu kuis" {
                    "Sisa waktu: " strong.angka #sisa-waktu { (sisa_detik / 60) ":" (format!("{:02}", sisa_detik % 60)) }
                }
                form #form-kuis method="post" action=(format!("/kuis/{}", kuis.id)) {
                    (input_csrf(&pengguna))
                    @for (i, s) in soal.iter().enumerate() {
                        fieldset {
                            legend { "Soal " (i + 1)
                                @if s.jenis == "essay" { " (esai, " (s.poin) " poin)" }
                                @else { " (" (s.poin) " poin)" } }
                            p { strong { (s.pertanyaan) } }
                            @if s.jenis == "essay" {
                                label for=(format!("essay_{}", s.id)) { "Jawaban esai kamu" }
                                textarea id=(format!("essay_{}", s.id)) name=(format!("essay_{}", s.id))
                                    maxlength="5000" rows="6" {}
                                p.meta { "Esai dinilai instruktur; hasil akhir menunggu penilaian." }
                            } @else {
                                @for (j, pilihan) in s.pilihan.iter().enumerate() {
                                    @let huruf = ["A", "B", "C", "D"][j];
                                    label.pilihan {
                                        input type="radio" name=(format!("soal_{}", s.id)) value=(huruf);
                                        span { strong { (huruf) ". " } (pilihan) }
                                    }
                                }
                            }
                        }
                    }
                    p { button.btn type="submit" { "KUMPULKAN JAWABAN" } }
                }
                script { (PreEscaped(skrip)) }
            } }
        },
        "kursus",
    )
    .into_response()
}

async fn kuis_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (kuis, soal, kursus) = {
        let db = state.db.lock().unwrap();
        let Some((kuis, soal, kursus)) = ambil_kuis(&db, kuis_id) else {
            return pesan_page(
                StatusCode::NOT_FOUND,
                "Kuis tidak ditemukan",
                "Kuis yang kamu cari tidak ada.",
                Some(&pengguna),
            );
        };
        if !boleh_isi(&db, &pengguna, &kursus) {
            return pesan_page(
                StatusCode::FORBIDDEN,
                "Kuis terkunci",
                "Kuis hanya untuk siswa terdaftar di kursus terbit, instruktur pemilik, dan admin.",
                Some(&pengguna),
            );
        }
        (kuis, soal, kursus)
    };
    // Validasi jawaban essay (panjang) sebelum menilai.
    for s in soal.iter().filter(|s| s.jenis == "essay") {
        if field(&form, &format!("essay_{}", s.id)).chars().count() > 5000 {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Jawaban terlalu panjang",
                "Jawaban esai maksimal 5000 karakter.",
                Some(&pengguna),
            );
        }
    }
    let (nilai, lulus, status, terlambat) = {
        let db = state.db.lock().unwrap();
        // Cek timer: lewat durasi + toleransi 60 detik -> nilai 0.
        let mulai: Option<i64> = db
            .query_row(
                "SELECT mulai_epoch FROM mulai_kuis WHERE pengguna_id=?1 AND kuis_id=?2",
                params![pengguna.id, kuis_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let terlambat = mulai
            .map(|m| epoch_sekarang() - m > kuis.durasi_menit * 60 + 60)
            .unwrap_or(false);
        let total_poin: i64 = soal.iter().map(|s| s.poin).sum();
        let mut poin_pg = 0.0f64;
        if !terlambat {
            let mut stmt = db
                .prepare("SELECT id,jawaban_benar,poin FROM soal WHERE kuis_id=?1 AND jenis='pg'")
                .unwrap();
            let kunci: Vec<(i64, String, i64)> = stmt
                .query_map(params![kuis_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect();
            for (id, benar, poin) in &kunci {
                let jawab = field(&form, &format!("soal_{id}"));
                if ["A", "B", "C", "D"].contains(&jawab) && jawab == benar {
                    poin_pg += *poin as f64;
                }
            }
        }
        let essay_soal: Vec<&Soal> = soal.iter().filter(|s| s.jenis == "essay").collect();
        let essay_poin: Vec<(i64, Option<i64>)> =
            essay_soal.iter().map(|s| (s.poin, None)).collect();
        let (nilai, selesai) = if terlambat {
            (0, true)
        } else {
            hitung_nilai(poin_pg, &essay_poin, total_poin)
        };
        let status = if selesai || terlambat {
            "selesai"
        } else {
            "menunggu"
        };
        let lulus = status == "selesai" && !terlambat && nilai >= kuis.nilai_lulus;
        db.execute(
            "INSERT INTO percobaan_kuis(pengguna_id,kuis_id,nilai,lulus,status,poin_pg,total_poin)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                pengguna.id,
                kuis_id,
                nilai,
                lulus as i64,
                status,
                if terlambat { 0.0 } else { poin_pg },
                total_poin
            ],
        )
        .ok();
        let percobaan_id = db.last_insert_rowid();
        if !terlambat {
            for s in &essay_soal {
                db.execute(
                    "INSERT INTO jawaban_essay(percobaan_id,soal_id,pengguna_id,jawaban)
                     VALUES(?1,?2,?3,?4)",
                    params![
                        percobaan_id,
                        s.id,
                        pengguna.id,
                        field(&form, &format!("essay_{}", s.id)).trim()
                    ],
                )
                .ok();
            }
        }
        // Percobaan selesai dikumpulkan: timer berikutnya mulai segar.
        db.execute(
            "DELETE FROM mulai_kuis WHERE pengguna_id=?1 AND kuis_id=?2",
            params![pengguna.id, kuis_id],
        )
        .ok();
        (nilai, lulus, status.to_string(), terlambat)
    };
    layout(
        "Hasil Kuis",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Hasil: " (kuis.judul) }
                @if terlambat {
                    div.galat role="alert" { "Waktu pengerjaan melewati durasi " (kuis.durasi_menit)
                        " menit (toleransi 60 detik), jadi percobaan ini bernilai " strong.angka { "0" } "." }
                } @else if status == "menunggu" {
                    div.sukses role="status" { "Jawaban terkumpul. Nilai sementara pilihan ganda: "
                        strong.angka { (nilai) } ". Status: menunggu penilaian essay oleh instruktur." }
                } @else if lulus {
                    div.sukses role="status" { "Selamat, kamu lulus dengan nilai " strong.angka { (nilai) } "." }
                } @else {
                    div.galat role="status" { "Nilaimu " strong.angka { (nilai) } ". Pelajari lagi materinya, lalu coba lagi." }
                }
                p.aksi {
                    a.btn href=(format!("/kuis/{}/hasil", kuis.id)) { "LIHAT HASILKU" }
                    a.btn.lembut href=(format!("/kursus/{}", kursus.slug)) { "KEMBALI KE KURSUS" }
                    a.btn.gelap href="/dashboard" { "DASBOR" }
                }
            } }
        },
        "kursus",
    )
    .into_response()
}

async fn kuis_hasil(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
) -> Response {
    let (pengguna, kuis, _soal, kursus) = match akses_kuis(&state, &headers, kuis_id) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (percobaan, essay) = {
        let db = state.db.lock().unwrap();
        let percobaan: Vec<(i64, i64, bool, String, String)> = {
            let mut stmt = db
                .prepare(
                    "SELECT id,nilai,lulus,status,substr(dibuat_pada,1,16)
                     FROM percobaan_kuis WHERE pengguna_id=?1 AND kuis_id=?2 ORDER BY id DESC",
                )
                .unwrap();
            stmt.query_map(params![pengguna.id, kuis_id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get::<_, i64>(2)? != 0,
                    r.get(3)?,
                    r.get(4)?,
                ))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        let essay: Vec<(String, String, Option<i64>, String)> = {
            let mut stmt = db
                .prepare(
                    "SELECT s.pertanyaan,je.jawaban,je.nilai,je.umpan_balik
                     FROM jawaban_essay je JOIN soal s ON s.id=je.soal_id
                     JOIN percobaan_kuis pk ON pk.id=je.percobaan_id
                     WHERE je.pengguna_id=?1 AND pk.kuis_id=?2 ORDER BY je.id DESC",
                )
                .unwrap();
            stmt.query_map(params![pengguna.id, kuis_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        (percobaan, essay)
    };
    layout(
        &format!("Hasil {}", kuis.judul),
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Hasilku: " (kuis.judul) }
                @if percobaan.is_empty() {
                    p { "Kamu belum pernah mengerjakan kuis ini." }
                } @else {
                    div.grid {
                        @for (_id, nilai, lulus, status, waktu) in &percobaan {
                            article.kartu.putih {
                                p.meta { (format_waktu_id(waktu)) }
                                @if status == "menunggu" {
                                    p { "Status: " strong { "menunggu penilaian esai" }
                                        " (nilai sementara " strong.angka { (nilai) } ")" }
                                } @else if *lulus {
                                    p.sukses { "Lulus dengan nilai " strong.angka { (nilai) } }
                                } @else {
                                    p.galat { "Nilai " strong.angka { (nilai) } ", belum lulus (batas " (kuis.nilai_lulus) ")." }
                                }
                            }
                        }
                    }
                }
                @if !essay.is_empty() {
                    h2 { "Jawaban Esai & Umpan Balik" }
                    @for (pertanyaan, jawaban, nilai, umpan) in &essay {
                        article.kartu.putih.forum-post {
                            h3 { (pertanyaan) }
                            p { (jawaban) }
                            @if let Some(n) = nilai {
                                p.sukses { "Nilai esai: " strong.angka { (n) } "/100" }
                                @if !umpan.is_empty() { p { "Umpan balik instruktur: " (umpan) } }
                            } @else {
                                p.meta { "Belum dinilai instruktur." }
                            }
                        }
                    }
                }
                p.aksi {
                    a.btn href=(format!("/kuis/{}", kuis.id)) { "KERJAKAN LAGI" }
                    a.btn.lembut href=(format!("/kursus/{}", kursus.slug)) { "KEMBALI KE KURSUS" }
                }
            } }
        },
        "kursus",
    )
    .into_response()
}

// ---------- praktik misi & API progres game ----------

#[derive(Deserialize)]
struct QueryPraktik {
    misi: Option<String>,
}

fn ambil_misi_slug(conn: &Connection, slug: &str) -> Option<Misi> {
    conn.query_row(
        "SELECT id,slug,judul,instruksi,ruangan,hadiah,materi_id FROM misi WHERE slug=?1",
        params![slug],
        |r| {
            Ok(Misi {
                id: r.get(0)?,
                slug: r.get(1)?,
                judul: r.get(2)?,
                instruksi: r.get(3)?,
                ruangan: r.get(4)?,
                hadiah: r.get(5)?,
                materi_id: r.get(6)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

/// Muat data misi/ekonomi untuk halaman Praktik dan Panduan Praktik
/// (dipakai bersama agar tidak terduplikasi). Mengembalikan misi
/// terpilih (query), semua misi, id misi selesai milik pengguna, dan
/// ringkasan ekonomi — atau halaman galat bila slug tidak valid.
fn data_praktik(
    state: &AppState,
    pengguna: &Pengguna,
    query: &QueryPraktik,
) -> Result<(Option<Misi>, Vec<Misi>, Vec<i64>, Option<RingkasanEkonomi>), Response> {
    let db = state.db.lock().unwrap();
    let pilihan = match &query.misi {
        Some(slug) => {
            if !pola_slug_valid(slug) {
                return Err(pesan_page(
                    StatusCode::BAD_REQUEST,
                    "Misi tidak valid",
                    "Slug misi tidak valid.",
                    Some(pengguna),
                ));
            }
            match ambil_misi_slug(&db, slug) {
                Some(m) => Some(m),
                None => {
                    return Err(pesan_page(
                        StatusCode::NOT_FOUND,
                        "Misi tidak ditemukan",
                        "Misi yang kamu cari tidak ada.",
                        Some(pengguna),
                    ))
                }
            }
        }
        None => None,
    };
    let semua: Vec<Misi> = {
        let mut stmt = db
            .prepare(
                "SELECT id,slug,judul,instruksi,ruangan,hadiah,materi_id FROM misi ORDER BY id",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok(Misi {
                id: r.get(0)?,
                slug: r.get(1)?,
                judul: r.get(2)?,
                instruksi: r.get(3)?,
                ruangan: r.get(4)?,
                hadiah: r.get(5)?,
                materi_id: r.get(6)?,
            })
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
    };
    let selesai: Vec<i64> = {
        let mut stmt = db
            .prepare("SELECT misi_id FROM progres_game WHERE pengguna_id=?1")
            .unwrap();
        stmt.query_map(params![pengguna.id], |r| r.get(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
    };
    let ekonomi = ambil_ekonomi(&db, pengguna.id);
    Ok((pilihan, semua, selesai, ekonomi))
}

async fn praktik(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<QueryPraktik>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (misi_pilihan, semua_misi, selesai_ids, _ekonomi) =
        match data_praktik(&state, &pengguna, &query) {
            Ok(d) => d,
            Err(r) => return r,
        };
    // Avatar tervalidasi daftar putih diteruskan ke game:
    // ?avatar=<warna>-<aksesori>-<topi> (mis. hijau-kacamata-topi-anyaman).
    let avatar_param = pengguna.avatar.parameter();
    // Status selesai dari server + namespace pengguna diteruskan ke game:
    // reload tidak memberi hadiah lokal dobel dan simpanan antar akun
    // di browser yang sama tidak tercampur.
    let selesai_param: String = semua_misi
        .iter()
        .map(|m| {
            if selesai_ids.contains(&m.id) {
                '1'
            } else {
                '0'
            }
        })
        .collect();
    let src_game = match &misi_pilihan {
        Some(m) => format!(
            "/game/index.html?misi={}&avatar={}&selesai={}&pengguna=u{}",
            m.slug, avatar_param, selesai_param, pengguna.id
        ),
        None => format!(
            "/game/index.html?avatar={avatar_param}&selesai={selesai_param}&pengguna=u{}",
            pengguna.id
        ),
    };
    layout(
        "Praktik Simulasi",
        Some(&pengguna),
        html! {
            div.bilah-game {
                a.btn.lembut href="/dashboard" { "← DASBOR" }
                span.judul-game {
                    "PRAKTIK SIMULASI • "
                    @if let Some(m) = &misi_pilihan {
                        (m.judul)
                    } @else {
                        "Entrepreneur World"
                    }
                    " • " span.aktif-tanda { "AKTIF" }
                }
                div.aksi {
                    button.btn type="button" id="tombol-layar-penuh" { "LAYAR PENUH" }
                    a.btn.gelap href=(format!("/praktik/panduan{}",
                        match &misi_pilihan {
                            Some(m) => format!("?misi={}", m.slug),
                            None => String::new(),
                        }))
                    {
                        "PANDUAN"
                    }
                }
            }
            div.petunjuk-putar role="note" {
                "Putar HP ke landscape untuk layar game terluas. Di portrait game tetap bisa dimainkan."
            }
            div.area-game #area-game {
                div.bingkai-game {
                    iframe src=(src_game) title="Entrepreneur World, dunia simulasi bisnis 3D"
                        loading="lazy" allow="fullscreen" allowfullscreen {}
                }
            }
            script { (PreEscaped(SKRIP_JEMBATAN_GAME)) }
            script { (PreEscaped(SKRIP_LAYAR_PENUH)) }
        },
        "praktik",
    )
    .into_response()
}

/// /praktik/panduan — penjelasan misi, panduan kontrol, dan ringkasan
/// ekonomi di halaman TERPISAH, agar halaman /praktik hanya berisi
/// game layar penuh (tidak menutupi game, tidak melelahkan di HP).
async fn praktik_panduan(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<QueryPraktik>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (misi_pilihan, semua_misi, selesai_ids, ekonomi) =
        match data_praktik(&state, &pengguna, &query) {
            Ok(d) => d,
            Err(r) => return r,
        };
    layout(
        "Panduan Praktik",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Panduan Praktik Simulasi" }
                p.teks-penjelasan {
                    "Halaman ini berisi penjelasan misi, panduan kontrol, dan ringkasan ekonomi "
                    "Entrepreneur World — sengaja dipisah dari layar game agar tidak menutupi arena. "
                    "Gerak dengan WASD/panah atau joystick sentuh, putar kamera dengan Q/E atau geser "
                    "sisi lawan joystick, lompat dengan Space/LOMPAT, interaksi dengan F/INTERAKSI. "
                    "Menu game (MENU/Esc) berisi Lanjut Main, Peta, Avatar, Usaha, Chat, Pengaturan, "
                    "dan Kembali ke Dashboard LMS."
                }
                p { a.btn.lembut href="/praktik" { "← KEMBALI KE GAME" } " " a.btn href="/dashboard" { "DASBOR" } }
                @if let Some(m) = &misi_pilihan {
                    div.kartu.putih {
                        h3 { (m.judul) }
                        p { strong { "Ruangan: " (nama_ruangan_id(&m.ruangan)) } " • Hadiah lencana: " (m.hadiah) " EW Coin" }
                        p.teks-penjelasan { (m.instruksi) }
                        @if selesai_ids.contains(&m.id) {
                            p.sukses role="status" { "Misi ini sudah kamu selesaikan. Lencana tersimpan di dasbor." }
                        }
                        p { a.btn href=(format!("/praktik?misi={}", m.slug)) { "MULAI MISI" } }
                    }
                } @else {
                    p.teks-penjelasan {
                        "Halo " (pengguna.nama) ", kelilingi plaza blok, temui NPC, kumpulkan EW Coin, "
                        "dan selesaikan misi praktik. Avatarmu: " (pengguna.avatar.ringkasan()) ". "
                        a href="/profil#avatar" { "Ubah avatar di profil" }
                        "."
                    }
                }
                h2.jarak-atas { "Misi Praktik" }
                div.grid {
                    @for m in &semua_misi {
                        article.kartu {
                            @if selesai_ids.contains(&m.id) { span.badge { "SELESAI" } }
                            h3 { (m.judul) }
                            p.meta { (nama_ruangan_id(&m.ruangan)) " — hadiah " (format_angka_id(m.hadiah)) " EW Coin" }
                            p.teks-penjelasan { (m.instruksi) }
                            p { a.btn href=(format!("/praktik?misi={}", m.slug)) { "MULAI MISI" } }
                        }
                    }
                }
                (bagian_ekonomi(ekonomi.as_ref()))
                p.meta { "Lencana dan hadiah misi hanya permainan berpoin; tidak memengaruhi nilai kuis atau sertifikat." }
                p { a.btn.lembut href="/dashboard" { "KEMBALI KE DASBOR" } }
            } }
        },
        "praktik",
    )
    .into_response()
}

// ---------- API lintas-perangkat: SATU akun untuk website, APK, EXE ----------

#[derive(Serialize)]
struct ApiPenggunaBalas {
    id: i64,
    nama: String,
    email: String,
    avatar: String,
}

#[derive(Deserialize)]
struct ApiMasukReq {
    email: String,
    kata_sandi: String,
}

#[derive(Serialize)]
struct ApiMasukBalas {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pesan: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pengguna: Option<ApiPenggunaBalas>,
}

fn balas_masuk(status: StatusCode, pesan: &str) -> Response {
    let mut resp = Json(ApiMasukBalas {
        ok: false,
        pesan: Some(pesan.to_owned()),
        token: None,
        pengguna: None,
    })
    .into_response();
    *resp.status_mut() = status;
    resp
}

fn api_pengguna_balas(p: &Pengguna) -> ApiPenggunaBalas {
    ApiPenggunaBalas {
        id: p.id,
        nama: p.nama.clone(),
        email: p.email.clone(),
        avatar: p.avatar.parameter(),
    }
}

/// POST /api/masuk — login JSON untuk APK/EXE/shell aplikasi.
/// Mengembalikan token sesi yang SAMA dengan sesi cookie website
/// (tabel sesi tunggal): satu akun, satu sesi lintas-perangkat.
/// Tanpa penjaga Origin (pra-autentikasi, dibatasi laju per IP+email).
async fn api_masuk(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ApiMasukReq>,
) -> Response {
    let email = body.email.trim().to_lowercase();
    let ip = ip_klien(&state, &headers, alamat);
    if !batas_lolos(
        &state,
        &[
            ("masuk-api", ip.clone(), 60, 300),
            ("masuk-api-email", format!("{ip}:{email}"), 10, 300),
        ],
    ) {
        return balas_masuk(
            StatusCode::TOO_MANY_REQUESTS,
            "Terlalu banyak percobaan masuk. Tunggu beberapa menit.",
        );
    }
    let kata_sandi = body.kata_sandi.trim();
    if !email_valid(&email) || kata_sandi.is_empty() || kata_sandi.len() > 128 {
        return balas_masuk(StatusCode::UNAUTHORIZED, "Email atau kata sandi salah.");
    }
    let hasil = {
        let db = state.db.lock().unwrap();
        db.query_row(
            "SELECT id,kata_sandi_hash FROM pengguna WHERE email=?1",
            params![email],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let Some((pengguna_id, hash)) = hasil else {
        return balas_masuk(StatusCode::UNAUTHORIZED, "Email atau kata sandi salah.");
    };
    let Ok(parsed) = PasswordHash::new(&hash) else {
        return balas_masuk(StatusCode::UNAUTHORIZED, "Email atau kata sandi salah.");
    };
    if Argon2::default()
        .verify_password(kata_sandi.as_bytes(), &parsed)
        .is_err()
    {
        return balas_masuk(StatusCode::UNAUTHORIZED, "Email atau kata sandi salah.");
    }
    let token = buat_sesi(&state, pengguna_id);
    let Some(pengguna) = pengguna_dari_token(&state, &token) else {
        return balas_masuk(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat sesi.");
    };
    Json(ApiMasukBalas {
        ok: true,
        pesan: None,
        token: Some(token),
        pengguna: Some(api_pengguna_balas(&pengguna)),
    })
    .into_response()
}

#[derive(Serialize)]
struct ApiBadgeBalas {
    slug: String,
    judul: String,
    ruangan: String,
    hadiah: i64,
}

#[derive(Serialize)]
struct ApiEkonomiDasbor {
    koin: i64,
    nilai_usaha: i64,
    misi_harian_selesai: i64,
    diperbarui_pada: String,
}

#[derive(Serialize)]
struct ApiDasborBalas {
    ok: bool,
    pengguna: ApiPenggunaBalas,
    ekonomi: Option<ApiEkonomiDasbor>,
    inventaris: Vec<i64>,
    badges: Vec<ApiBadgeBalas>,
    misi_selesai: Vec<String>,
    metaverse: ApiMetaverseDasbor,
}

/// Ringkasan dunia bersama untuk dasbor: pemain online + aktivitas
/// misi kelompok terakhir pemain ini (reward masuk akun masing-masing).
#[derive(Serialize)]
struct ApiMetaverseDasbor {
    online: usize,
    daftar: Vec<String>,
    kelompok: Vec<String>,
}

/// GET /api/dasbor — ringkasan untuk layar dasbor APK/EXE/shell:
/// identitas, koin, inventaris, badge, dan misi yang sudah selesai.
/// Menerima Bearer (APK/EXE) ATAU cookie (website) — data yang sama.
async fn api_dasbor(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some((pengguna, _)) = pengguna_dari_auth(&state, &headers) else {
        #[derive(Serialize)]
        struct ApiGalat {
            ok: bool,
            pesan: String,
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiGalat {
                ok: false,
                pesan: "Sesi berakhir.".to_owned(),
            }),
        )
            .into_response();
    };
    // Baca hub dunia bersama SEBELUM kunci db (urutan kunci tetap:
    // hub → db; jangan dibalik agar tidak deadlock dengan sesi WS).
    let (metaverse_online, metaverse_daftar) = {
        let hub = state.metaverse.lock().unwrap();
        (hub.online(), hub.nama_online())
    };
    let db = state.db.lock().unwrap();
    let ekonomi = ambil_ekonomi(&db, pengguna.id).map(|e| ApiEkonomiDasbor {
        koin: e.koin,
        nilai_usaha: e.nilai_usaha,
        misi_harian_selesai: e.misi_harian_selesai,
        diperbarui_pada: e.diperbarui_pada,
    });
    let inventaris = ambil_inventaris(&db, pengguna.id);
    let badges = {
        let mut stmt = db
            .prepare(
                "SELECT m.slug,m.judul,m.ruangan,pg.hadiah FROM progres_game pg
                 JOIN misi m ON m.id=pg.misi_id WHERE pg.pengguna_id=?1 ORDER BY pg.id",
            )
            .unwrap();
        stmt.query_map(params![pengguna.id], |r| {
            Ok(ApiBadgeBalas {
                slug: r.get(0)?,
                judul: r.get(1)?,
                ruangan: r.get(2)?,
                hadiah: r.get(3)?,
            })
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>()
    };
    let misi_selesai = {
        let mut stmt = db
            .prepare(
                "SELECT m.slug FROM progres_game pg JOIN misi m ON m.id=pg.misi_id
                 WHERE pg.pengguna_id=?1 ORDER BY pg.id",
            )
            .unwrap();
        stmt.query_map(params![pengguna.id], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>()
    };
    let kelompok: Vec<String> = {
        let mut stmt = db
            .prepare(
                "SELECT event_id FROM kelompok_event WHERE pengguna_id=?1
                 ORDER BY dibuat_pada DESC LIMIT 5",
            )
            .unwrap();
        stmt.query_map(params![pengguna.id], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
    };
    Json(ApiDasborBalas {
        ok: true,
        pengguna: api_pengguna_balas(&pengguna),
        ekonomi,
        inventaris,
        badges,
        misi_selesai,
        metaverse: ApiMetaverseDasbor {
            online: metaverse_online,
            daftar: metaverse_daftar,
            kelompok,
        },
    })
    .into_response()
}

/// Preflight CORS untuk /api/* (klien lintas-asal: shell APK saat
/// memakai basis API absolut, harness uji). Respons final tetap
/// divalidasi server (Origin untuk cookie, Bearer untuk aplikasi).
async fn api_preflight() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

fn sematkan_cors(h: &mut HeaderMap, asal: &str) {
    if let Ok(v) = HeaderValue::from_str(asal) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, Content-Type, X-EW-Event, X-EW-Body"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
}

/// Lapisan CORS ringan: bila Origin ada, cantumkan header CORS agar
/// klien lintas-asal (shell/harness) bisa MEMBACA respons. Keamanan
/// tetap di handler: cookie lintas-asal ditolak penjaga Origin;
/// Bearer wajib membawa token sendiri. Tidak ada
/// Access-Control-Allow-Credentials — cookie lintas-asal memang tidak
/// didukung.
async fn cors_api(req: Request<Body>, next: Next) -> Response {
    let asal = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_owned());
    if req.method() == axum::http::Method::OPTIONS {
        let mut resp: Response = Response::new(Body::empty());
        *resp.status_mut() = StatusCode::NO_CONTENT;
        if let Some(a) = &asal {
            sematkan_cors(resp.headers_mut(), a);
        }
        return resp;
    }
    let mut resp = next.run(req).await;
    if let Some(a) = &asal {
        sematkan_cors(resp.headers_mut(), a);
    }
    resp
}

fn ambil_inventaris(conn: &Connection, pengguna_id: i64) -> Vec<i64> {
    conn.query_row(
        "SELECT inv0,inv1,inv2,inv3,inv4 FROM inventaris WHERE pengguna_id=?1",
        params![pengguna_id],
        |r| Ok(vec![r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or_else(|| vec![0, 0, 0, 0, 0])
}

#[derive(Deserialize)]
struct ApiProgres {
    misi: String,
    event_id: String,
}

#[derive(Serialize)]
struct ApiProgresBalas {
    ok: bool,
    duplikat: bool,
    hadiah: i64,
}

fn balas_api(status: StatusCode, ok: bool, duplikat: bool, hadiah: i64) -> Response {
    let mut resp = Json(ApiProgresBalas {
        ok,
        duplikat,
        hadiah,
    })
    .into_response();
    *resp.status_mut() = status;
    resp
}

async fn api_progres_game(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ApiProgres>,
) -> Response {
    let Some((pengguna, via_bearer)) = pengguna_dari_auth(&state, &headers) else {
        return balas_api(StatusCode::UNAUTHORIZED, false, false, 0);
    };
    let header_event_ok = headers
        .get("x-ew-event")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == "1")
        .unwrap_or(false);
    // Origin wajib sama hanya untuk cookie; klien Bearer (APK/EXE)
    // membawa token sendiri sehingga lolos tanpa syarat Origin.
    if !header_event_ok || (!via_bearer && !origin_ok(&headers)) {
        return balas_api(StatusCode::FORBIDDEN, false, false, 0);
    }
    if !pola_slug_valid(&body.misi) || !pola_event_valid(&body.event_id) {
        return balas_api(StatusCode::BAD_REQUEST, false, false, 0);
    }
    if !batas_lolos(&state, &[("api-game", pengguna.id.to_string(), 60, 60)]) {
        return balas_api(StatusCode::TOO_MANY_REQUESTS, false, false, 0);
    }
    let db = state.db.lock().unwrap();
    let Some(misi) = ambil_misi_slug(&db, &body.misi) else {
        return balas_api(StatusCode::NOT_FOUND, false, false, 0);
    };
    // Urutan misi ditegakkan server juga: misi lanjutan ditolak bila
    // misi sebelumnya belum selesai (kecuali misi ini sudah tercatat).
    let sudah = ada_baris(
        &db,
        "SELECT 1 FROM progres_game WHERE pengguna_id=?1 AND misi_id=?2",
        &[
            &pengguna.id as &dyn rusqlite::ToSql,
            &misi.id as &dyn rusqlite::ToSql,
        ],
    );
    if !sudah {
        let prasyarat_belum: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM misi m WHERE m.id < ?2 AND NOT EXISTS
                 (SELECT 1 FROM progres_game p WHERE p.pengguna_id=?1 AND p.misi_id=m.id)",
                params![pengguna.id, misi.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if prasyarat_belum > 0 {
            return balas_api(StatusCode::CONFLICT, false, false, 0);
        }
    }
    // Idempoten: UNIQUE(pengguna,event_id) dan hadiah sekali per misi
    // UNIQUE(pengguna,misi_id) di tabel progres_game.
    match db.execute(
        "INSERT INTO progres_game(pengguna_id,misi_id,event_id,hadiah) VALUES(?1,?2,?3,?4)",
        params![pengguna.id, misi.id, body.event_id, misi.hadiah],
    ) {
        Ok(_) => {
            notifikasi(
                &db,
                pengguna.id,
                "Lencana misi praktik diraih",
                &format!(
                    "Kamu menyelesaikan \"{}\" di {} dan mendapat {} EW Coin.",
                    misi.judul,
                    nama_ruangan_id(&misi.ruangan),
                    format_angka_id(misi.hadiah)
                ),
            );
            // Koin di SATU database ikut bertambah saat misi selesai
            // (bila ringkasan ekonomi sudah pernah tersinkron). Nilai
            // berikutnya dari game selalu absolut (termasuk hadiah ini),
            // jadi ringkasan berikutnya menstabilkan — bukan menggandakan.
            db.execute(
                "UPDATE ringkasan_ekonomi SET koin=koin+?2,
                     diperbarui_pada=CURRENT_TIMESTAMP
                 WHERE pengguna_id=?1",
                params![pengguna.id, misi.hadiah],
            )
            .ok();
            balas_api(StatusCode::OK, true, false, misi.hadiah)
        }
        Err(_) => {
            let duplikat = ada_baris(
                &db,
                "SELECT 1 FROM progres_game WHERE pengguna_id=?1 AND (event_id=?2 OR misi_id=?3)",
                &[
                    &pengguna.id as &dyn rusqlite::ToSql,
                    &body.event_id as &dyn rusqlite::ToSql,
                    &misi.id as &dyn rusqlite::ToSql,
                ],
            );
            if duplikat {
                balas_api(StatusCode::OK, true, true, 0)
            } else {
                balas_api(StatusCode::INTERNAL_SERVER_ERROR, false, false, 0)
            }
        }
    }
}

/// Jembatan postMessage iframe game -> API LMS (same-origin saja).
/// Menerima event misi selesai, ringkasan ekonomi, dan avatar dari
/// game WASM. Semua pesan lewat antrean offline sementara (localStorage
/// halaman praktik): gagal/koneksi putus -> coba lagi otomatis saat
/// load ulang / event online. Inventaris game ikut diteruskan.
const SKRIP_JEMBATAN_GAME: &str = r#"
var EW_KUNCI_ANTRE_INDUK = 'ew-antre-induk-v1';
function ewAntreInduk() {
  try {
    var a = JSON.parse(window.localStorage.getItem(EW_KUNCI_ANTRE_INDUK) || '[]');
    return Array.isArray(a) ? a : [];
  } catch (e) { return []; }
}
function ewSimpanAntreInduk(a) {
  try { window.localStorage.setItem(EW_KUNCI_ANTRE_INDUK, JSON.stringify(a.slice(-30))); } catch (e) {}
}
var ewIndukKirim = false;
function ewKirimAntreInduk() {
  if (ewIndukKirim) return;
  var antre = ewAntreInduk();
  if (!antre.length) return;
  ewIndukKirim = true;
  var item = antre[0];
  fetch(item.url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-EW-Event': '1' },
    credentials: 'same-origin',
    body: JSON.stringify(item.isi)
  }).then(function (r) {
    return r.json().catch(function () { return null; }).then(function (j) {
      // 409 = misi prasyarat belum selesai: tetap di antrean.
      if (r.ok) {
        ewSimpanAntreInduk(ewAntreInduk().slice(1));
        if (item.ui === 'ekonomi') {
          var el = document.getElementById('ringkasan-ekonomi');
          if (el && j && j.ok) {
            el.textContent = 'EW Coin: ' + j.koin.toLocaleString('id-ID') +
              ' - Nilai usaha: ' + j.nilai_usaha.toLocaleString('id-ID') +
              ' - Misi harian selesai: ' + j.misi_harian_selesai.toLocaleString('id-ID') +
              ' (ringkasan praktik, bukan nilai resmi)';
          }
        }
      } else if (r.status !== 409) {
        // Galat sementara (offline/server sibuk): buang bila ditolak
        // permanen (400/401/403), simpan bila5xx agar dicoba lagi.
        if (r.status >= 400 && r.status < 500 && r.status !== 429) {
          ewSimpanAntreInduk(ewAntreInduk().slice(1));
        }
      }
    });
  }).catch(function () {
    /* offline: item tetap di antrean, coba lagi nanti */
  }).finally(function () {
    ewIndukKirim = false;
    if (ewAntreInduk().length) { window.setTimeout(ewKirimAntreInduk, 15000); }
  });
}
function ewTundaInduk(url, isi, ui) {
  var antre = ewAntreInduk();
  antre.push({ url: url, isi: isi, ui: ui || null });
  ewSimpanAntreInduk(antre);
  ewKirimAntreInduk();
}
window.addEventListener('online', ewKirimAntreInduk);
window.addEventListener('message', function (e) {
  if (e.origin !== window.location.origin) return;
  var d = e.data;
  if (!d || typeof d !== 'object') return;
  if (d.tipe === 'kembali-dashboard') {
    window.location.href = '/dashboard';
    return;
  }
  if (d.tipe === 'ringkasan-ekonomi') {
    if (typeof d.event_id !== 'string') return;
    var koin = Number(d.koin), nilai = Number(d.nilai_usaha), misi = Number(d.misi_harian_selesai);
    if (!isFinite(koin) || !isFinite(nilai) || !isFinite(misi)) return;
    var isi = {
      event_id: d.event_id, koin: Math.trunc(koin),
      nilai_usaha: Math.trunc(nilai), misi_harian_selesai: Math.trunc(misi)
    };
    if (Array.isArray(d.inventaris) && d.inventaris.length === 5) {
      isi.inventaris = d.inventaris.map(function (x) { return Math.trunc(Number(x)) || 0; });
    }
    ewTundaInduk('/api/ringkasan-ekonomi', isi, 'ekonomi');
  } else if (d.tipe === 'avatar-berubah') {
    if (typeof d.avatar !== 'string' || d.avatar.length > 64) return;
    ewTundaInduk('/api/avatar', { avatar: d.avatar });
  } else if (d.tipe === 'misi-selesai' || d.tipe === 'progres-game' || d.tipe === 'misi') {
    var slug = d.misi || d.slug;
    if (typeof slug !== 'string' || typeof d.event_id !== 'string') return;
    ewTundaInduk('/api/progres-game', { misi: slug, event_id: d.event_id });
  }
});
ewKirimAntreInduk();
"#;

/// Layar penuh area game + kunci orientasi landscape bila tersedia.
/// Tombol `#tombol-layar-penuh` meminta fullscreen pada `#area-game`;
/// di HP Android juga mencoba kunci landscape (abaikan bila ditolak).
const SKRIP_LAYAR_PENUH: &str = r#"
(function(){
  var area=document.getElementById('area-game');
  var tombol=document.getElementById('tombol-layar-penuh');
  if(!area||!tombol)return;
  tombol.addEventListener('click',function(){
    try{
      if(document.fullscreenElement){document.exitFullscreen();}
      else if(area.requestFullscreen){area.requestFullscreen().catch(function(){});}
      else if(area.webkitRequestFullscreen){area.webkitRequestFullscreen();}
      try{
        var p=document.fullscreenElement?document.fullscreenElement.requestPointerLock:null;
        void p;
      }catch(e){}
      try{
        if(screen.orientation&&screen.orientation.lock){screen.orientation.lock('landscape').catch(function(){});}
      }catch(e){}
    }catch(e){}
  });
  document.addEventListener('fullscreenchange',function(){
    tombol.textContent=document.fullscreenElement?'KELUAR PENUH':'LAYAR PENUH';
  });
})();
"#;

#[derive(Serialize)]
struct ApiAvatarBalas {
    ok: bool,
    avatar: String,
}

#[derive(Deserialize)]
struct ApiAvatar {
    avatar: String,
}

/// POST /api/avatar - simpan pilihan panel avatar game ke profil pengguna.
/// Wajib login + header X-EW-Event + Origin sama; nilai daftar putih saja.
async fn api_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ApiAvatar>,
) -> Response {
    let Some((pengguna, via_bearer)) = pengguna_dari_auth(&state, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiAvatarBalas {
                ok: false,
                avatar: String::new(),
            }),
        )
            .into_response();
    };
    let header_ok = headers
        .get("x-ew-event")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == "1")
        .unwrap_or(false);
    if !header_ok || (!via_bearer && !origin_ok(&headers)) {
        return (
            StatusCode::FORBIDDEN,
            Json(ApiAvatarBalas {
                ok: false,
                avatar: String::new(),
            }),
        )
            .into_response();
    }
    let Some(avatar) = Avatar::dari_parameter(body.avatar.trim()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiAvatarBalas {
                ok: false,
                avatar: String::new(),
            }),
        )
            .into_response();
    };
    let db = state.db.lock().unwrap();
    match db.execute(
        "UPDATE pengguna SET avatar_pakaian=?1,avatar_aksesori=?2,avatar_topi=?3 WHERE id=?4",
        params![avatar.pakaian, avatar.aksesori, avatar.topi, pengguna.id],
    ) {
        Ok(_) => Json(ApiAvatarBalas {
            ok: true,
            avatar: avatar.parameter(),
        })
        .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiAvatarBalas {
                ok: false,
                avatar: String::new(),
            }),
        )
            .into_response(),
    }
}

#[derive(Clone)]
struct RingkasanEkonomi {
    koin: i64,
    nilai_usaha: i64,
    misi_harian_selesai: i64,
    diperbarui_pada: String,
}

fn ambil_ekonomi(conn: &Connection, pengguna_id: i64) -> Option<RingkasanEkonomi> {
    conn.query_row(
        "SELECT koin,nilai_usaha,misi_harian_selesai,substr(diperbarui_pada,1,16)
         FROM ringkasan_ekonomi WHERE pengguna_id=?1",
        params![pengguna_id],
        |r| {
            Ok(RingkasanEkonomi {
                koin: r.get(0)?,
                nilai_usaha: r.get(1)?,
                misi_harian_selesai: r.get(2)?,
                diperbarui_pada: r.get(3)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

fn bagian_ekonomi(ekonomi: Option<&RingkasanEkonomi>) -> Markup {
    html! {
        h2 { "Ringkasan Ekonomi Praktik" }
        article.kartu.putih {
            @if let Some(e) = ekonomi {
                p #ringkasan-ekonomi {
                    "EW Coin: " strong.angka { (format_angka_id(e.koin)) }
                    " • Nilai usaha: " strong.angka { (format_angka_id(e.nilai_usaha)) }
                    " • Misi harian selesai: " strong.angka { (format_angka_id(e.misi_harian_selesai)) }
                    " (ringkasan praktik, bukan nilai resmi)"
                }
                p.meta { "Terakhir diperbarui dari game: " (format_waktu_id(&e.diperbarui_pada)) }
            } @else {
                p #ringkasan-ekonomi.meta {
                    "Belum ada ringkasan ekonomi dari Entrepreneur World. Mainkan praktik untuk mengisinya; ini bukan nilai resmi."
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct ApiEkonomi {
    event_id: String,
    koin: i64,
    nilai_usaha: i64,
    misi_harian_selesai: i64,
    /// 5 slot inventaris game (barang dagangan). Opsional agar klien
    /// lama tetap kompatibel; bila dikirim wajib len 5 dan wajar.
    #[serde(default)]
    inventaris: Option<Vec<i64>>,
}

#[derive(Serialize)]
struct ApiEkonomiBalas {
    ok: bool,
    duplikat: bool,
    koin: i64,
    nilai_usaha: i64,
    misi_harian_selesai: i64,
}

fn balas_ekonomi(
    status: StatusCode,
    ok: bool,
    duplikat: bool,
    e: Option<&RingkasanEkonomi>,
) -> Response {
    let mut resp = Json(ApiEkonomiBalas {
        ok,
        duplikat,
        koin: e.map(|e| e.koin).unwrap_or(0),
        nilai_usaha: e.map(|e| e.nilai_usaha).unwrap_or(0),
        misi_harian_selesai: e.map(|e| e.misi_harian_selesai).unwrap_or(0),
    })
    .into_response();
    *resp.status_mut() = status;
    resp
}

/// POST /api/ringkasan-ekonomi — idempoten per (pengguna, event_id):
/// event yang sama tidak memperbarui ringkasan dua kali.
async fn api_ringkasan_ekonomi(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ApiEkonomi>,
) -> Response {
    let Some((pengguna, via_bearer)) = pengguna_dari_auth(&state, &headers) else {
        return balas_ekonomi(StatusCode::UNAUTHORIZED, false, false, None);
    };
    let header_event_ok = headers
        .get("x-ew-event")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == "1")
        .unwrap_or(false);
    // Origin wajib sama hanya untuk cookie; Bearer (APK/EXE) lolos.
    if !header_event_ok || (!via_bearer && !origin_wajib_ok(&headers)) {
        return balas_ekonomi(StatusCode::FORBIDDEN, false, false, None);
    }
    if !batas_lolos(&state, &[("api-game", pengguna.id.to_string(), 60, 60)]) {
        return balas_ekonomi(StatusCode::TOO_MANY_REQUESTS, false, false, None);
    }
    let angka_wajar = (0..=1_000_000).contains(&body.koin)
        && (0..=10_000_000).contains(&body.nilai_usaha)
        && (0..=100).contains(&body.misi_harian_selesai);
    let inventaris_wajar = match &body.inventaris {
        None => true,
        Some(v) => v.len() == 5 && v.iter().all(|&x| (0..=1_000_000).contains(&x)),
    };
    if !pola_event_valid(&body.event_id) || !angka_wajar || !inventaris_wajar {
        return balas_ekonomi(StatusCode::BAD_REQUEST, false, false, None);
    }
    let db = state.db.lock().unwrap();
    let baru = db.execute(
        "INSERT INTO event_ekonomi(pengguna_id,event_id) VALUES(?1,?2)",
        params![pengguna.id, body.event_id],
    );
    match baru {
        Ok(_) => {
            db.execute(
                "INSERT INTO ringkasan_ekonomi(pengguna_id,koin,nilai_usaha,misi_harian_selesai,diperbarui_pada)
                 VALUES(?1,?2,?3,?4,CURRENT_TIMESTAMP)
                 ON CONFLICT(pengguna_id) DO UPDATE SET koin=?2,nilai_usaha=?3,
                     misi_harian_selesai=?4,diperbarui_pada=CURRENT_TIMESTAMP",
                params![pengguna.id, body.koin, body.nilai_usaha, body.misi_harian_selesai],
            )
            .ok();
            // Inventaris game (5 slot barang) ikut tersimpan di
            // database yang sama dengan akun/koin/badge.
            if let Some(inv) = &body.inventaris {
                db.execute(
                    "INSERT INTO inventaris(pengguna_id,inv0,inv1,inv2,inv3,inv4,diperbarui_pada)
                     VALUES(?1,?2,?3,?4,?5,?6,CURRENT_TIMESTAMP)
                     ON CONFLICT(pengguna_id) DO UPDATE SET inv0=?2,inv1=?3,inv2=?4,
                         inv3=?5,inv4=?6,diperbarui_pada=CURRENT_TIMESTAMP",
                    params![pengguna.id, inv[0], inv[1], inv[2], inv[3], inv[4]],
                )
                .ok();
            }
            let e = ambil_ekonomi(&db, pengguna.id);
            balas_ekonomi(StatusCode::OK, true, false, e.as_ref())
        }
        Err(_) => {
            let duplikat = ada_baris(
                &db,
                "SELECT 1 FROM event_ekonomi WHERE pengguna_id=?1 AND event_id=?2",
                &[
                    &pengguna.id as &dyn rusqlite::ToSql,
                    &body.event_id as &dyn rusqlite::ToSql,
                ],
            );
            if duplikat {
                let e = ambil_ekonomi(&db, pengguna.id);
                balas_ekonomi(StatusCode::OK, true, true, e.as_ref())
            } else {
                balas_ekonomi(StatusCode::INTERNAL_SERVER_ERROR, false, false, None)
            }
        }
    }
}

// ---------- sertifikat ----------

struct Sertifikat {
    kode: String,
    pengguna_id: i64,
    nama: String,
    kursus_judul: String,
    tanggal: String,
}

fn ambil_sertifikat_kode(conn: &Connection, kode: &str) -> Option<Sertifikat> {
    conn.query_row(
        "SELECT s.kode,s.pengguna_id,p.nama,k.judul,substr(s.dibuat_pada,1,10)
         FROM sertifikat s JOIN pengguna p ON p.id=s.pengguna_id
         JOIN kursus k ON k.id=s.kursus_id WHERE s.kode=?1",
        params![kode],
        |r| {
            Ok(Sertifikat {
                kode: r.get(0)?,
                pengguna_id: r.get(1)?,
                nama: r.get(2)?,
                kursus_judul: r.get(3)?,
                tanggal: r.get(4)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

fn halaman_sertifikat(p: &Pengguna, s: &Sertifikat) -> Html<String> {
    layout(
        "Sertifikat",
        Some(p),
        html! {
            section { div.wrap {
                div.sertifikat {
                    span.badge { "SERTIFIKAT KELULUSAN" }
                    h1 { (s.nama) }
                    p { "telah menyelesaikan kursus" }
                    h2 { (s.kursus_judul) }
                    p.meta { "Kode verifikasi: " strong.angka { (s.kode) } }
                    p.meta { "Tanggal terbit: " (format_tanggal_id(&s.tanggal)) }
                }
                p.aksi {
                    a.btn href=(format!("/sertifikat/{}/unduh", s.kode)) { "UNDUH PDF" }
                    a.btn.lembut href=(format!("/verifikasi/{}", s.kode)) { "HALAMAN VERIFIKASI" }
                    a.btn.gelap href="/dashboard" { "DASBOR" }
                }
            } }
        },
        "kursus",
    )
}

async fn sertifikat_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let db = state.db.lock().unwrap();
    let Some(kursus) = ambil_kursus_id(&db, kursus_id) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    // Sudah pernah terbit? Tampilkan yang ada.
    let kode_ada: Option<String> = db
        .query_row(
            "SELECT kode FROM sertifikat WHERE pengguna_id=?1 AND kursus_id=?2",
            params![pengguna.id, kursus_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if let Some(kode) = kode_ada {
        if let Some(s) = ambil_sertifikat_kode(&db, &kode) {
            return halaman_sertifikat(&pengguna, &s).into_response();
        }
    }
    let (layak, alasan) = kelayakan_sertifikat(&db, pengguna.id, kursus_id);
    if !layak {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Sertifikat belum bisa diterbitkan",
            &format!(
                "Syarat sertifikat \"{}\": terdaftar, semua materi terbit selesai, dan semua kuis lulus. {}",
                kursus.judul, alasan
            ),
            Some(&pengguna),
        );
    }
    // Terbitkan kode unik EW-XXXXXXXX.
    let mut kode = String::new();
    for _ in 0..10 {
        let acak = uuid::Uuid::new_v4().simple().to_string();
        kode = format!("EW-{}", acak[..8].to_uppercase());
        if db
            .execute(
                "INSERT INTO sertifikat(pengguna_id,kursus_id,kode) VALUES(?1,?2,?3)",
                params![pengguna.id, kursus_id, kode],
            )
            .is_ok()
        {
            break;
        }
        kode.clear();
    }
    if kode.is_empty() {
        return pesan_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal menerbitkan sertifikat",
            "Coba lagi beberapa saat.",
            Some(&pengguna),
        );
    }
    notifikasi(
        &db,
        pengguna.id,
        "Sertifikat diterbitkan",
        &format!(
            "Selamat! Sertifikat kursus \"{}\" terbit dengan kode {}.",
            kursus.judul, kode
        ),
    );
    match ambil_sertifikat_kode(&db, &kode) {
        Some(s) => halaman_sertifikat(&pengguna, &s).into_response(),
        None => pesan_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal memuat sertifikat",
            "Coba lagi beberapa saat.",
            Some(&pengguna),
        ),
    }
}

async fn sertifikat_unduh(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kode): UrlPath<String>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let sertifikat = {
        let db = state.db.lock().unwrap();
        ambil_sertifikat_kode(&db, &kode)
    };
    let Some(s) = sertifikat else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Sertifikat tidak ditemukan",
            "Kode sertifikat tidak dikenal.",
            Some(&pengguna),
        );
    };
    if s.pengguna_id != pengguna.id && !pengguna.admin() {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "PDF sertifikat hanya untuk pemilik dan admin.",
            Some(&pengguna),
        );
    }
    let pdf = buat_pdf_sertifikat(
        &s.nama,
        &s.kursus_judul,
        &s.kode,
        &format_tanggal_id(&s.tanggal),
    );
    (
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"sertifikat-{}.pdf\"", s.kode),
            ),
        ],
        pdf,
    )
        .into_response()
}

async fn verifikasi_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kode): UrlPath<String>,
) -> Response {
    let pengguna = pengguna_dari_cookie(&state, &headers);
    let sertifikat = {
        let db = state.db.lock().unwrap();
        ambil_sertifikat_kode(&db, &kode)
    };
    match sertifikat {
        Some(s) => layout(
            "Verifikasi Sertifikat",
            pengguna.as_ref(),
            html! {
                section { div.wrap {
                    div.sukses role="status" { "Sertifikat valid dan terdaftar di Mulai Usaha Samarinda." }
                    div.sertifikat {
                        span.badge { "TERVERIFIKASI" }
                        h1 { (s.nama) }
                        p { "menyelesaikan kursus" }
                        h2 { (s.kursus_judul) }
                        p.meta { "Kode: " strong.angka { (s.kode) } " • Tanggal terbit: " (format_tanggal_id(&s.tanggal)) }
                    }
                } }
            },
            "",
        )
        .into_response(),
        None => pesan_page(
            StatusCode::NOT_FOUND,
            "Sertifikat tidak valid",
            "Kode sertifikat tidak ditemukan di sistem kami.",
            pengguna.as_ref(),
        ),
    }
}

// ---------- kelola: CRUD kursus/materi/kuis/soal, persetujuan, essay ----------

fn kursus_kelola_atau_tolak(
    conn: &Connection,
    p: &Pengguna,
    kursus_id: i64,
) -> Result<Kursus, Response> {
    let Some(kursus) = ambil_kursus_id(conn, kursus_id) else {
        return Err(pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(p),
        ));
    };
    if boleh_kelola(p, &kursus) {
        Ok(kursus)
    } else {
        Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Kamu hanya bisa mengelola kursus milikmu sendiri.",
            Some(p),
        ))
    }
}

fn ambil_materi_id(conn: &Connection, materi_id: i64) -> Option<Materi> {
    conn.query_row(
        &format!("SELECT {KOLOM_MATERI} FROM materi m WHERE m.id=?1"),
        params![materi_id],
        |r| materi_dari_baris(r, false),
    )
    .optional()
    .ok()
    .flatten()
}

fn hapus_kursus_db(conn: &Connection, kursus_id: i64) {
    conn.execute(
        "UPDATE misi SET materi_id=NULL WHERE materi_id IN (SELECT id FROM materi WHERE kursus_id=?1)",
        params![kursus_id],
    )
    .ok();
    conn.execute(
        "DELETE FROM jawaban_essay WHERE percobaan_id IN
         (SELECT pk.id FROM percobaan_kuis pk JOIN kuis k ON k.id=pk.kuis_id WHERE k.kursus_id=?1)",
        params![kursus_id],
    )
    .ok();
    for sql in [
        "DELETE FROM percobaan_kuis WHERE kuis_id IN (SELECT id FROM kuis WHERE kursus_id=?1)",
        "DELETE FROM mulai_kuis WHERE kuis_id IN (SELECT id FROM kuis WHERE kursus_id=?1)",
        "DELETE FROM soal WHERE kuis_id IN (SELECT id FROM kuis WHERE kursus_id=?1)",
        "DELETE FROM kuis WHERE kursus_id=?1",
        "DELETE FROM progres_materi WHERE materi_id IN (SELECT id FROM materi WHERE kursus_id=?1)",
        "DELETE FROM materi WHERE kursus_id=?1",
        "DELETE FROM forum_post WHERE kursus_id=?1",
        "DELETE FROM sertifikat WHERE kursus_id=?1",
        "DELETE FROM pendaftaran WHERE kursus_id=?1",
        "DELETE FROM kursus WHERE id=?1",
    ] {
        conn.execute(sql, params![kursus_id]).ok();
    }
}

fn hapus_materi_db(conn: &Connection, materi_id: i64) {
    conn.execute(
        "UPDATE misi SET materi_id=NULL WHERE materi_id=?1",
        params![materi_id],
    )
    .ok();
    conn.execute(
        "DELETE FROM progres_materi WHERE materi_id=?1",
        params![materi_id],
    )
    .ok();
    conn.execute("DELETE FROM materi WHERE id=?1", params![materi_id])
        .ok();
}

fn hapus_kuis_db(conn: &Connection, kuis_id: i64) {
    conn.execute(
        "DELETE FROM jawaban_essay WHERE percobaan_id IN
         (SELECT id FROM percobaan_kuis WHERE kuis_id=?1)",
        params![kuis_id],
    )
    .ok();
    for sql in [
        "DELETE FROM percobaan_kuis WHERE kuis_id=?1",
        "DELETE FROM mulai_kuis WHERE kuis_id=?1",
        "DELETE FROM soal WHERE kuis_id=?1",
        "DELETE FROM kuis WHERE id=?1",
    ] {
        conn.execute(sql, params![kuis_id]).ok();
    }
}

struct EssayMenunggu {
    id: i64,
    siswa: String,
    kursus_judul: String,
    kuis_judul: String,
    pertanyaan: String,
    jawaban: String,
    poin: i64,
}

fn essay_menunggu(conn: &Connection, p: &Pengguna) -> Vec<EssayMenunggu> {
    let mut stmt = conn
        .prepare(
            "SELECT je.id,pg.nama,k.judul,ku.judul,s.pertanyaan,je.jawaban,s.poin
             FROM jawaban_essay je
             JOIN pengguna pg ON pg.id=je.pengguna_id
             JOIN soal s ON s.id=je.soal_id
             JOIN kuis ku ON ku.id=s.kuis_id
             JOIN kursus k ON k.id=ku.kursus_id
             WHERE je.nilai IS NULL AND (?1=1 OR k.instruktur_id=?2)
             ORDER BY je.id",
        )
        .unwrap();
    stmt.query_map(params![p.admin() as i64, p.id], |r| {
        Ok(EssayMenunggu {
            id: r.get(0)?,
            siswa: r.get(1)?,
            kursus_judul: r.get(2)?,
            kuis_judul: r.get(3)?,
            pertanyaan: r.get(4)?,
            jawaban: r.get(5)?,
            poin: r.get(6)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

fn bagian_essay_menunggu(p: &Pengguna, daftar: &[EssayMenunggu]) -> Markup {
    html! {
        h2 { "Jawaban Esai Menunggu Penilaian" }
        @if daftar.is_empty() {
            p.meta { "Tidak ada esai yang menunggu dinilai." }
        }
        @for e in daftar {
            article.kartu.putih.forum-post {
                p.meta { (e.kursus_judul) " • " (e.kuis_judul) " • siswa: " strong { (e.siswa) }
                    " • bobot " (e.poin) " poin" }
                h3 { (e.pertanyaan) }
                p { (e.jawaban) }
                form method="post" action=(format!("/kelola/essay/{}/nilai", e.id)) {
                    (input_csrf(p))
                    label for=(format!("nilai_{}", e.id)) { "Nilai esai (0–100)" }
                    input id=(format!("nilai_{}", e.id)) type="number" name="nilai"
                        min="0" max="100" required;
                    label for=(format!("umpan_{}", e.id)) { "Umpan balik untuk siswa" }
                    textarea id=(format!("umpan_{}", e.id)) name="umpan_balik" maxlength="1000" rows="3" {}
                    p { button.btn type="submit" { "SIMPAN NILAI" } }
                }
            }
        }
    }
}

async fn kelola_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (kursus_saya, antrean_kursus, antrean_materi, essay, antrean_instruktur) = {
        let db = state.db.lock().unwrap();
        let semua = query_kursus(&db, false);
        let saya: Vec<Kursus> = semua
            .iter()
            .filter(|k| boleh_kelola(&pengguna, k))
            .cloned()
            .collect();
        let antrean_kursus: Vec<Kursus> = if pengguna.admin() {
            semua
                .iter()
                .filter(|k| k.status == "menunggu")
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let antrean_materi: Vec<(Materi, String)> = if pengguna.admin() {
            let mut stmt = db
                .prepare(&format!(
                    "SELECT {KOLOM_MATERI},k.judul
                         FROM materi m JOIN kursus k ON k.id=m.kursus_id
                         WHERE m.status='menunggu' ORDER BY m.id"
                ))
                .unwrap();
            stmt.query_map([], |r| {
                Ok((materi_dari_baris(r, false)?, r.get::<_, String>(15)?))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        } else {
            Vec::new()
        };
        let essay = essay_menunggu(&db, &pengguna);
        let antrean_instruktur: Vec<(i64, String, String)> = if pengguna.admin() {
            let mut stmt = db
                .prepare(
                    "SELECT id,nama,email FROM pengguna
                     WHERE role='instruktur' AND status='menunggu' ORDER BY id",
                )
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        } else {
            Vec::new()
        };
        (
            saya,
            antrean_kursus,
            antrean_materi,
            essay,
            antrean_instruktur,
        )
    };
    layout(
        "Kelola",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "KELOLA — " (pengguna.role.to_uppercase()) }
                h1 { "Kelola Pembelajaran" }
                p { a.btn href="/kelola/kursus/baru" { "BUAT KURSUS BARU" } }
                @if pengguna.admin() {
                    h2 { "Antrean Persetujuan Instruktur" }
                    @if antrean_instruktur.is_empty() { p.meta { "Tidak ada instruktur menunggu persetujuan." } }
                    div.grid {
                        @for (id, nama, email) in &antrean_instruktur {
                            article.kartu.putih {
                                span.badge { "INSTRUKTUR BARU" }
                                h3 { (nama) }
                                p.meta { (email) }
                                p { "Sudah bisa masuk, belum bisa mengelola kursus sampai disetujui." }
                                p.aksi {
                                    form method="post" action=(format!("/kelola/instruktur/{}/setujui", id)) {
                                        (input_csrf(&pengguna))
                                        button.btn type="submit" { "SETUJUI INSTRUKTUR" }
                                    }
                                    form method="post" action=(format!("/kelola/instruktur/{}/tolak", id)) {
                                        (input_csrf(&pengguna))
                                        button.btn.gelap type="submit" { "TOLAK" }
                                    }
                                }
                            }
                        }
                    }
                    h2 { "Antrean Persetujuan Kursus" }
                    @if antrean_kursus.is_empty() { p.meta { "Tidak ada kursus menunggu persetujuan." } }
                    div.grid {
                        @for k in &antrean_kursus {
                            article.kartu.putih {
                                span.badge { (k.kategori) }
                                h3 { (k.judul) }
                                p { (k.deskripsi) }
                                p.aksi {
                                    form method="post" action=(format!("/kelola/kursus/{}/setujui", k.id)) {
                                        (input_csrf(&pengguna))
                                        button.btn type="submit" { "SETUJUI & TERBITKAN" }
                                    }
                                    form method="post" action=(format!("/kelola/kursus/{}/tolak", k.id)) {
                                        (input_csrf(&pengguna))
                                        button.btn.gelap type="submit" { "TOLAK" }
                                    }
                                }
                            }
                        }
                    }
                    h2 { "Antrean Persetujuan Materi" }
                    @if antrean_materi.is_empty() { p.meta { "Tidak ada materi menunggu persetujuan." } }
                    div.grid {
                        @for (m, kursus_judul) in &antrean_materi {
                            article.kartu.putih {
                                p.meta { "Kursus: " (kursus_judul) }
                                h3 { (m.judul) }
                                p { (m.isi) }
                                p.aksi {
                                    form method="post" action=(format!("/kelola/materi/{}/setujui", m.id)) {
                                        (input_csrf(&pengguna))
                                        button.btn type="submit" { "SETUJUI & TERBITKAN" }
                                    }
                                    form method="post" action=(format!("/kelola/materi/{}/tolak", m.id)) {
                                        (input_csrf(&pengguna))
                                        button.btn.gelap type="submit" { "TOLAK" }
                                    }
                                }
                            }
                        }
                    }
                }
                h2 { @if pengguna.admin() { "Semua Kursus" } @else { "Kursus Milikmu" } }
                @if kursus_saya.is_empty() { p.meta { "Belum ada kursus." } }
                div.grid {
                    @for k in &kursus_saya {
                        article.kartu.putih {
                            span.badge { (k.status.to_uppercase()) }
                            h3 { (k.judul) }
                            p.meta { (k.kategori) " • /kursus/" (k.slug) }
                            p { (k.deskripsi) }
                            p.aksi {
                                a.btn href=(format!("/kelola/kursus/{}/edit", k.id)) { "EDIT & ISI" }
                                a.btn.lembut href=(format!("/kursus/{}", k.slug)) { "LIHAT" }
                            }
                        }
                    }
                }
                (bagian_essay_menunggu(&pengguna, &essay))
            } }
        },
        "kelola",
    )
    .into_response()
}

// ----- form kursus -----

fn form_kursus(p: &Pengguna, aksi: &str, k: Option<&Kursus>) -> Markup {
    html! {
        form.kotak.lebar method="post" action=(aksi) {
            (input_csrf(p))
            label for="judul" { "Judul kursus (3–120 karakter)" }
            input #judul type="text" name="judul" required minlength="3" maxlength="120"
                value=(k.map(|k| k.judul.as_str()).unwrap_or(""));
            label for="kategori" { "Kategori (2–60 karakter)" }
            input #kategori type="text" name="kategori" required minlength="2" maxlength="60"
                value=(k.map(|k| k.kategori.as_str()).unwrap_or(""));
            label for="deskripsi" { "Deskripsi (10–2000 karakter)" }
            textarea #deskripsi name="deskripsi" required minlength="10" maxlength="2000" rows="5" {
                (k.map(|k| k.deskripsi.as_str()).unwrap_or(""))
            }
            p { button.btn type="submit" { "SIMPAN KURSUS" } }
        }
    }
}

async fn kursus_baru_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    layout(
        "Kursus Baru",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Buat Kursus Baru" }
                p.meta {
                    @if pengguna.admin() { "Kursus buatan admin langsung terbit." }
                    @else { "Kursus buatan instruktur berstatus menunggu sampai disetujui admin." }
                }
                (form_kursus(&pengguna, "/kelola/kursus", None))
            } }
        },
        "kelola",
    )
    .into_response()
}

fn validasi_kursus(form: &FormMap) -> Result<(String, String, String), String> {
    Ok((
        ambil_teks(form, "judul", "Judul", 3, 120)?,
        ambil_teks(form, "deskripsi", "Deskripsi", 10, 2000)?,
        ambil_teks(form, "kategori", "Kategori", 2, 60)?,
    ))
}

async fn kursus_baru_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !pengguna.pengelola() {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Hanya instruktur dan admin yang bisa membuat kursus.",
            Some(&pengguna),
        );
    }
    let (judul, deskripsi, kategori) = match validasi_kursus(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let kursus_id = {
        let db = state.db.lock().unwrap();
        let slug = slug_unik(&db, &slugify(&judul));
        let status = if pengguna.admin() {
            "terbit"
        } else {
            "menunggu"
        };
        let instruktur_id = if pengguna.role == "instruktur" {
            Some(pengguna.id)
        } else {
            None
        };
        match db.execute(
            "INSERT INTO kursus(judul,slug,deskripsi,kategori,instruktur_id,status)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![judul, slug, deskripsi, kategori, instruktur_id, status],
        ) {
            Ok(_) => db.last_insert_rowid(),
            Err(_) => {
                return pesan_page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Gagal menyimpan",
                    "Kursus gagal disimpan, coba lagi.",
                    Some(&pengguna),
                )
            }
        }
    };
    Redirect::to(&format!("/kelola/kursus/{kursus_id}/edit")).into_response()
}

async fn kursus_edit_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (kursus, materi, kuis) = {
        let db = state.db.lock().unwrap();
        let kursus = match kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
            Ok(k) => k,
            Err(r) => return r,
        };
        let materi: Vec<Materi> = {
            let mut stmt = db
                .prepare(&format!(
                    "SELECT {KOLOM_MATERI} FROM materi m
                     WHERE m.kursus_id=?1 ORDER BY m.urutan, m.id"
                ))
                .unwrap();
            stmt.query_map(params![kursus_id], |r| materi_dari_baris(r, false))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };
        let kuis: Vec<Kuis> = {
            let mut stmt = db
                .prepare(
                    "SELECT id,kursus_id,judul,deskripsi,nilai_lulus,durasi_menit
                     FROM kuis WHERE kursus_id=?1 ORDER BY id",
                )
                .unwrap();
            stmt.query_map(params![kursus_id], |r| {
                Ok(Kuis {
                    id: r.get(0)?,
                    kursus_id: r.get(1)?,
                    judul: r.get(2)?,
                    deskripsi: r.get(3)?,
                    nilai_lulus: r.get(4)?,
                    durasi_menit: r.get(5)?,
                })
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        (kursus, materi, kuis)
    };
    layout(
        &format!("Edit {}", kursus.judul),
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "STATUS: " (kursus.status.to_uppercase()) }
                h1 { "Edit Kursus" }
                (form_kursus(&pengguna, &format!("/kelola/kursus/{}/edit", kursus.id), Some(&kursus)))
                h2 { "Materi" }
                p { a.btn href=(format!("/kelola/kursus/{}/materi/baru", kursus.id)) { "TAMBAH MATERI" } }
                div.grid {
                    @for m in &materi {
                        article.kartu.putih {
                            span.badge { (m.status.to_uppercase()) }
                            h3 { (m.urutan) ". " (m.judul) }
                            p.aksi {
                                a.btn.lembut href=(format!("/kelola/materi/{}/edit", m.id)) { "EDIT MATERI" }
                            }
                            form method="post" action=(format!("/kelola/materi/{}/hapus", m.id)) {
                                (input_csrf(&pengguna))
                                label.check {
                                    input type="checkbox" name="konfirmasi" value="ya" required;
                                    span { "Saya yakin menghapus materi ini" }
                                }
                                button.btn.gelap type="submit" { "HAPUS MATERI" }
                            }
                        }
                    }
                }
                h2 { "Kuis" }
                p { a.btn href=(format!("/kelola/kursus/{}/kuis/baru", kursus.id)) { "TAMBAH KUIS" } }
                div.grid {
                    @for k in &kuis {
                        article.kartu.gelap {
                            h3 { (k.judul) }
                            p.meta { "Nilai lulus " (k.nilai_lulus) " • " (k.durasi_menit) " menit" }
                            p.aksi {
                                a.btn.lembut href=(format!("/kelola/kuis/{}/edit", k.id)) { "EDIT KUIS & SOAL" }
                            }
                            form method="post" action=(format!("/kelola/kuis/{}/hapus", k.id)) {
                                (input_csrf(&pengguna))
                                label.check {
                                    input type="checkbox" name="konfirmasi" value="ya" required;
                                    span { "Saya yakin menghapus kuis ini" }
                                }
                                button.btn.gelap type="submit" { "HAPUS KUIS" }
                            }
                        }
                    }
                }
                h2 { "Hapus Kursus" }
                form.kotak method="post" action=(format!("/kelola/kursus/{}/hapus", kursus.id)) {
                    (input_csrf(&pengguna))
                    label.check {
                        input type="checkbox" name="konfirmasi" value="ya" required;
                        span { "Saya yakin menghapus kursus beserta materi, kuis, forum, dan sertifikatnya" }
                    }
                    p { button.btn.gelap type="submit" { "HAPUS KURSUS" } }
                }
            } }
        },
        "kelola",
    )
    .into_response()
}

async fn kursus_edit_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (judul, deskripsi, kategori) = match validasi_kursus(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    if let Err(r) = kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
        return r;
    }
    db.execute(
        "UPDATE kursus SET judul=?1,deskripsi=?2,kategori=?3 WHERE id=?4",
        params![judul, deskripsi, kategori, kursus_id],
    )
    .ok();
    Redirect::to(&format!("/kelola/kursus/{kursus_id}/edit")).into_response()
}

fn konfirmasi_ok(form: &FormMap) -> bool {
    field(form, "konfirmasi") == "ya"
}

async fn kursus_hapus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !konfirmasi_ok(&form) {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Konfirmasi diperlukan",
            "Centang konfirmasi penghapusan dulu.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    if let Err(r) = kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
        return r;
    }
    let berkas: Vec<String> = {
        let mut stmt = db
            .prepare("SELECT pdf_nama,video_nama FROM materi WHERE kursus_id=?1")
            .unwrap();
        stmt.query_map(params![kursus_id], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
            ))
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .flat_map(|(a, b)| [a, b].into_iter().flatten())
        .collect()
    };
    // Jadwal siswa yang menunjuk kursus ini dilepas, bukan dihapus.
    db.execute(
        "UPDATE jadwal SET kursus_id=NULL WHERE kursus_id=?1",
        params![kursus_id],
    )
    .ok();
    hapus_kursus_db(&db, kursus_id);
    drop(db);
    for nama in &berkas {
        hapus_berkas_fisik(&state, nama);
    }
    Redirect::to("/kelola").into_response()
}

// ----- persetujuan admin -----

async fn kursus_setujui_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_kursus(&state, &headers, kursus_id, &form, true)
}

async fn kursus_tolak_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_kursus(&state, &headers, kursus_id, &form, false)
}

fn persetujuan_kursus(
    state: &AppState,
    headers: &HeaderMap,
    kursus_id: i64,
    form: &FormMap,
    setujui: bool,
) -> Response {
    let pengguna = match gerbang_post(state, headers, form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !pengguna.admin() {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Khusus admin",
            "Persetujuan kursus hanya oleh admin.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let Some(kursus) = ambil_kursus_id(&db, kursus_id) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Kursus tidak ditemukan",
            "Kursus yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    let status = if setujui { "terbit" } else { "ditolak" };
    db.execute(
        "UPDATE kursus SET status=?1 WHERE id=?2",
        params![status, kursus_id],
    )
    .ok();
    if let Some(instruktur_id) = kursus.instruktur_id {
        notifikasi(
            &db,
            instruktur_id,
            if setujui {
                "Kursus disetujui"
            } else {
                "Kursus ditolak"
            },
            &format!(
                "Kursus \"{}\" {}.",
                kursus.judul,
                if setujui {
                    "sudah terbit dan bisa didaftari siswa"
                } else {
                    "ditolak admin; perbaiki lalu ajukan lagi"
                }
            ),
        );
    }
    Redirect::to("/kelola").into_response()
}

async fn materi_setujui_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_materi(&state, &headers, materi_id, &form, true)
}

async fn materi_tolak_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_materi(&state, &headers, materi_id, &form, false)
}

fn persetujuan_materi(
    state: &AppState,
    headers: &HeaderMap,
    materi_id: i64,
    form: &FormMap,
    setujui: bool,
) -> Response {
    let pengguna = match gerbang_post(state, headers, form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !pengguna.admin() {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Khusus admin",
            "Persetujuan materi hanya oleh admin.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let Some(materi) = ambil_materi_id(&db, materi_id) else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Materi tidak ditemukan",
            "Materi yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    let status = if setujui { "terbit" } else { "ditolak" };
    db.execute(
        "UPDATE materi SET status=?1 WHERE id=?2",
        params![status, materi_id],
    )
    .ok();
    if let Some(kursus) = ambil_kursus_id(&db, materi.kursus_id) {
        if let Some(instruktur_id) = kursus.instruktur_id {
            notifikasi(
                &db,
                instruktur_id,
                if setujui {
                    "Materi disetujui"
                } else {
                    "Materi ditolak"
                },
                &format!(
                    "Materi \"{}\" di kursus \"{}\" {}.",
                    materi.judul,
                    kursus.judul,
                    if setujui {
                        "sudah terbit"
                    } else {
                        "ditolak admin"
                    }
                ),
            );
        }
    }
    Redirect::to("/kelola").into_response()
}

async fn instruktur_setujui_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(pengguna_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_instruktur(&state, &headers, pengguna_id, &form, true)
}

async fn instruktur_tolak_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(pengguna_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    persetujuan_instruktur(&state, &headers, pengguna_id, &form, false)
}

fn persetujuan_instruktur(
    state: &AppState,
    headers: &HeaderMap,
    pengguna_id: i64,
    form: &FormMap,
    setujui: bool,
) -> Response {
    let pengguna = match gerbang_post(state, headers, form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !pengguna.admin() {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Khusus admin",
            "Persetujuan instruktur hanya oleh admin.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let ada = ada_baris(
        &db,
        "SELECT 1 FROM pengguna WHERE id=?1 AND role='instruktur' AND status='menunggu'",
        &[&pengguna_id as &dyn rusqlite::ToSql],
    );
    if !ada {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Instruktur tidak ditemukan",
            "Tidak ada instruktur menunggu dengan id itu.",
            Some(&pengguna),
        );
    }
    let status = if setujui { "aktif" } else { "ditolak" };
    db.execute(
        "UPDATE pengguna SET status=?1 WHERE id=?2",
        params![status, pengguna_id],
    )
    .ok();
    notifikasi(
        &db,
        pengguna_id,
        if setujui {
            "Akun instruktur disetujui"
        } else {
            "Akun instruktur ditolak"
        },
        if setujui {
            "Selamat, admin menyetujui akun instrukturnya. Sekarang kamu bisa membuat dan mengelola kursus di halaman Kelola."
        } else {
            "Admin menolak pendaftaran instrukturmu, jadi akun ini tidak bisa mengelola kursus."
        },
    );
    Redirect::to("/kelola").into_response()
}

// ----- unggah berkas materi (PDF & video lokal) -----

struct BerkasMentah {
    nama_file: String,
    mime: Option<String>,
    isi: Vec<u8>,
}

struct IsiMultipart {
    form: FormMap,
    pdf: Option<BerkasMentah>,
    video: Option<BerkasMentah>,
}

/// Baca multipart form materi: field teks + berkas_pdf + berkas_video.
/// File dengan nama kosong (input tidak diisi) diabaikan.
async fn baca_multipart_materi(mut mp: Multipart) -> Result<IsiMultipart, String> {
    let mut hasil = IsiMultipart {
        form: HashMap::new(),
        pdf: None,
        video: None,
    };
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| format!("Formulir unggahan tidak valid: {e}"))?
    {
        let nama = field.name().unwrap_or("").to_string();
        if nama == "berkas_pdf" || nama == "berkas_video" {
            let nama_file = field.file_name().unwrap_or("").to_string();
            let mime = field.content_type().map(|m| m.to_string());
            let isi = field
                .bytes()
                .await
                .map_err(|e| format!("Gagal membaca berkas unggahan: {e}"))?
                .to_vec();
            if nama_file.is_empty() || isi.is_empty() {
                continue;
            }
            let mentah = BerkasMentah {
                nama_file,
                mime,
                isi,
            };
            if nama == "berkas_pdf" {
                hasil.pdf = Some(mentah);
            } else {
                hasil.video = Some(mentah);
            }
        } else {
            let nilai = field
                .text()
                .await
                .map_err(|e| format!("Formulir tidak valid: {e}"))?;
            hasil.form.insert(nama, nilai);
        }
    }
    Ok(hasil)
}

fn direktori_berkas(state: &AppState) -> PathBuf {
    state.data_dir.join("berkas")
}

/// Simpan berkas tervalidasi dengan nama acak aman `<uuid>.<ekstensi>`.
fn simpan_berkas(
    state: &AppState,
    jenis: JenisBerkas,
    nama_asli: &str,
    isi: &[u8],
) -> Result<Berkas, String> {
    let dir = direktori_berkas(state);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat direktori data: {e}"))?;
    let nama_simpan = format!("{}.{}", uuid::Uuid::new_v4(), jenis.ekstensi());
    std::fs::write(dir.join(&nama_simpan), isi)
        .map_err(|e| format!("Gagal menyimpan berkas: {e}"))?;
    // Nama asli hanya untuk tampilan: buang path, batasi panjang.
    let nama_asli = nama_asli
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("berkas")
        .chars()
        .take(200)
        .collect();
    Ok(Berkas {
        nama_simpan,
        nama_asli,
        mime: jenis.mime().to_string(),
        ukuran: isi.len() as i64,
    })
}

/// Hapus berkas fisik; nama harus pola simpan kita (tanpa path traversal).
fn hapus_berkas_fisik(state: &AppState, nama_simpan: &str) {
    let aman = !nama_simpan.contains('/')
        && !nama_simpan.contains('\\')
        && !nama_simpan.contains("..")
        && nama_simpan
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if aman {
        std::fs::remove_file(direktori_berkas(state).join(nama_simpan)).ok();
    }
}

fn nama_berkas_materi(m: &Materi) -> Vec<String> {
    [&m.pdf, &m.video_lokal]
        .into_iter()
        .flatten()
        .map(|b| b.nama_simpan.clone())
        .collect()
}

// ----- CRUD materi -----

fn form_materi(p: &Pengguna, aksi: &str, m: Option<&Materi>) -> Markup {
    html! {
        form.kotak.lebar method="post" action=(aksi) enctype="multipart/form-data" {
            (input_csrf(p))
            label for="judul" { "Judul materi (3–120 karakter)" }
            input #judul type="text" name="judul" required minlength="3" maxlength="120"
                value=(m.map(|m| m.judul.as_str()).unwrap_or(""));
            label for="isi" { "Isi materi (10–20000 karakter)" }
            textarea #isi name="isi" required minlength="10" maxlength="20000" rows="10" {
                (m.map(|m| m.isi.as_str()).unwrap_or(""))
            }
            label for="video_url" { "URL video YouTube (opsional: youtube.com/watch, youtu.be, atau embed youtube-nocookie)" }
            input #video_url type="url" name="video_url" maxlength="300"
                value=(m.and_then(|m| m.video_url.as_deref()).unwrap_or(""));
            label for="berkas_pdf" { "Unggah PDF materi (opsional, .pdf, maksimal 20 MB)" }
            @if let Some(pdf) = m.and_then(|m| m.pdf.as_ref()) {
                p.meta { "PDF saat ini: " (pdf.nama_asli) " (" (format_ukuran_id(pdf.ukuran)) "). Unggah berkas baru untuk mengganti." }
                label.check {
                    input type="checkbox" name="hapus_pdf" value="ya";
                    span { "Hapus PDF saat ini" }
                }
            }
            input #berkas_pdf type="file" name="berkas_pdf" accept=".pdf,application/pdf";
            label for="berkas_video" { "Unggah video lokal (opsional, .mp4/.webm, maksimal 100 MB)" }
            @if let Some(v) = m.and_then(|m| m.video_lokal.as_ref()) {
                p.meta { "Video saat ini: " (v.nama_asli) " (" (format_ukuran_id(v.ukuran)) "). Unggah berkas baru untuk mengganti." }
                label.check {
                    input type="checkbox" name="hapus_video" value="ya";
                    span { "Hapus video lokal saat ini" }
                }
            }
            input #berkas_video type="file" name="berkas_video" accept=".mp4,.webm,video/mp4,video/webm";
            label for="urutan" { "Urutan (1–999)" }
            input #urutan type="number" name="urutan" required min="1" max="999"
                value=(m.map(|m| m.urutan).unwrap_or(1));
            p { button.btn type="submit" { "SIMPAN MATERI" } }
        }
    }
}

fn validasi_materi(form: &FormMap) -> Result<(String, String, Option<String>, i64), String> {
    Ok((
        ambil_teks(form, "judul", "Judul materi", 3, 120)?,
        ambil_teks(form, "isi", "Isi materi", 10, 20000)?,
        validasi_video(field(form, "video_url"))?,
        ambil_angka(form, "urutan", "Urutan", 1, 999)?,
    ))
}

async fn materi_baru_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let kursus = {
        let db = state.db.lock().unwrap();
        match kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
            Ok(k) => k,
            Err(r) => return r,
        }
    };
    layout(
        "Materi Baru",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Materi Baru — " (kursus.judul) }
                p.meta {
                    @if pengguna.admin() { "Materi buatan admin langsung terbit." }
                    @else { "Materi buatan instruktur berstatus menunggu sampai disetujui admin." }
                }
                (form_materi(&pengguna, &format!("/kelola/kursus/{}/materi", kursus.id), None))
            } }
        },
        "kelola",
    )
    .into_response()
}

/// Pembatas laju unggah berkas materi: per pengguna (20/jam) dan per
/// IP (60/jam). Diperiksa sebelum multipart dibaca/ditulis ke disk.
fn batas_unggah_lolos(
    state: &AppState,
    headers: &HeaderMap,
    alamat: SocketAddr,
    pengguna_id: i64,
) -> bool {
    let ip = ip_klien(state, headers, alamat);
    batas_lolos(
        state,
        &[
            ("unggah-ip", ip, 60, 3600),
            ("unggah", pengguna_id.to_string(), 20, 3600),
        ],
    )
}

async fn materi_baru_post(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    mp: Multipart,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !batas_unggah_lolos(&state, &headers, alamat, pengguna.id) {
        return respons_batas_laju(3600);
    }
    if !origin_ok(&headers) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Permintaan ditolak",
            "Asal permintaan tidak cocok dengan situs ini.",
            Some(&pengguna),
        );
    }
    let isi_mp = match baca_multipart_materi(mp).await {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Unggahan tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    if !csrf_ok(&isi_mp.form, &pengguna) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Token keamanan tidak valid",
            "Formulir kedaluwarsa atau tidak sah. Muat ulang halaman lalu coba lagi.",
            Some(&pengguna),
        );
    }
    let (judul, isi, video, urutan) = match validasi_materi(&isi_mp.form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    // Validasi berkas sebelum menyentuh disk/DB.
    let mut tervalidasi: Vec<(&str, JenisBerkas, &BerkasMentah)> = Vec::new();
    for (slot, mentah) in [("pdf", &isi_mp.pdf), ("video", &isi_mp.video)] {
        if let Some(mentah) = mentah {
            match validasi_berkas(slot, &mentah.nama_file, mentah.mime.as_deref(), &mentah.isi) {
                Ok(jenis) => tervalidasi.push((slot, jenis, mentah)),
                Err(e) => {
                    return pesan_page(
                        StatusCode::BAD_REQUEST,
                        "Berkas tidak valid",
                        &e,
                        Some(&pengguna),
                    )
                }
            }
        }
    }
    let db = state.db.lock().unwrap();
    if let Err(r) = kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
        return r;
    }
    // Otorisasi lolos: simpan berkas, lalu metadata ke DB.
    let mut pdf: Option<Berkas> = None;
    let mut video_lokal: Option<Berkas> = None;
    for (slot, jenis, mentah) in tervalidasi {
        match simpan_berkas(&state, jenis, &mentah.nama_file, &mentah.isi) {
            Ok(b) => {
                if slot == "pdf" {
                    pdf = Some(b);
                } else {
                    video_lokal = Some(b);
                }
            }
            Err(e) => {
                for b in [&pdf, &video_lokal].into_iter().flatten() {
                    hapus_berkas_fisik(&state, &b.nama_simpan);
                }
                return pesan_page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Gagal menyimpan berkas",
                    &e,
                    Some(&pengguna),
                );
            }
        }
    }
    let status = if pengguna.admin() {
        "terbit"
    } else {
        "menunggu"
    };
    let hasil = db.execute(
        "INSERT INTO materi(kursus_id,judul,isi,video_url,urutan,status,
            pdf_nama,pdf_asli,pdf_mime,pdf_ukuran,video_nama,video_asli,video_mime,video_ukuran)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        params![
            kursus_id,
            judul,
            isi,
            video,
            urutan,
            status,
            pdf.as_ref().map(|b| &b.nama_simpan),
            pdf.as_ref().map(|b| &b.nama_asli),
            pdf.as_ref().map(|b| &b.mime),
            pdf.as_ref().map(|b| b.ukuran),
            video_lokal.as_ref().map(|b| &b.nama_simpan),
            video_lokal.as_ref().map(|b| &b.nama_asli),
            video_lokal.as_ref().map(|b| &b.mime),
            video_lokal.as_ref().map(|b| b.ukuran)
        ],
    );
    if hasil.is_err() {
        for b in [&pdf, &video_lokal].into_iter().flatten() {
            hapus_berkas_fisik(&state, &b.nama_simpan);
        }
        return pesan_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal menyimpan",
            "Materi gagal disimpan, coba lagi.",
            Some(&pengguna),
        );
    }
    Redirect::to(&format!("/kelola/kursus/{kursus_id}/edit")).into_response()
}

fn materi_kelola_atau_tolak(
    conn: &Connection,
    p: &Pengguna,
    materi_id: i64,
) -> Result<(Materi, Kursus), Response> {
    let Some(materi) = ambil_materi_id(conn, materi_id) else {
        return Err(pesan_page(
            StatusCode::NOT_FOUND,
            "Materi tidak ditemukan",
            "Materi yang kamu cari tidak ada.",
            Some(p),
        ));
    };
    let kursus = kursus_kelola_atau_tolak(conn, p, materi.kursus_id)?;
    Ok((materi, kursus))
}

async fn materi_edit_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (materi, kursus) = {
        let db = state.db.lock().unwrap();
        match materi_kelola_atau_tolak(&db, &pengguna, materi_id) {
            Ok(v) => v,
            Err(r) => return r,
        }
    };
    layout(
        "Edit Materi",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "STATUS: " (materi.status.to_uppercase()) }
                h1 { "Edit Materi — " (kursus.judul) }
                (form_materi(&pengguna, &format!("/kelola/materi/{}/edit", materi.id), Some(&materi)))
                p { a.btn.lembut href=(format!("/kelola/kursus/{}/edit", kursus.id)) { "KEMBALI KE KURSUS" } }
            } }
        },
        "kelola",
    )
    .into_response()
}

async fn materi_edit_post(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
    mp: Multipart,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !batas_unggah_lolos(&state, &headers, alamat, pengguna.id) {
        return respons_batas_laju(3600);
    }
    if !origin_ok(&headers) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Permintaan ditolak",
            "Asal permintaan tidak cocok dengan situs ini.",
            Some(&pengguna),
        );
    }
    let isi_mp = match baca_multipart_materi(mp).await {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Unggahan tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    if !csrf_ok(&isi_mp.form, &pengguna) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Token keamanan tidak valid",
            "Formulir kedaluwarsa atau tidak sah. Muat ulang halaman lalu coba lagi.",
            Some(&pengguna),
        );
    }
    let (judul, isi, video, urutan) = match validasi_materi(&isi_mp.form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let mut tervalidasi: Vec<(&str, JenisBerkas, &BerkasMentah)> = Vec::new();
    for (slot, mentah) in [("pdf", &isi_mp.pdf), ("video", &isi_mp.video)] {
        if let Some(mentah) = mentah {
            match validasi_berkas(slot, &mentah.nama_file, mentah.mime.as_deref(), &mentah.isi) {
                Ok(jenis) => tervalidasi.push((slot, jenis, mentah)),
                Err(e) => {
                    return pesan_page(
                        StatusCode::BAD_REQUEST,
                        "Berkas tidak valid",
                        &e,
                        Some(&pengguna),
                    )
                }
            }
        }
    }
    let db = state.db.lock().unwrap();
    let (materi_lama, kursus) = match materi_kelola_atau_tolak(&db, &pengguna, materi_id) {
        Ok(v) => v,
        Err(r) => return r,
    };
    // Tentukan berkas akhir per slot: unggahan baru > hapus > pertahankan.
    let mut pdf = materi_lama.pdf.clone();
    let mut video_lokal = materi_lama.video_lokal.clone();
    let mut berkas_baru: Vec<String> = Vec::new();
    for (slot, jenis, mentah) in tervalidasi {
        match simpan_berkas(&state, jenis, &mentah.nama_file, &mentah.isi) {
            Ok(b) => {
                berkas_baru.push(b.nama_simpan.clone());
                if slot == "pdf" {
                    pdf = Some(b);
                } else {
                    video_lokal = Some(b);
                }
            }
            Err(e) => {
                for nama in &berkas_baru {
                    hapus_berkas_fisik(&state, nama);
                }
                return pesan_page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Gagal menyimpan berkas",
                    &e,
                    Some(&pengguna),
                );
            }
        }
    }
    if isi_mp.pdf.is_none() && field(&isi_mp.form, "hapus_pdf") == "ya" {
        pdf = None;
    }
    if isi_mp.video.is_none() && field(&isi_mp.form, "hapus_video") == "ya" {
        video_lokal = None;
    }
    let hasil = db.execute(
        "UPDATE materi SET judul=?1,isi=?2,video_url=?3,urutan=?4,
            pdf_nama=?5,pdf_asli=?6,pdf_mime=?7,pdf_ukuran=?8,
            video_nama=?9,video_asli=?10,video_mime=?11,video_ukuran=?12
         WHERE id=?13",
        params![
            judul,
            isi,
            video,
            urutan,
            pdf.as_ref().map(|b| &b.nama_simpan),
            pdf.as_ref().map(|b| &b.nama_asli),
            pdf.as_ref().map(|b| &b.mime),
            pdf.as_ref().map(|b| b.ukuran),
            video_lokal.as_ref().map(|b| &b.nama_simpan),
            video_lokal.as_ref().map(|b| &b.nama_asli),
            video_lokal.as_ref().map(|b| &b.mime),
            video_lokal.as_ref().map(|b| b.ukuran),
            materi_id
        ],
    );
    if hasil.is_err() {
        for nama in &berkas_baru {
            hapus_berkas_fisik(&state, nama);
        }
        return pesan_page(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal menyimpan",
            "Materi gagal disimpan, coba lagi.",
            Some(&pengguna),
        );
    }
    // DB beres: hapus berkas lama yang terganti/terhapus.
    let nama_akhir: Vec<&str> = [&pdf, &video_lokal]
        .into_iter()
        .flatten()
        .map(|b| b.nama_simpan.as_str())
        .collect();
    for nama_lama in nama_berkas_materi(&materi_lama) {
        if !nama_akhir.contains(&nama_lama.as_str()) {
            hapus_berkas_fisik(&state, &nama_lama);
        }
    }
    Redirect::to(&format!("/kelola/kursus/{}/edit", kursus.id)).into_response()
}

async fn materi_hapus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(materi_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !konfirmasi_ok(&form) {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Konfirmasi diperlukan",
            "Centang konfirmasi penghapusan dulu.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let (materi, kursus) = match materi_kelola_atau_tolak(&db, &pengguna, materi_id) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let berkas = nama_berkas_materi(&materi);
    hapus_materi_db(&db, materi_id);
    drop(db);
    for nama in &berkas {
        hapus_berkas_fisik(&state, nama);
    }
    Redirect::to(&format!("/kelola/kursus/{}/edit", kursus.id)).into_response()
}

// ----- CRUD kuis & soal -----

fn form_kuis(p: &Pengguna, aksi: &str, k: Option<&Kuis>) -> Markup {
    html! {
        form.kotak.lebar method="post" action=(aksi) {
            (input_csrf(p))
            label for="judul" { "Judul kuis (3–120 karakter)" }
            input #judul type="text" name="judul" required minlength="3" maxlength="120"
                value=(k.map(|k| k.judul.as_str()).unwrap_or(""));
            label for="deskripsi" { "Deskripsi (3–1000 karakter)" }
            textarea #deskripsi name="deskripsi" required minlength="3" maxlength="1000" rows="4" {
                (k.map(|k| k.deskripsi.as_str()).unwrap_or(""))
            }
            label for="nilai_lulus" { "Nilai lulus (0–100)" }
            input #nilai_lulus type="number" name="nilai_lulus" required min="0" max="100"
                value=(k.map(|k| k.nilai_lulus).unwrap_or(70));
            label for="durasi_menit" { "Durasi menit (1–180)" }
            input #durasi_menit type="number" name="durasi_menit" required min="1" max="180"
                value=(k.map(|k| k.durasi_menit).unwrap_or(10));
            p { button.btn type="submit" { "SIMPAN KUIS" } }
        }
    }
}

fn validasi_kuis(form: &FormMap) -> Result<(String, String, i64, i64), String> {
    Ok((
        ambil_teks(form, "judul", "Judul kuis", 3, 120)?,
        ambil_teks(form, "deskripsi", "Deskripsi kuis", 3, 1000)?,
        ambil_angka(form, "nilai_lulus", "Nilai lulus", 0, 100)?,
        ambil_angka(form, "durasi_menit", "Durasi menit", 1, 180)?,
    ))
}

async fn kuis_baru_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let kursus = {
        let db = state.db.lock().unwrap();
        match kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
            Ok(k) => k,
            Err(r) => return r,
        }
    };
    layout(
        "Kuis Baru",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Kuis Baru — " (kursus.judul) }
                (form_kuis(&pengguna, &format!("/kelola/kursus/{}/kuis", kursus.id), None))
            } }
        },
        "kelola",
    )
    .into_response()
}

async fn kuis_baru_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kursus_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (judul, deskripsi, nilai_lulus, durasi) = match validasi_kuis(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let kuis_id = {
        let db = state.db.lock().unwrap();
        if let Err(r) = kursus_kelola_atau_tolak(&db, &pengguna, kursus_id) {
            return r;
        }
        db.execute(
            "INSERT INTO kuis(kursus_id,judul,deskripsi,nilai_lulus,durasi_menit) VALUES(?1,?2,?3,?4,?5)",
            params![kursus_id, judul, deskripsi, nilai_lulus, durasi],
        )
        .ok();
        db.last_insert_rowid()
    };
    Redirect::to(&format!("/kelola/kuis/{kuis_id}/edit")).into_response()
}

fn kuis_kelola_atau_tolak(
    conn: &Connection,
    p: &Pengguna,
    kuis_id: i64,
) -> Result<(Kuis, Vec<Soal>, Kursus), Response> {
    let Some((kuis, soal, kursus)) = ambil_kuis(conn, kuis_id) else {
        return Err(pesan_page(
            StatusCode::NOT_FOUND,
            "Kuis tidak ditemukan",
            "Kuis yang kamu cari tidak ada.",
            Some(p),
        ));
    };
    if boleh_kelola(p, &kursus) {
        Ok((kuis, soal, kursus))
    } else {
        Err(pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Kamu hanya bisa mengelola kuis di kursus milikmu sendiri.",
            Some(p),
        ))
    }
}

async fn kuis_edit_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_pengelola(&state, &headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (kuis, soal, kursus, jawaban_benar) = {
        let db = state.db.lock().unwrap();
        let (kuis, soal, kursus) = match kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
            Ok(v) => v,
            Err(r) => return r,
        };
        // Kunci jawaban hanya dimuat di halaman kelola pemilik/admin ini.
        let jawaban: HashMap<i64, String> = {
            let mut stmt = db
                .prepare("SELECT id,jawaban_benar FROM soal WHERE kuis_id=?1")
                .unwrap();
            stmt.query_map(params![kuis_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        (kuis, soal, kursus, jawaban)
    };
    layout(
        "Edit Kuis",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Edit Kuis — " (kursus.judul) }
                (form_kuis(&pengguna, &format!("/kelola/kuis/{}/edit", kuis.id), Some(&kuis)))
                h2 { "Soal (" (soal.len()) ")" }
                div.grid {
                    @for (i, s) in soal.iter().enumerate() {
                        article.kartu.putih {
                            span.badge { @if s.jenis == "essay" { "ESAI" } @else { "PILIHAN GANDA" } }
                            h3 { "Soal " (i + 1) " (" (s.poin) " poin)" }
                            p { (s.pertanyaan) }
                            @if s.jenis != "essay" {
                                ul {
                                    @for (j, pilihan) in s.pilihan.iter().enumerate() {
                                        li { (["A", "B", "C", "D"][j]) ". " (pilihan) }
                                    }
                                }
                            }
                            details {
                                summary { strong { "Edit soal ini" } }
                                form method="post" action=(format!("/kelola/soal/{}/edit", s.id)) {
                                    (input_csrf(&pengguna))
                                    input type="hidden" name="jenis" value=(s.jenis);
                                    label for=(format!("pertanyaan_edit_{}", s.id)) { "Pertanyaan (3–1000 karakter)" }
                                    textarea id=(format!("pertanyaan_edit_{}", s.id)) name="pertanyaan"
                                        required minlength="3" maxlength="1000" rows="3" { (s.pertanyaan) }
                                    @if s.jenis != "essay" {
                                        @for (j, pilihan) in s.pilihan.iter().enumerate() {
                                            @let huruf = ["A", "B", "C", "D"][j];
                                            label for=(format!("pilihan_edit_{}_{}", s.id, huruf.to_lowercase())) {
                                                "Pilihan " (huruf)
                                            }
                                            input id=(format!("pilihan_edit_{}_{}", s.id, huruf.to_lowercase()))
                                                type="text" name=(format!("pilihan_{}", huruf.to_lowercase()))
                                                required maxlength="500" value=(pilihan);
                                        }
                                        label for=(format!("jawaban_edit_{}", s.id)) { "Jawaban benar" }
                                        select id=(format!("jawaban_edit_{}", s.id)) name="jawaban_benar" required {
                                            @for huruf in ["A", "B", "C", "D"] {
                                                option value=(huruf)
                                                    selected[jawaban_benar.get(&s.id).map(|j| j.as_str()) == Some(huruf)] {
                                                    (huruf)
                                                }
                                            }
                                        }
                                    }
                                    label for=(format!("poin_edit_{}", s.id)) { "Poin (1–100)" }
                                    input id=(format!("poin_edit_{}", s.id)) type="number" name="poin"
                                        required min="1" max="100" value=(s.poin);
                                    p { button.btn type="submit" { "SIMPAN SOAL" } }
                                }
                            }
                            form method="post" action=(format!("/kelola/soal/{}/hapus", s.id)) {
                                (input_csrf(&pengguna))
                                label.check {
                                    input type="checkbox" name="konfirmasi" value="ya" required;
                                    span { "Saya yakin menghapus soal ini" }
                                }
                                button.btn.gelap type="submit" { "HAPUS SOAL" }
                            }
                        }
                    }
                }
                h2 { "Tambah Soal Pilihan Ganda" }
                form.kotak.lebar method="post" action=(format!("/kelola/kuis/{}/soal", kuis.id)) {
                    (input_csrf(&pengguna))
                    input type="hidden" name="jenis" value="pg";
                    label for="pertanyaan_pg" { "Pertanyaan (3–1000 karakter)" }
                    textarea #pertanyaan_pg name="pertanyaan" required minlength="3" maxlength="1000" rows="3" {}
                    @for huruf in ["A", "B", "C", "D"] {
                        label for=(format!("pilihan_{}", huruf.to_lowercase())) { "Pilihan " (huruf) }
                        input id=(format!("pilihan_{}", huruf.to_lowercase()))
                            type="text" name=(format!("pilihan_{}", huruf.to_lowercase()))
                            required maxlength="500";
                    }
                    label for="jawaban_benar" { "Jawaban benar" }
                    select #jawaban_benar name="jawaban_benar" required {
                        option value="A" { "A" }
                        option value="B" { "B" }
                        option value="C" { "C" }
                        option value="D" { "D" }
                    }
                    label for="poin_pg" { "Poin (1–100)" }
                    input #poin_pg type="number" name="poin" required min="1" max="100" value="10";
                    p { button.btn type="submit" { "TAMBAH SOAL PG" } }
                }
                h2 { "Tambah Soal Esai" }
                form.kotak.lebar method="post" action=(format!("/kelola/kuis/{}/soal", kuis.id)) {
                    (input_csrf(&pengguna))
                    input type="hidden" name="jenis" value="essay";
                    label for="pertanyaan_essay" { "Pertanyaan essay (3–1000 karakter)" }
                    textarea #pertanyaan_essay name="pertanyaan" required minlength="3" maxlength="1000" rows="3" {}
                    label for="poin_essay" { "Poin (1–100)" }
                    input #poin_essay type="number" name="poin" required min="1" max="100" value="20";
                    p { button.btn type="submit" { "TAMBAH SOAL ESSAY" } }
                }
                p { a.btn.lembut href=(format!("/kelola/kursus/{}/edit", kursus.id)) { "KEMBALI KE KURSUS" } }
            } }
        },
        "kelola",
    )
    .into_response()
}

async fn kuis_edit_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (judul, deskripsi, nilai_lulus, durasi) = match validasi_kuis(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    if let Err(r) = kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
        return r;
    }
    db.execute(
        "UPDATE kuis SET judul=?1,deskripsi=?2,nilai_lulus=?3,durasi_menit=?4 WHERE id=?5",
        params![judul, deskripsi, nilai_lulus, durasi, kuis_id],
    )
    .ok();
    Redirect::to(&format!("/kelola/kuis/{kuis_id}/edit")).into_response()
}

async fn kuis_hapus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !konfirmasi_ok(&form) {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Konfirmasi diperlukan",
            "Centang konfirmasi penghapusan dulu.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let (_, _, kursus) = match kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
        Ok(v) => v,
        Err(r) => return r,
    };
    hapus_kuis_db(&db, kuis_id);
    Redirect::to(&format!("/kelola/kursus/{}/edit", kursus.id)).into_response()
}

/// Validasi soal yang sama untuk tambah dan edit.
/// Hasil: (jenis, pertanyaan, pilihan[4], jawaban_benar, poin).
fn validasi_soal(form: &FormMap) -> Result<(String, String, Vec<String>, String, i64), String> {
    let jenis = field(form, "jenis").trim().to_string();
    if jenis != "pg" && jenis != "essay" {
        return Err("Jenis soal harus pg atau essay.".into());
    }
    let pertanyaan = ambil_teks(form, "pertanyaan", "Pertanyaan", 3, 1000)?;
    let poin = ambil_angka(form, "poin", "Poin", 1, 100)?;
    let (pilihan, jawaban) = if jenis == "pg" {
        let mut pilihan = Vec::new();
        for huruf in ["a", "b", "c", "d"] {
            pilihan.push(ambil_teks(
                form,
                &format!("pilihan_{huruf}"),
                &format!("Pilihan {}", huruf.to_uppercase()),
                1,
                500,
            )?);
        }
        let jawaban = field(form, "jawaban_benar").trim().to_string();
        if !["A", "B", "C", "D"].contains(&jawaban.as_str()) {
            return Err("Jawaban benar harus A, B, C, atau D.".into());
        }
        (pilihan, jawaban)
    } else {
        (vec![String::new(); 4], String::new())
    };
    Ok((jenis, pertanyaan, pilihan, jawaban, poin))
}

async fn soal_edit_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(soal_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (jenis, pertanyaan, pilihan, jawaban, poin) = match validasi_soal(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data soal tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    let kuis_id: Option<i64> = db
        .query_row(
            "SELECT kuis_id FROM soal WHERE id=?1",
            params![soal_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(kuis_id) = kuis_id else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Soal tidak ditemukan",
            "Soal yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    if let Err(r) = kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
        return r;
    }
    db.execute(
        "UPDATE soal SET pertanyaan=?1,pilihan_a=?2,pilihan_b=?3,pilihan_c=?4,
            pilihan_d=?5,jawaban_benar=?6,jenis=?7,poin=?8 WHERE id=?9",
        params![
            pertanyaan, pilihan[0], pilihan[1], pilihan[2], pilihan[3], jawaban, jenis, poin,
            soal_id
        ],
    )
    .ok();
    Redirect::to(&format!("/kelola/kuis/{kuis_id}/edit")).into_response()
}

async fn soal_baru_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(kuis_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (jenis, pertanyaan, pilihan, jawaban, poin) = match validasi_soal(&form) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data soal tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    if let Err(r) = kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
        return r;
    }
    let urutan: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(urutan),0)+1 FROM soal WHERE kuis_id=?1",
            params![kuis_id],
            |r| r.get(0),
        )
        .unwrap_or(1);
    db.execute(
        "INSERT INTO soal(kuis_id,pertanyaan,pilihan_a,pilihan_b,pilihan_c,pilihan_d,jawaban_benar,urutan,jenis,poin)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            kuis_id,
            pertanyaan,
            pilihan[0],
            pilihan[1],
            pilihan[2],
            pilihan[3],
            jawaban,
            urutan,
            jenis,
            poin
        ],
    )
    .ok();
    Redirect::to(&format!("/kelola/kuis/{kuis_id}/edit")).into_response()
}

async fn soal_hapus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(soal_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !konfirmasi_ok(&form) {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Konfirmasi diperlukan",
            "Centang konfirmasi penghapusan dulu.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let kuis_id: Option<i64> = db
        .query_row(
            "SELECT kuis_id FROM soal WHERE id=?1",
            params![soal_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(kuis_id) = kuis_id else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Soal tidak ditemukan",
            "Soal yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    if let Err(r) = kuis_kelola_atau_tolak(&db, &pengguna, kuis_id) {
        return r;
    }
    db.execute(
        "DELETE FROM jawaban_essay WHERE soal_id=?1",
        params![soal_id],
    )
    .ok();
    db.execute("DELETE FROM soal WHERE id=?1", params![soal_id])
        .ok();
    Redirect::to(&format!("/kelola/kuis/{kuis_id}/edit")).into_response()
}

// ----- penilaian essay -----

async fn essay_nilai_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(jawaban_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let nilai = match ambil_angka(&form, "nilai", "Nilai essay", 0, 100) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let umpan = match ambil_teks(&form, "umpan_balik", "Umpan balik", 0, 1000) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    // Otorisasi: admin atau instruktur pemilik kursus soal essay ini.
    let info = db
        .query_row(
            "SELECT je.percobaan_id, je.pengguna_id, k.instruktur_id, ku.judul, ku.nilai_lulus
             FROM jawaban_essay je
             JOIN soal s ON s.id=je.soal_id
             JOIN kuis ku ON ku.id=s.kuis_id
             JOIN kursus k ON k.id=ku.kursus_id
             WHERE je.id=?1",
            params![jawaban_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten();
    let Some((percobaan_id, siswa_id, instruktur_id, kuis_judul, nilai_lulus)) = info else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Jawaban essay tidak ditemukan",
            "Jawaban yang kamu cari tidak ada.",
            Some(&pengguna),
        );
    };
    if !pengguna.admin() && !(pengguna.role == "instruktur" && instruktur_id == Some(pengguna.id)) {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Tidak diizinkan",
            "Esai hanya dinilai instruktur pemilik kursus atau admin.",
            Some(&pengguna),
        );
    }
    db.execute(
        "UPDATE jawaban_essay SET nilai=?1,umpan_balik=?2,dinilai_pada=CURRENT_TIMESTAMP WHERE id=?3",
        params![nilai, umpan, jawaban_id],
    )
    .ok();
    // Hitung ulang percobaan dari poin PG + semua essay percobaan itu.
    let (poin_pg, total_poin): (f64, i64) = db
        .query_row(
            "SELECT poin_pg,total_poin FROM percobaan_kuis WHERE id=?1",
            params![percobaan_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0.0, 0));
    let essay: Vec<(i64, Option<i64>)> = {
        let mut stmt = db
            .prepare(
                "SELECT s.poin,je.nilai FROM jawaban_essay je
                 JOIN soal s ON s.id=je.soal_id WHERE je.percobaan_id=?1",
            )
            .unwrap();
        stmt.query_map(params![percobaan_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
    };
    let (nilai_akhir, selesai) = hitung_nilai(poin_pg, &essay, total_poin);
    let status = if selesai { "selesai" } else { "menunggu" };
    let lulus = selesai && nilai_akhir >= nilai_lulus;
    db.execute(
        "UPDATE percobaan_kuis SET nilai=?1,lulus=?2,status=?3 WHERE id=?4",
        params![nilai_akhir, lulus as i64, status, percobaan_id],
    )
    .ok();
    notifikasi(
        &db,
        siswa_id,
        "Esai sudah dinilai",
        &format!(
            "Esai kuis \"{}\" dinilai {}/100. {}",
            kuis_judul,
            nilai,
            if selesai {
                format!("Nilai akhir kuis: {nilai_akhir}.")
            } else {
                "Masih ada essay lain yang menunggu.".to_string()
            }
        ),
    );
    Redirect::to("/kelola").into_response()
}

// ---------- profil ----------

async fn profil_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    layout(
        "Profil",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "PROFIL — " (pengguna.role.to_uppercase()) }
                h1 { "Profilku" }
                p.meta { "Email: " (pengguna.email) " • Status akun: " (pengguna.status) }
                form.kotak.lebar method="post" action="/profil" {
                    (input_csrf(&pengguna))
                    label for="nama" { "Nama (2–80 karakter)" }
                    input #nama type="text" name="nama" required minlength="2" maxlength="80"
                        autocomplete="name" value=(pengguna.nama);
                    label for="kota" { "Kota (maksimal 60 karakter)" }
                    input #kota type="text" name="kota" maxlength="60"
                        placeholder="Samarinda" value=(pengguna.kota);
                    label for="bio" { "Bio singkat (maksimal 500 karakter)" }
                    textarea #bio name="bio" maxlength="500" rows="4" { (pengguna.bio) }
                    p.meta { "Nama dan kota tampil di papan peringkat; email tidak ditampilkan ke publik." }
                    p { button.btn type="submit" { "SIMPAN PROFIL" } }
                }
                h2 #avatar { "Avatar Praktik" }
                div.kotak.lebar.avatar-kotak {
                    (pratinjau_avatar(&pengguna.avatar, &pengguna.nama))
                    form method="post" action="/profil/avatar" {
                        (input_csrf(&pengguna))
                        label for="avatar_pakaian" { "Warna pakaian" }
                        select #avatar_pakaian name="avatar_pakaian" {
                            @for (slug, label, _hex) in AVATAR_PAKAIAN {
                                option value=(slug)
                                    selected[pengguna.avatar.pakaian == slug] { (label) }
                            }
                        }
                        label for="avatar_aksesori" { "Aksesori" }
                        select #avatar_aksesori name="avatar_aksesori" {
                            @for (slug, label) in AVATAR_AKSESORI {
                                option value=(slug)
                                    selected[pengguna.avatar.aksesori == slug] { (label) }
                            }
                        }
                        label for="avatar_topi" { "Topi" }
                        select #avatar_topi name="avatar_topi" {
                            @for (slug, label) in AVATAR_TOPI {
                                option value=(slug)
                                    selected[pengguna.avatar.topi == slug] { (label) }
                            }
                        }
                        p.meta {
                            "Pilihan tersimpan di akunmu dan dipakai avatar di "
                            "Entrepreneur World saat praktik."
                        }
                        p { button.btn type="submit" { "SIMPAN AVATAR" } }
                    }
                }
                h2 { "Ganti Kata Sandi" }
                form.kotak.lebar method="post" action="/profil/kata-sandi" {
                    (input_csrf(&pengguna))
                    label for="kata_sandi_lama" { "Kata sandi lama" }
                    input #kata_sandi_lama type="password" name="kata_sandi_lama" required
                        autocomplete="current-password" maxlength="128";
                    label for="kata_sandi_baru" { "Kata sandi baru (minimal 8 karakter)" }
                    input #kata_sandi_baru type="password" name="kata_sandi_baru" required
                        autocomplete="new-password" minlength="8" maxlength="128";
                    p.meta { "Setelah diganti, sesi masuk di perangkat lain dicabut." }
                    p { button.btn.gelap type="submit" { "GANTI KATA SANDI" } }
                }
            } }
        },
        "profil",
    )
    .into_response()
}

async fn profil_avatar_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let Some(avatar) = Avatar::validasi(
        field(&form, "avatar_pakaian").trim(),
        field(&form, "avatar_aksesori").trim(),
        field(&form, "avatar_topi").trim(),
    ) else {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Pilihan avatar tidak valid",
            "Warna pakaian, aksesori, dan topi harus dipilih dari daftar yang tersedia.",
            Some(&pengguna),
        );
    };
    let db = state.db.lock().unwrap();
    db.execute(
        "UPDATE pengguna SET avatar_pakaian=?1,avatar_aksesori=?2,avatar_topi=?3
         WHERE id=?4",
        params![avatar.pakaian, avatar.aksesori, avatar.topi, pengguna.id],
    )
    .ok();
    Redirect::to("/profil#avatar").into_response()
}

async fn profil_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let nama = match ambil_teks(&form, "nama", "Nama", 2, 80) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let kota = match ambil_teks(&form, "kota", "Kota", 0, 60) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let bio = match ambil_teks(&form, "bio", "Bio", 0, 500) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Data tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    db.execute(
        "UPDATE pengguna SET nama=?1,kota=?2,bio=?3 WHERE id=?4",
        params![nama, kota, bio, pengguna.id],
    )
    .ok();
    Redirect::to("/profil").into_response()
}

async fn profil_kata_sandi_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let lama = field(&form, "kata_sandi_lama");
    let baru = field(&form, "kata_sandi_baru");
    if baru.chars().count() < 8 || baru.chars().count() > 128 {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Kata sandi baru tidak valid",
            "Kata sandi baru harus 8–128 karakter.",
            Some(&pengguna),
        );
    }
    let hash_lama: Option<String> = {
        let db = state.db.lock().unwrap();
        db.query_row(
            "SELECT kata_sandi_hash FROM pengguna WHERE id=?1",
            params![pengguna.id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
    };
    let cocok = hash_lama
        .as_deref()
        .and_then(|h| PasswordHash::new(h).ok())
        .map(|parsed| {
            Argon2::default()
                .verify_password(lama.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false);
    if !cocok {
        return pesan_page(
            StatusCode::FORBIDDEN,
            "Kata sandi lama salah",
            "Kata sandi lama yang kamu masukkan tidak cocok.",
            Some(&pengguna),
        );
    }
    let hash_baru = hash_kata_sandi(baru);
    let token_saya = token_cookie(&headers).unwrap_or_default();
    let db = state.db.lock().unwrap();
    db.execute(
        "UPDATE pengguna SET kata_sandi_hash=?1 WHERE id=?2",
        params![hash_baru, pengguna.id],
    )
    .ok();
    // Cabut semua sesi lain; sesi yang sedang dipakai tetap hidup.
    db.execute(
        "DELETE FROM sesi WHERE pengguna_id=?1 AND token<>?2",
        params![pengguna.id, token_saya],
    )
    .ok();
    notifikasi(
        &db,
        pengguna.id,
        "Kata sandi diganti",
        "Kata sandimu baru saja diganti dan sesi di perangkat lain dicabut.",
    );
    Redirect::to("/profil").into_response()
}

// ---------- papan peringkat ----------

struct BarisPeringkat {
    nama: String,
    kota: String,
    materi: i64,
    kuis_lulus: i64,
    badge: i64,
    nilai_rata2: f64,
    skor: i64,
}

async fn peringkat_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = pengguna_dari_cookie(&state, &headers);
    let (peringkat, praktik) = {
        let db = state.db.lock().unwrap();
        let siswa: Vec<(i64, String, String)> = {
            let mut stmt = db
                .prepare(
                    "SELECT id,nama,kota FROM pengguna
                     WHERE role='siswa' AND status='aktif' ORDER BY id",
                )
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };
        let mut peringkat: Vec<BarisPeringkat> = Vec::new();
        for (id, nama, kota) in siswa {
            let materi: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM progres_materi pm
                     JOIN materi m ON m.id=pm.materi_id
                     WHERE pm.pengguna_id=?1 AND m.status='terbit'",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let kuis_lulus: i64 = db
                .query_row(
                    "SELECT COUNT(DISTINCT kuis_id) FROM percobaan_kuis
                     WHERE pengguna_id=?1 AND status='selesai' AND lulus=1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            // Nilai rata-rata dari nilai terbaik tiap kuis (selesai).
            let nilai_rata2: f64 = db
                .query_row(
                    "SELECT COALESCE(AVG(terbaik),0) FROM (
                        SELECT MAX(nilai) AS terbaik FROM percobaan_kuis
                        WHERE pengguna_id=?1 AND status='selesai' GROUP BY kuis_id)",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(0.0);
            let badge: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM progres_game WHERE pengguna_id=?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            peringkat.push(BarisPeringkat {
                skor: skor_peringkat(materi, kuis_lulus, badge, nilai_rata2),
                nama,
                kota,
                materi,
                kuis_lulus,
                badge,
                nilai_rata2,
            });
        }
        peringkat.sort_by(|a, b| b.skor.cmp(&a.skor).then(a.nama.cmp(&b.nama)));
        peringkat.truncate(50);
        // Peringkat praktik dari ringkasan ekonomi game (bukan nilai resmi).
        let praktik: Vec<(String, String, i64, i64, i64)> = {
            let mut stmt = db
                .prepare(
                    "SELECT p.nama,p.kota,e.koin,e.nilai_usaha,e.misi_harian_selesai
                     FROM ringkasan_ekonomi e JOIN pengguna p ON p.id=e.pengguna_id
                     ORDER BY e.nilai_usaha DESC, e.koin DESC LIMIT 20",
                )
                .unwrap();
            stmt.query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
        };
        (peringkat, praktik)
    };
    layout(
        "Papan Peringkat",
        pengguna.as_ref(),
        html! {
            section { div.wrap {
                span.badge { "PAPAN PERINGKAT SISWA" }
                h1 { "Peringkat Belajar" }
                div.kartu.putih {
                    h2 { "Rumus Skor (Transparan)" }
                    p {
                        strong { "Skor = materi selesai × 10 + kuis lulus × 25 + lencana misi praktik × 15 + nilai rata-rata kuis (0–100)." }
                    }
                    p.meta {
                        "Materi selesai hanya yang terbit. Kuis lulus dihitung per kuis berbeda. "
                        "Nilai rata-rata memakai nilai terbaik tiap kuis yang sudah selesai dinilai. "
                        "Hanya nama dan kota yang ditampilkan, bukan email."
                    }
                }
                @if peringkat.is_empty() {
                    p.meta { "Belum ada siswa aktif." }
                } @else {
                    div.tabel-bungkus {
                        table.tabel {
                            thead { tr {
                                th { "#" } th { "Nama" } th { "Kota" } th { "Materi" }
                                th { "Kuis Lulus" } th { "Lencana" } th { "Nilai Rata-rata" } th { "Skor" }
                            } }
                            tbody {
                                @for (i, b) in peringkat.iter().enumerate() {
                                    tr {
                                        td.angka { (i + 1) }
                                        td { (b.nama) }
                                        td { @if b.kota.is_empty() { "—" } @else { (b.kota) } }
                                        td.angka { (b.materi) }
                                        td.angka { (b.kuis_lulus) }
                                        td.angka { (b.badge) }
                                        td.angka { (format_desimal_id(b.nilai_rata2, 1)) }
                                        td.angka { strong { (format_angka_id(b.skor)) } }
                                    }
                                }
                            }
                        }
                    }
                }
                h2 { "Peringkat Praktik Entrepreneur World" }
                p.meta {
                    "Berdasarkan ringkasan ekonomi terakhir dari game (nilai usaha lalu EW Coin). "
                    "Ini permainan berpoin praktik, bukan nilai resmi dan tidak memengaruhi sertifikat."
                }
                @if praktik.is_empty() {
                    p.meta { "Belum ada ringkasan ekonomi praktik." }
                } @else {
                    div.tabel-bungkus {
                        table.tabel {
                            thead { tr {
                                th { "#" } th { "Nama" } th { "Kota" }
                                th { "Nilai Usaha" } th { "EW Coin" } th { "Misi Harian" }
                            } }
                            tbody {
                                @for (i, (nama, kota, koin, nilai_usaha, misi)) in praktik.iter().enumerate() {
                                    tr {
                                        td.angka { (i + 1) }
                                        td { (nama) }
                                        td { @if kota.is_empty() { "—" } @else { (kota) } }
                                        td.angka { (format_angka_id(*nilai_usaha)) }
                                        td.angka { (format_angka_id(*koin)) }
                                        td.angka { (format_angka_id(*misi)) }
                                    }
                                }
                            }
                        }
                    }
                }
            } }
        },
        "peringkat",
    )
    .into_response()
}

// ---------- jadwal belajar ----------

#[derive(Clone)]
struct Jadwal {
    id: i64,
    judul: String,
    tanggal: String,
    jam_mulai: String,
    jam_selesai: String,
    catatan: String,
    kursus_id: Option<i64>,
    kursus_judul: Option<String>,
}

fn daftar_jadwal(conn: &Connection, pengguna_id: i64) -> Vec<Jadwal> {
    let mut stmt = conn
        .prepare(
            "SELECT j.id,j.judul,j.tanggal,j.jam_mulai,j.jam_selesai,j.catatan,j.kursus_id,k.judul
             FROM jadwal j LEFT JOIN kursus k ON k.id=j.kursus_id
             WHERE j.pengguna_id=?1 ORDER BY j.tanggal, j.jam_mulai, j.id",
        )
        .unwrap();
    stmt.query_map(params![pengguna_id], |r| {
        Ok(Jadwal {
            id: r.get(0)?,
            judul: r.get(1)?,
            tanggal: r.get(2)?,
            jam_mulai: r.get(3)?,
            jam_selesai: r.get(4)?,
            catatan: r.get(5)?,
            kursus_id: r.get(6)?,
            kursus_judul: r.get(7)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

fn form_jadwal(p: &Pengguna, aksi: &str, j: Option<&Jadwal>, kursus_terbit: &[Kursus]) -> Markup {
    let hari_ini = hari_ini_wita();
    html! {
        form.kotak.lebar method="post" action=(aksi) {
            (input_csrf(p))
            label for="judul" { "Judul jadwal (3–120 karakter)" }
            input #judul type="text" name="judul" required minlength="3" maxlength="120"
                value=(j.map(|j| j.judul.as_str()).unwrap_or(""));
            label for="tanggal" { "Tanggal" }
            input #tanggal type="date" name="tanggal" required
                value=(j.map(|j| j.tanggal.clone())
                    .unwrap_or_else(|| format_tanggal(hari_ini.0, hari_ini.1, hari_ini.2)));
            label for="jam_mulai" { "Jam mulai" }
            input #jam_mulai type="time" name="jam_mulai" required
                value=(j.map(|j| j.jam_mulai.as_str()).unwrap_or("19:00"));
            label for="jam_selesai" { "Jam selesai (harus setelah jam mulai)" }
            input #jam_selesai type="time" name="jam_selesai" required
                value=(j.map(|j| j.jam_selesai.as_str()).unwrap_or("20:00"));
            label for="kursus_id" { "Kursus terkait (opsional)" }
            select #kursus_id name="kursus_id" {
                option value="" { "— Tanpa kursus —" }
                @for k in kursus_terbit {
                    option value=(k.id)
                        selected[j.and_then(|j| j.kursus_id) == Some(k.id)] { (k.judul) }
                }
            }
            label for="catatan" { "Catatan (maksimal 1000 karakter)" }
            textarea #catatan name="catatan" maxlength="1000" rows="3" {
                (j.map(|j| j.catatan.as_str()).unwrap_or(""))
            }
            p { button.btn type="submit" { "SIMPAN JADWAL" } }
        }
    }
}

/// (judul, tanggal, jam_mulai, jam_selesai, catatan, kursus_id)
type DataJadwal = (String, String, String, String, String, Option<i64>);

fn validasi_jadwal(form: &FormMap) -> Result<DataJadwal, String> {
    let judul = ambil_teks(form, "judul", "Judul jadwal", 3, 120)?;
    let tanggal = field(form, "tanggal").trim().to_string();
    if tanggal_valid(&tanggal).is_none() {
        return Err("Tanggal harus valid dengan format YYYY-MM-DD.".into());
    }
    let jam_mulai = field(form, "jam_mulai").trim().to_string();
    let jam_selesai = field(form, "jam_selesai").trim().to_string();
    let mulai = jam_valid(&jam_mulai).ok_or("Jam mulai harus format HH:MM yang valid.")?;
    let selesai = jam_valid(&jam_selesai).ok_or("Jam selesai harus format HH:MM yang valid.")?;
    if selesai <= mulai {
        return Err("Jam selesai harus setelah jam mulai.".into());
    }
    let catatan = ambil_teks(form, "catatan", "Catatan", 0, 1000)?;
    let kursus_mentah = field(form, "kursus_id").trim();
    let kursus_id = if kursus_mentah.is_empty() {
        None
    } else {
        Some(
            kursus_mentah
                .parse::<i64>()
                .map_err(|_| "Kursus terkait tidak valid.".to_string())?,
        )
    };
    Ok((judul, tanggal, jam_mulai, jam_selesai, catatan, kursus_id))
}

#[derive(Deserialize)]
struct QueryJadwal {
    bulan: Option<String>,
}

const NAMA_BULAN: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];
const NAMA_HARI: [&str; 7] = [
    "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
];

async fn jadwal_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<QueryJadwal>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    // Bulan tampil: ?bulan=YYYY-MM, bawaan bulan ini (WITA).
    let (tahun_ini, bulan_ini, hari_ini) = hari_ini_wita();
    let (tahun, bulan) = match &query.bulan {
        Some(b) => {
            let mut bagian = b.split('-');
            let t: Option<i64> = bagian.next().and_then(|v| v.parse().ok());
            let bl: Option<u32> = bagian.next().and_then(|v| v.parse().ok());
            match (t, bl) {
                (Some(t), Some(bl))
                    if (2020..=2100).contains(&t) && (1..=12).contains(&bl) && b.len() == 7 =>
                {
                    (t, bl)
                }
                _ => {
                    return pesan_page(
                        StatusCode::BAD_REQUEST,
                        "Bulan tidak valid",
                        "Parameter bulan harus format YYYY-MM, contoh ?bulan=2026-12.",
                        Some(&pengguna),
                    )
                }
            }
        }
        None => (tahun_ini, bulan_ini),
    };
    let (semua, kursus_terbit) = {
        let db = state.db.lock().unwrap();
        (daftar_jadwal(&db, pengguna.id), query_kursus(&db, true))
    };
    // Minggu ini (Senin–Minggu, WITA).
    let hari_ini_nomor = hari_dari_tanggal(tahun_ini, bulan_ini, hari_ini);
    let senin = hari_ini_nomor - indeks_senin(tahun_ini, bulan_ini, hari_ini);
    let minggu_ini: Vec<&Jadwal> = semua
        .iter()
        .filter(|j| {
            tanggal_valid(&j.tanggal)
                .map(|(t, b, h)| {
                    let n = hari_dari_tanggal(t, b, h);
                    (senin..=senin + 6).contains(&n)
                })
                .unwrap_or(false)
        })
        .collect();
    let (senin_t, senin_b, senin_h) = tanggal_dari_hari(senin);
    let (minggu_t, minggu_b, minggu_h) = tanggal_dari_hari(senin + 6);
    // Grid bulan: sel kosong sebelum tanggal 1 sesuai hari Senin.
    let kosong_awal = indeks_senin(tahun, bulan, 1) as u32;
    let jumlah_hari = hari_dalam_bulan(tahun, bulan);
    let bulan_lalu = if bulan == 1 {
        (tahun - 1, 12)
    } else {
        (tahun, bulan - 1)
    };
    let bulan_depan = if bulan == 12 {
        (tahun + 1, 1)
    } else {
        (tahun, bulan + 1)
    };
    layout(
        "Jadwal Belajar",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "JADWAL BELAJAR PRIBADI" }
                h1 { "Jadwal Belajarku" }
                h2 {
                    "Minggu Ini ("
                    (senin_h) " " (NAMA_BULAN[(senin_b - 1) as usize]) " " (senin_t)
                    " – "
                    (minggu_h) " " (NAMA_BULAN[(minggu_b - 1) as usize]) " " (minggu_t)
                    ")"
                }
                @if minggu_ini.is_empty() {
                    p.meta { "Belum ada jadwal minggu ini. Tambahkan di formulir bawah." }
                } @else {
                    div.grid {
                        @for j in &minggu_ini {
                            (kartu_jadwal(&pengguna, j))
                        }
                    }
                }
                h2 { "Kalender " (NAMA_BULAN[(bulan - 1) as usize]) " " (tahun) }
                p.aksi {
                    a.btn.lembut href=(format!("/jadwal?bulan={:04}-{:02}", bulan_lalu.0, bulan_lalu.1)) { "← BULAN LALU" }
                    a.btn.lembut href="/jadwal" { "BULAN INI" }
                    a.btn.lembut href=(format!("/jadwal?bulan={:04}-{:02}", bulan_depan.0, bulan_depan.1)) { "BULAN DEPAN →" }
                }
                div.kalender role="grid" aria-label=(format!("Kalender {} {}", NAMA_BULAN[(bulan - 1) as usize], tahun)) {
                    @for nama in NAMA_HARI {
                        div.kalender-kepala { (nama) }
                    }
                    @for _ in 0..kosong_awal {
                        div.kalender-sel.kosong {}
                    }
                    @for hari in 1..=jumlah_hari {
                        @let tanggal_sel = format_tanggal(tahun, bulan, hari);
                        @let hari_ini_sel = tahun == tahun_ini && bulan == bulan_ini && hari == hari_ini;
                        div.kalender-sel.hari-ini[hari_ini_sel] {
                            strong.angka { (hari) }
                            @if hari_ini_sel { " " span.badge { "HARI INI" } }
                            @for j in semua.iter().filter(|j| j.tanggal == tanggal_sel) {
                                p.kalender-jadwal {
                                    (j.jam_mulai) " " (j.judul)
                                }
                            }
                        }
                    }
                }
                h2 { "Semua Jadwal" }
                @if semua.is_empty() {
                    p.meta { "Belum ada jadwal sama sekali." }
                } @else {
                    div.grid {
                        @for j in &semua {
                            (kartu_jadwal(&pengguna, j))
                        }
                    }
                }
                h2 { "Tambah Jadwal" }
                (form_jadwal(&pengguna, "/jadwal", None, &kursus_terbit))
            } }
        },
        "jadwal",
    )
    .into_response()
}

fn kartu_jadwal(p: &Pengguna, j: &Jadwal) -> Markup {
    html! {
        article.kartu.putih {
            span.badge { (format_tanggal_id(&j.tanggal)) }
            h3 { (j.judul) }
            p.meta {
                (j.jam_mulai) "–" (j.jam_selesai) " WITA"
                @if let Some(k) = &j.kursus_judul { " • " (k) }
            }
            @if !j.catatan.is_empty() { p { (j.catatan) } }
            p.aksi {
                a.btn.lembut href=(format!("/jadwal/{}/edit", j.id)) { "EDIT" }
            }
            form method="post" action=(format!("/jadwal/{}/hapus", j.id)) {
                (input_csrf(p))
                label.check {
                    input type="checkbox" name="konfirmasi" value="ya" required;
                    span { "Saya yakin menghapus jadwal ini" }
                }
                button.btn.gelap type="submit" { "HAPUS JADWAL" }
            }
        }
    }
}

async fn jadwal_baru_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (judul, tanggal, jam_mulai, jam_selesai, catatan, kursus_id) = match validasi_jadwal(&form)
    {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Jadwal tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    if let Some(kid) = kursus_id {
        if ambil_kursus_id(&db, kid).is_none() {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Kursus tidak ditemukan",
                "Kursus terkait tidak ada.",
                Some(&pengguna),
            );
        }
    }
    db.execute(
        "INSERT INTO jadwal(pengguna_id,judul,tanggal,jam_mulai,jam_selesai,catatan,kursus_id)
         VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            pengguna.id,
            judul,
            tanggal,
            jam_mulai,
            jam_selesai,
            catatan,
            kursus_id
        ],
    )
    .ok();
    Redirect::to("/jadwal").into_response()
}

fn jadwal_milik(conn: &Connection, pengguna_id: i64, jadwal_id: i64) -> Option<Jadwal> {
    daftar_jadwal(conn, pengguna_id)
        .into_iter()
        .find(|j| j.id == jadwal_id)
}

async fn jadwal_edit_get(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(jadwal_id): UrlPath<i64>,
) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (jadwal, kursus_terbit) = {
        let db = state.db.lock().unwrap();
        (
            jadwal_milik(&db, pengguna.id, jadwal_id),
            query_kursus(&db, true),
        )
    };
    let Some(jadwal) = jadwal else {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Jadwal tidak ditemukan",
            "Jadwal itu tidak ada atau bukan milikmu.",
            Some(&pengguna),
        );
    };
    layout(
        "Edit Jadwal",
        Some(&pengguna),
        html! {
            section { div.wrap {
                h1 { "Edit Jadwal" }
                (form_jadwal(&pengguna, &format!("/jadwal/{}/edit", jadwal.id), Some(&jadwal), &kursus_terbit))
                p { a.btn.lembut href="/jadwal" { "KEMBALI KE JADWAL" } }
            } }
        },
        "jadwal",
    )
    .into_response()
}

async fn jadwal_edit_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(jadwal_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (judul, tanggal, jam_mulai, jam_selesai, catatan, kursus_id) = match validasi_jadwal(&form)
    {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Jadwal tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    if jadwal_milik(&db, pengguna.id, jadwal_id).is_none() {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Jadwal tidak ditemukan",
            "Jadwal itu tidak ada atau bukan milikmu.",
            Some(&pengguna),
        );
    }
    if let Some(kid) = kursus_id {
        if ambil_kursus_id(&db, kid).is_none() {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Kursus tidak ditemukan",
                "Kursus terkait tidak ada.",
                Some(&pengguna),
            );
        }
    }
    db.execute(
        "UPDATE jadwal SET judul=?1,tanggal=?2,jam_mulai=?3,jam_selesai=?4,catatan=?5,kursus_id=?6
         WHERE id=?7 AND pengguna_id=?8",
        params![
            judul,
            tanggal,
            jam_mulai,
            jam_selesai,
            catatan,
            kursus_id,
            jadwal_id,
            pengguna.id
        ],
    )
    .ok();
    Redirect::to("/jadwal").into_response()
}

async fn jadwal_hapus_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(jadwal_id): UrlPath<i64>,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !konfirmasi_ok(&form) {
        return pesan_page(
            StatusCode::BAD_REQUEST,
            "Konfirmasi diperlukan",
            "Centang konfirmasi penghapusan dulu.",
            Some(&pengguna),
        );
    }
    let db = state.db.lock().unwrap();
    let terhapus = db
        .execute(
            "DELETE FROM jadwal WHERE id=?1 AND pengguna_id=?2",
            params![jadwal_id, pengguna.id],
        )
        .unwrap_or(0);
    if terhapus == 0 {
        return pesan_page(
            StatusCode::NOT_FOUND,
            "Jadwal tidak ditemukan",
            "Jadwal itu tidak ada atau bukan milikmu.",
            Some(&pengguna),
        );
    }
    Redirect::to("/jadwal").into_response()
}

// ---------- chatbot Asisten Usaha (Bizzy, lokal tanpa API eksternal) ----------

struct PesanChat {
    peran: String,
    isi: String,
    sumber: String,
    dibuat_pada: String,
}

fn riwayat_chat(conn: &Connection, pengguna_id: i64) -> Vec<PesanChat> {
    let mut stmt = conn
        .prepare(
            "SELECT peran,isi,sumber,substr(dibuat_pada,1,16) FROM (
                SELECT * FROM riwayat_chat WHERE pengguna_id=?1 ORDER BY id DESC LIMIT 50)
             ORDER BY id ASC",
        )
        .unwrap();
    stmt.query_map(params![pengguna_id], |r| {
        Ok(PesanChat {
            peran: r.get(0)?,
            isi: r.get(1)?,
            sumber: r.get(2)?,
            dibuat_pada: r.get(3)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

/// Jawab pertanyaan dari FAQ lokal + materi terbit yang boleh diakses user.
/// Mengembalikan (jawaban, sumber) — sumber baris `Judul|/kursus/slug`.
fn jawab_asisten(conn: &Connection, pengguna: &Pengguna, pertanyaan: &str) -> (String, String) {
    let token = token_kata(pertanyaan);
    if token.is_empty() {
        return (
            "Halo, aku Bizzy, Asisten Usaha Samarinda. Tanyakan misalnya soal NIB, modal awal, harga jual/HPP, promosi, lokasi usaha, PIRT/halal, pajak UMKM, KUR, pembukuan, atau jualan daring — atau tanyakan isi materi kursus yang kamu ikuti.".into(),
            String::new(),
        );
    }
    // FAQ lokal.
    let faq: Vec<(String, String, String)> = {
        let mut stmt = conn
            .prepare("SELECT pertanyaan,jawaban,kata_kunci FROM faq ORDER BY urutan, id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect()
    };
    let mut faq_terbaik: Option<(i64, &str, &str)> = None;
    for (tanya, jawab, kata_kunci) in &faq {
        let skor = skor_teks(&token, tanya, kata_kunci, jawab);
        if skor > 0 && faq_terbaik.map(|(s, _, _)| skor > s).unwrap_or(true) {
            faq_terbaik = Some((skor, tanya.as_str(), jawab.as_str()));
        }
    }
    // Materi terbit yang boleh diakses: terdaftar di kursus terbit,
    // atau instruktur pemilik aktif / admin.
    let materi: Vec<(String, String, String, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT m.judul,m.isi,k.judul,k.slug FROM materi m
                 JOIN kursus k ON k.id=m.kursus_id
                 WHERE m.status='terbit' AND (
                    (?2=1)
                    OR (?3=1 AND k.instruktur_id=?1)
                    OR (k.status='terbit' AND EXISTS(
                        SELECT 1 FROM pendaftaran pd
                        WHERE pd.pengguna_id=?1 AND pd.kursus_id=k.id))
                 )",
            )
            .unwrap();
        stmt.query_map(
            params![
                pengguna.id,
                pengguna.admin() as i64,
                (pengguna.role == "instruktur" && pengguna.status == "aktif") as i64
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
    };
    let mut materi_cocok: Vec<(i64, String, String, String)> = materi
        .iter()
        .map(|(judul, isi, kursus, slug)| {
            (
                skor_teks(&token, judul, "", isi),
                judul.clone(),
                kursus.clone(),
                slug.clone(),
            )
        })
        .filter(|(skor, _, _, _)| *skor >= 3)
        .collect();
    materi_cocok.sort_by_key(|m| std::cmp::Reverse(m.0));
    materi_cocok.truncate(3);
    let sumber = materi_cocok
        .iter()
        .map(|(_, judul, kursus, slug)| format!("{judul} ({kursus})|/kursus/{slug}"))
        .collect::<Vec<_>>()
        .join("\n");
    // Ambang: FAQ butuh skor >=3 (satu kata kunci/judul) agar tidak asal jawab.
    if let Some((skor, _tanya, jawab)) = faq_terbaik.filter(|(s, _, _)| *s >= 3) {
        let _ = skor;
        let mut jawaban = jawab.to_string();
        if !materi_cocok.is_empty() {
            jawaban.push_str("\n\nMateri kursus yang terkait ada di tautan sumber di bawah ini.");
        }
        return (jawaban, sumber);
    }
    if !materi_cocok.is_empty() {
        return (
            "Aku menemukan materi kursus yang terkait dengan pertanyaanmu. Buka tautan sumber di bawah ini untuk membaca isinya, lalu tanyakan lagi dengan kata kunci yang lebih spesifik bila perlu.".into(),
            sumber,
        );
    }
    (
        "Maaf, aku belum tahu jawaban untuk itu. Basis pengetahuanku lokal: FAQ usaha Samarinda dan materi kursus terbit yang bisa kamu akses. Coba topik: NIB/perizinan, modal awal, harga jual/HPP, promosi, lokasi usaha, PIRT/halal, pajak UMKM, KUR, pembukuan, jualan daring, atau kata kunci dari materi kursusmu.".into(),
        String::new(),
    )
}

async fn asisten_get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let pengguna = match wajib_masuk(pengguna_dari_cookie(&state, &headers)) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let riwayat = {
        let db = state.db.lock().unwrap();
        riwayat_chat(&db, pengguna.id)
    };
    layout(
        "Asisten Usaha",
        Some(&pengguna),
        html! {
            section { div.wrap {
                span.badge { "BIZZY — ASISTEN USAHA LOKAL" }
                h1 { "Asisten Usaha" }
                p.teks-penjelasan {
                    "Halo " (pengguna.nama) ", aku Bizzy. Aku menjawab dari FAQ usaha Samarinda "
                    "dan materi kursus terbit yang bisa kamu akses — tanpa API eksternal. "
                    "Bila tidak tahu, aku akan bilang terus terang."
                }
                @if riwayat.is_empty() {
                    p.meta { "Belum ada percakapan. Mulai dengan pertanyaan pertamamu." }
                }
                @for pesan in &riwayat {
                    @if pesan.peran == "pengguna" {
                        article.kartu.gelap.chat {
                            p.meta { "Kamu • " (format_waktu_id(&pesan.dibuat_pada)) }
                            p { (pesan.isi) }
                        }
                    } @else {
                        article.kartu.putih.chat {
                            p.meta { strong { "Bizzy" } " • " (format_waktu_id(&pesan.dibuat_pada)) }
                            p.chat-isi { (pesan.isi) }
                            @if !pesan.sumber.is_empty() {
                                p.meta { "Sumber materi:" }
                                ul {
                                    @for baris in pesan.sumber.lines() {
                                        @if let Some((judul, tautan)) = baris.rsplit_once('|') {
                                            li { a href=(tautan) { (judul) } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div.panel-aman {
                    form.kotak.lebar method="post" action="/asisten" {
                        (input_csrf(&pengguna))
                        label for="pertanyaan" { "Tanyakan ke Bizzy (3–500 karakter)" }
                        textarea #pertanyaan name="pertanyaan" required minlength="3" maxlength="500" rows="3"
                            placeholder="Contoh: bagaimana cara membuat NIB di Samarinda?" {}
                        p { button.btn type="submit" { "TANYA BIZZY" } }
                    }
                }
                h2.jarak-atas #contoh-topik { "Contoh Topik" }
                div.aksi {
                    @for contoh in [
                        "Bagaimana cara membuat NIB?",
                        "Berapa modal awal usaha kuliner?",
                        "Bagaimana menentukan harga jual dan HPP?",
                        "Di mana lokasi usaha yang ramai di Samarinda?",
                        "Bagaimana mengajukan KUR?",
                    ] {
                        form method="post" action="/asisten" {
                            (input_csrf(&pengguna))
                            input type="hidden" name="pertanyaan" value=(contoh);
                            button.btn.lembut type="submit" { (contoh) }
                        }
                    }
                }
            } }
        },
        "asisten",
    )
    .into_response()
}

async fn asisten_post(
    State(state): State<AppState>,
    ConnectInfo(alamat): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<FormMap>,
) -> Response {
    let pengguna = match gerbang_post(&state, &headers, &form) {
        Ok(p) => p,
        Err(r) => return r,
    };
    // Pembatas laju chatbot: per pengguna (20/menit), per IP (60/menit).
    let ip = ip_klien(&state, &headers, alamat);
    if !batas_lolos(
        &state,
        &[
            ("asisten-ip", ip, 60, 60),
            ("asisten", pengguna.id.to_string(), 20, 60),
        ],
    ) {
        return respons_batas_laju(60);
    }
    let pertanyaan = match ambil_teks(&form, "pertanyaan", "Pertanyaan", 3, 500) {
        Ok(v) => v,
        Err(e) => {
            return pesan_page(
                StatusCode::BAD_REQUEST,
                "Pertanyaan tidak valid",
                &e,
                Some(&pengguna),
            )
        }
    };
    let db = state.db.lock().unwrap();
    let (jawaban, sumber) = jawab_asisten(&db, &pengguna, &pertanyaan);
    db.execute(
        "INSERT INTO riwayat_chat(pengguna_id,peran,isi) VALUES(?1,'pengguna',?2)",
        params![pengguna.id, pertanyaan],
    )
    .ok();
    db.execute(
        "INSERT INTO riwayat_chat(pengguna_id,peran,isi,sumber) VALUES(?1,'asisten',?2,?3)",
        params![pengguna.id, jawaban, sumber],
    )
    .ok();
    Redirect::to("/asisten").into_response()
}

// ---------- berkas statis & game terproteksi ----------

fn etag_isi(isi: &[u8]) -> String {
    // FNV-1a sederhana: cukup untuk validasi cache (bukan keamanan).
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in isi {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("\"{:x}-{:x}\"", isi.len(), hash)
}

fn etag_cocok(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|kandidat| kandidat.trim() == etag))
}

async fn css(headers: HeaderMap) -> Response {
    let etag = etag_isi(CSS.as_bytes());
    if etag_cocok(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mut resp = ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], CSS).into_response();
    resp.headers_mut()
        .insert(header::ETAG, etag.parse().unwrap());
    resp
}

async fn berkas_game(
    State(state): State<AppState>,
    headers: HeaderMap,
    UrlPath(path): UrlPath<String>,
) -> Response {
    if pengguna_dari_cookie(&state, &headers).is_none() {
        return Redirect::to("/masuk").into_response();
    }
    // Daftar putih ketat: hanya tiga berkas game yang boleh disajikan.
    // Tanpa ini, path absolut (mis. /etc/passwd) menggantikan join dan
    // pengguna login bisa membaca berkas server mana pun.
    if !matches!(
        path.as_str(),
        "index.html" | "game.wasm" | "mq_js_bundle.js"
    ) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let berkas = state.static_dir.join("game").join(&path);
    let Ok(isi) = std::fs::read(&berkas) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = etag_isi(&isi);
    if etag_cocok(&headers, &etag) {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let tipe = match Path::new(&path).extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    };
    let mut resp = ([(header::CONTENT_TYPE, tipe)], isi).into_response();
    resp.headers_mut()
        .insert(header::ETAG, etag.parse().unwrap());
    resp
}

/// Liveness: proses hidup (tanpa menyentuh DB).
async fn healthz() -> &'static str {
    "ok"
}

/// Readiness: DB bisa ditanya dan berkas game tersedia.
async fn readyz(State(state): State<AppState>) -> Response {
    let db_ok = state
        .db
        .lock()
        .map(|db| db.query_row("SELECT 1", [], |r| r.get::<_, i64>(0)).is_ok())
        .unwrap_or(false);
    let game_ok = state.static_dir.join("game/index.html").is_file()
        && state.static_dir.join("game/game.wasm").is_file()
        && state.static_dir.join("game/mq_js_bundle.js").is_file();
    let siap = db_ok && game_ok;
    let isi = format!(
        "{{\"status\":\"{}\",\"database\":\"{}\",\"game\":\"{}\"}}",
        if siap { "siap" } else { "belum_siap" },
        if db_ok { "ok" } else { "gagal" },
        if game_ok { "ok" } else { "gagal" }
    );
    let mut resp = ([(header::CONTENT_TYPE, "application/json")], isi).into_response();
    if !siap {
        *resp.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    }
    resp
}

// ---------- header keamanan, cache, log terstruktur ----------

/// CSP kompatibel kebutuhan nyata: skrip inline kecil (jembatan game,
/// hitung mundur kuis, glue macroquad), WASM (`wasm-unsafe-eval`),
/// gaya inline (progres/pratinjau avatar), iframe YouTube nocookie dan
/// game same-origin. Tanpa sumber eksternal lain.
const CSP: &str = "default-src 'self'; \
    script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; \
    style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: https://i.ytimg.com; \
    media-src 'self' blob:; \
    connect-src 'self'; \
    frame-src 'self' https://www.youtube-nocookie.com; \
    frame-ancestors 'self'; \
    base-uri 'self'; form-action 'self'; object-src 'none'";

/// Kebijakan cache: halaman/API/berkas terproteksi tidak disimpan;
/// CSS publik sebentar; aset game terproteksi privat sebentar dengan
/// revalidasi ETag (nama berkas tidak ber sidik jari, jadi jangan
/// immutable/jangka panjang).
fn kebijakan_cache(path: &str) -> &'static str {
    if path == "/static/app.css" {
        "public, max-age=3600, must-revalidate"
    } else if path.starts_with("/game/")
        && (path.ends_with(".wasm") || path.ends_with(".js") || path.ends_with(".css"))
    {
        "private, max-age=3600, must-revalidate"
    } else if path.starts_with("/game/") {
        "private, no-cache"
    } else {
        "no-store"
    }
}

/// Middleware terluar: header keamanan + cache + log satu baris
/// key=value per permintaan (metode, path tanpa query, status,
/// durasi; tanpa cookie/header/body/rahasia).
async fn lapisan_keamanan(
    State(state): State<AppState>,
    permintaan: Request<Body>,
    berikut: Next,
) -> Response {
    let mulai = Instant::now();
    let metode = permintaan.method().clone();
    let path = permintaan.uri().path().to_string();
    let mut resp = berikut.run(permintaan).await;
    let kepala = resp.headers_mut();
    let mut pasang = |nama: &'static str, nilai: &'static str| {
        kepala
            .entry(nama)
            .or_insert_with(|| HeaderValue::from_static(nilai));
    };
    pasang("content-security-policy", CSP);
    pasang("x-content-type-options", "nosniff");
    pasang("x-frame-options", "SAMEORIGIN");
    pasang("referrer-policy", "strict-origin-when-cross-origin");
    pasang(
        "permissions-policy",
        "camera=(), microphone=(), geolocation=(), payment=(), usb=(), \
         fullscreen=(self \"https://www.youtube-nocookie.com\")",
    );
    pasang("cross-origin-opener-policy", "same-origin");
    pasang("cross-origin-resource-policy", "same-origin");
    pasang("x-permitted-cross-domain-policies", "none");
    if state.config.produksi {
        pasang(
            "strict-transport-security",
            "max-age=31536000; includeSubDomains",
        );
    }
    kepala
        .entry(header::CACHE_CONTROL)
        .or_insert_with(|| HeaderValue::from_static(kebijakan_cache(&path)));
    // Log terstruktur tanpa rahasia: query string tidak dicatat.
    eprintln!(
        "level=info event=http method={} path={} status={} durasi_ms={}",
        metode,
        path,
        resp.status().as_u16(),
        mulai.elapsed().as_millis()
    );
    resp
}

/// Tunggu sinyal berhenti (Ctrl-C / SIGTERM dari systemd/Docker) agar
/// axum menyelesaikan permintaan berjalan sebelum proses keluar.
async fn sinyal_berhenti() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sinyal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sinyal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    eprintln!("level=info event=berhenti pesan=sinyal_diterima");
}

fn buat_router(state: AppState) -> Router {
    // Batas body unggahan: video 100 MB + PDF 20 MB + overhead multipart.
    let batas_unggah = DefaultBodyLimit::max(125 * 1024 * 1024);
    Router::new()
        .route("/", get(beranda))
        .route("/masuk", get(masuk_get).post(masuk_post))
        .route("/daftar", get(daftar_get).post(daftar_post))
        .route("/keluar", post(keluar_post))
        .route("/dashboard", get(dashboard))
        .route("/profil", get(profil_get).post(profil_post))
        .route("/profil/avatar", post(profil_avatar_post))
        .route("/profil/kata-sandi", post(profil_kata_sandi_post))
        .route("/peringkat", get(peringkat_get))
        .route("/jadwal", get(jadwal_get).post(jadwal_baru_post))
        .route(
            "/jadwal/{id}/edit",
            get(jadwal_edit_get).post(jadwal_edit_post),
        )
        .route("/jadwal/{id}/hapus", post(jadwal_hapus_post))
        .route("/asisten", get(asisten_get).post(asisten_post))
        .route("/materi/{id}/berkas/{slot}", get(berkas_materi))
        .route("/notifikasi/{id}/baca", post(notifikasi_baca))
        .route("/kursus", get(daftar_kursus))
        .route("/kursus/{slug}", get(detail_kursus))
        .route("/kursus/{slug}/daftar-kursus", post(daftar_kursus_post))
        .route("/kursus/{slug}/forum", get(forum_get).post(forum_post))
        .route("/materi/{id}/selesai", post(materi_selesai))
        .route("/kuis/{id}", get(kuis_get).post(kuis_post))
        .route("/kuis/{id}/hasil", get(kuis_hasil))
        .route("/sertifikat/{kursus_id}", get(sertifikat_get))
        .route("/sertifikat/{kode}/unduh", get(sertifikat_unduh))
        .route("/verifikasi/{kode}", get(verifikasi_get))
        .route("/praktik", get(praktik))
        .route("/praktik/panduan", get(praktik_panduan))
        .route("/api/progres-game", post(api_progres_game))
        .route("/api/ringkasan-ekonomi", post(api_ringkasan_ekonomi))
        .route("/api/avatar", post(api_avatar))
        // API lintas-perangkat (website, APK, EXE): login JSON +
        // dasbor ringkas; preflight OPTIONS semua jalur /api/*.
        .route("/api/masuk", post(api_masuk))
        .route("/api/dasbor", get(api_dasbor))
        .route("/api/ws-tiket", post(metaverse::handler_ws_tiket))
        .route("/api/{*sisa}", axum::routing::options(api_preflight))
        .route("/kelola", get(kelola_get))
        .route("/kelola/kursus/baru", get(kursus_baru_get))
        .route("/kelola/kursus", post(kursus_baru_post))
        .route(
            "/kelola/kursus/{id}/edit",
            get(kursus_edit_get).post(kursus_edit_post),
        )
        .route("/kelola/kursus/{id}/hapus", post(kursus_hapus_post))
        .route("/kelola/kursus/{id}/setujui", post(kursus_setujui_post))
        .route("/kelola/kursus/{id}/tolak", post(kursus_tolak_post))
        .route("/kelola/kursus/{id}/materi/baru", get(materi_baru_get))
        .route(
            "/kelola/kursus/{id}/materi",
            post(materi_baru_post).layer(batas_unggah),
        )
        .route(
            "/kelola/materi/{id}/edit",
            get(materi_edit_get)
                .post(materi_edit_post)
                .layer(batas_unggah),
        )
        .route(
            "/kelola/instruktur/{id}/setujui",
            post(instruktur_setujui_post),
        )
        .route("/kelola/instruktur/{id}/tolak", post(instruktur_tolak_post))
        .route("/kelola/materi/{id}/hapus", post(materi_hapus_post))
        .route("/kelola/materi/{id}/setujui", post(materi_setujui_post))
        .route("/kelola/materi/{id}/tolak", post(materi_tolak_post))
        .route("/kelola/kursus/{id}/kuis/baru", get(kuis_baru_get))
        .route("/kelola/kursus/{id}/kuis", post(kuis_baru_post))
        .route(
            "/kelola/kuis/{id}/edit",
            get(kuis_edit_get).post(kuis_edit_post),
        )
        .route("/kelola/kuis/{id}/hapus", post(kuis_hapus_post))
        .route("/kelola/kuis/{id}/soal", post(soal_baru_post))
        .route("/kelola/soal/{id}/edit", post(soal_edit_post))
        .route("/kelola/soal/{id}/hapus", post(soal_hapus_post))
        .route("/kelola/essay/{id}/nilai", post(essay_nilai_post))
        .route("/static/app.css", get(css))
        .route("/game/{*path}", get(berkas_game))
        .route("/ws", get(metaverse::handler_ws))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .layer(middleware::from_fn(cors_api))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            lapisan_keamanan,
        ))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let config = Konfigurasi::dari_env();
    if config.produksi && config.seed_demo {
        eprintln!("level=warn event=seed_demo_produksi pesan=LMS_SEED_DEMO_eksplisit_di_produksi");
    }
    let akar = PathBuf::from(std::env::var("LMS_ROOT").unwrap_or_else(|_| ".".into()));
    let db_path = std::env::var("LMS_DB").unwrap_or_else(|_| "lms.db".into());
    if let Some(induk) = Path::new(&db_path).parent() {
        if !induk.as_os_str().is_empty() {
            std::fs::create_dir_all(induk).ok();
        }
    }
    // Direktori data unggahan materi (PDF/video lokal).
    let data_dir = PathBuf::from(std::env::var("LMS_DATA_DIR").unwrap_or_else(|_| "data".into()));
    std::fs::create_dir_all(data_dir.join("berkas")).ok();
    let state = AppState {
        db: Arc::new(Mutex::new(buka_db_dengan_konfigurasi(
            Path::new(&db_path),
            &config,
        ))),
        static_dir: akar.join("static"),
        data_dir,
        config,
        pembatas: Arc::new(Mutex::new(PembatasLaju::default())),
        metaverse: metaverse::Hub::baru(),
    };
    let app = buat_router(state.clone());

    let port: u16 = match std::env::var("PORT") {
        Ok(v) => v
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("PORT tidak valid: harus angka 1-65535")),
        Err(_) => 3100,
    };
    // Bawaan hanya loopback (di belakang reverse proxy). Docker
    // mengatur LMS_BIND=0.0.0.0 di dalam kontainer.
    let bind: IpAddr = std::env::var("LMS_BIND")
        .unwrap_or_else(|_| "127.0.0.1".into())
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("LMS_BIND tidak valid: harus alamat IP"));
    let listener = tokio::net::TcpListener::bind((bind, port))
        .await
        .expect("gagal bind port");
    eprintln!(
        "level=info event=mulai bind={} port={} env={} seed_demo={} cookie_secure={} admin_awal={}",
        bind,
        port,
        if state.config.produksi {
            "production"
        } else {
            "development"
        },
        state.config.seed_demo,
        state.config.cookie_secure,
        if state.config.admin_awal.is_some() {
            "diatur"
        } else {
            "tidak_diatur"
        }
    );
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(sinyal_berhenti())
    .await
    .expect("server berhenti");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_dan_verifikasi_kata_sandi() {
        let hash = hash_kata_sandi("siswa123");
        let parsed = PasswordHash::new(&hash).unwrap();
        assert!(Argon2::default()
            .verify_password(b"siswa123", &parsed)
            .is_ok());
        assert!(Argon2::default()
            .verify_password(b"salah", &parsed)
            .is_err());
    }

    #[test]
    fn seed_milestone2_lengkap_dan_idempoten() {
        let conn = buka_db(Path::new(":memory:"));
        // Jalankan seed lagi: tidak boleh menggandakan.
        seed(&conn, &Konfigurasi::pengembangan());
        let hitung = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(hitung("SELECT COUNT(*) FROM kursus"), 1);
        assert_eq!(
            hitung(
                "SELECT COUNT(*) FROM kursus WHERE id=1 AND status='terbit' AND instruktur_id=2"
            ),
            1
        );
        assert_eq!(hitung("SELECT COUNT(*) FROM soal WHERE jenis='pg'"), 3);
        assert_eq!(hitung("SELECT COUNT(*) FROM soal WHERE jenis='essay'"), 1);
        assert_eq!(hitung("SELECT COUNT(*) FROM misi"), 3);
        assert_eq!(
            hitung(
                "SELECT COUNT(*) FROM misi WHERE slug='ide-usaha' AND materi_id=1 AND hadiah=25"
            ),
            1
        );
        assert_eq!(
            hitung(
                "SELECT COUNT(*) FROM misi WHERE slug='modal-awal' AND materi_id=2 AND hadiah=30"
            ),
            1
        );
        assert_eq!(
            hitung(
                "SELECT COUNT(*) FROM misi WHERE slug='tantangan-usaha' AND materi_id IS NULL AND hadiah=40"
            ),
            1
        );
        assert_eq!(
            hitung("SELECT COUNT(*) FROM notifikasi WHERE pengguna_id=3"),
            1
        );
        assert_eq!(
            hitung("SELECT COUNT(*) FROM materi WHERE status='terbit'"),
            2
        );
        // Milestone 3: FAQ seed idempoten, pengguna lama tetap aktif.
        assert_eq!(hitung("SELECT COUNT(*) FROM faq"), 10);
        assert_eq!(
            hitung("SELECT COUNT(*) FROM pengguna WHERE status='aktif'"),
            3
        );
    }

    #[test]
    fn range_parser_dasar() {
        // Tanpa header -> seluruh berkas.
        assert_eq!(parse_range(None, 1000), Ok(None));
        assert_eq!(parse_range(Some("bytes=0-99"), 1000), Ok(Some((0, 99))));
        assert_eq!(parse_range(Some("bytes=100-"), 1000), Ok(Some((100, 999))));
        // Akhir melebihi ukuran di-clamp.
        assert_eq!(
            parse_range(Some("bytes=900-5000"), 1000),
            Ok(Some((900, 999)))
        );
        // Suffix range.
        assert_eq!(parse_range(Some("bytes=-100"), 1000), Ok(Some((900, 999))));
        assert_eq!(parse_range(Some("bytes=-5000"), 1000), Ok(Some((0, 999))));
        // Tidak valid / tidak terpenuhi -> 416.
        assert_eq!(parse_range(Some("bytes=1000-"), 1000), Err(()));
        assert_eq!(parse_range(Some("bytes=500-400"), 1000), Err(()));
        assert_eq!(parse_range(Some("bytes=-0"), 1000), Err(()));
        assert_eq!(parse_range(Some("bytes=abc-def"), 1000), Err(()));
        assert_eq!(parse_range(Some("items=0-10"), 1000), Err(()));
        assert_eq!(parse_range(Some("bytes=0-10,20-30"), 1000), Err(()));
        assert_eq!(parse_range(Some("bytes=0-"), 0), Err(()));
    }

    #[test]
    fn validasi_berkas_unggahan() {
        let pdf = b"%PDF-1.4 isi";
        assert_eq!(
            validasi_berkas("pdf", "materi.PDF", Some("application/pdf"), pdf),
            Ok(JenisBerkas::Pdf)
        );
        // Ekstensi/MIME/magic tidak cocok ditolak.
        assert!(validasi_berkas("pdf", "materi.pdf", Some("text/plain"), pdf).is_err());
        assert!(validasi_berkas("pdf", "materi.txt", Some("application/pdf"), pdf).is_err());
        assert!(
            validasi_berkas("pdf", "materi.pdf", Some("application/pdf"), b"bukan pdf").is_err()
        );
        assert!(validasi_berkas("video", "v.pdf", Some("application/pdf"), pdf).is_err());
        let mut mp4 = vec![0u8, 0, 0, 24];
        mp4.extend_from_slice(b"ftypisom");
        assert_eq!(
            validasi_berkas("video", "v.mp4", Some("video/mp4"), &mp4),
            Ok(JenisBerkas::Mp4)
        );
        assert!(validasi_berkas("video", "v.mp4", Some("video/webm"), &mp4).is_err());
        assert!(validasi_berkas("video", "v.mp4", Some("video/mp4"), b"12345678").is_err());
        let webm = [0x1A, 0x45, 0xDF, 0xA3, 0x93, 0x42];
        assert_eq!(
            validasi_berkas("video", "v.webm", Some("video/webm"), &webm),
            Ok(JenisBerkas::Webm)
        );
        assert!(validasi_berkas("pdf", "a.pdf", Some("application/pdf"), &[]).is_err());
        // Melebihi batas PDF 20 MB ditolak.
        let besar = vec![b'x'; (BATAS_PDF + 1) as usize];
        let mut besar_pdf = b"%PDF-".to_vec();
        besar_pdf.extend_from_slice(&besar);
        assert!(validasi_berkas("pdf", "a.pdf", Some("application/pdf"), &besar_pdf).is_err());
    }

    #[test]
    fn skor_peringkat_transparan() {
        // 2 materi (20) + 1 kuis lulus (25) + 3 badge (45) + rata-rata 80 = 170.
        assert_eq!(skor_peringkat(2, 1, 3, 80.0), 170);
        assert_eq!(skor_peringkat(0, 0, 0, 0.0), 0);
        // Nilai rata-rata di-clamp 0..100, komponen negatif dianggap 0.
        assert_eq!(skor_peringkat(-1, 0, 0, 150.0), 100);
        assert_eq!(skor_peringkat(1, 0, 0, 79.6), 90);
    }

    #[test]
    fn pencarian_chatbot_kata_kunci() {
        let token = token_kata("Bagaimana cara membuat NIB di Samarinda?");
        assert!(token.contains(&"nib".to_string()));
        assert!(token.contains(&"samarinda".to_string()));
        assert!(!token.contains(&"bagaimana".to_string()));
        // Judul/kata kunci berbobot lebih dari isi.
        let skor_faq = skor_teks(
            &token,
            "Bagaimana cara membuat NIB untuk usaha kecil di Samarinda?",
            "nib izin oss",
            "NIB dibuat lewat OSS.",
        );
        let skor_lain = skor_teks(&token, "Promosi usaha", "promosi", "Iklan di Samarinda.");
        assert!(skor_faq > skor_lain);
        assert_eq!(skor_teks(&token, "x", "y", "z"), 0);
        assert!(token_kata("apa itu?").is_empty());
    }

    #[test]
    fn validasi_jadwal_tanggal_jam() {
        assert_eq!(tanggal_valid("2026-12-18"), Some((2026, 12, 18)));
        assert_eq!(tanggal_valid("2028-02-29"), Some((2028, 2, 29))); // kabisat
        assert_eq!(tanggal_valid("2026-02-29"), None);
        assert_eq!(tanggal_valid("2026-13-01"), None);
        assert_eq!(tanggal_valid("18-12-2026"), None);
        assert_eq!(jam_valid("19:30"), Some(19 * 60 + 30));
        assert_eq!(jam_valid("24:00"), None);
        assert_eq!(jam_valid("7:30"), None);
        // Bolak-balik konversi hari <-> tanggal.
        for (t, b, h) in [(1970, 1, 1), (2026, 12, 18), (2028, 2, 29), (2100, 3, 1)] {
            assert_eq!(tanggal_dari_hari(hari_dari_tanggal(t, b, h)), (t, b, h));
        }
        // 2026-12-18 adalah Jumat -> indeks Senin=4.
        assert_eq!(indeks_senin(2026, 12, 18), 4);
        // Form jadwal: selesai harus setelah mulai.
        let mut form = FormMap::new();
        form.insert("judul".into(), "Belajar modal".into());
        form.insert("tanggal".into(), "2026-12-20".into());
        form.insert("jam_mulai".into(), "19:00".into());
        form.insert("jam_selesai".into(), "18:00".into());
        assert!(validasi_jadwal(&form).is_err());
        form.insert("jam_selesai".into(), "20:30".into());
        assert!(validasi_jadwal(&form).is_ok());
        form.insert("tanggal".into(), "2026-02-30".into());
        assert!(validasi_jadwal(&form).is_err());
    }

    #[test]
    fn slugify_dasar() {
        assert_eq!(
            slugify("Mulai Usaha dari Nol di Samarinda!"),
            "mulai-usaha-dari-nol-di-samarinda"
        );
        assert_eq!(slugify("  Kopi & Roti 2026  "), "kopi-roti-2026");
        assert_eq!(slugify("!!!"), "kursus");
        assert!(pola_slug_valid("ide-usaha"));
        assert!(!pola_slug_valid("Ide Usaha"));
        assert!(pola_event_valid("evt_12345678"));
        assert!(!pola_event_valid("pendek"));
    }

    #[test]
    fn validasi_video_youtube() {
        assert_eq!(
            video_embed("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10").as_deref(),
            Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ")
        );
        assert_eq!(
            video_embed("https://youtu.be/dQw4w9WgXcQ?si=abc").as_deref(),
            Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ")
        );
        assert_eq!(
            video_embed("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ").as_deref(),
            Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ")
        );
        // Ditolak: domain lain, embed youtube.com biasa, javascript:, id aneh.
        assert!(video_embed("https://vimeo.com/123456789").is_none());
        assert!(video_embed("https://www.youtube.com/embed/dQw4w9WgXcQ").is_none());
        assert!(video_embed("javascript:alert(1)").is_none());
        assert!(video_embed("https://www.youtube.com/watch?v=../etc").is_none());
        assert!(video_embed("https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ").is_none());
        assert_eq!(validasi_video("").unwrap(), None);
        assert!(validasi_video("https://example.com/video").is_err());
    }

    #[test]
    fn pdf_sertifikat_valid() {
        let pdf = buat_pdf_sertifikat(
            "Budi Santoso",
            "Mulai Usaha dari Nol di Samarinda",
            "EW-AB12CD34",
            "2026-12-18",
        );
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
        let teks = String::from_utf8_lossy(&pdf);
        assert!(teks.contains("/MediaBox [0 0 842 595]"));
        assert!(teks.contains("Budi Santoso"));
        assert!(teks.contains("EW-AB12CD34"));
    }

    #[test]
    fn hitung_nilai_essay() {
        // PG 30/50, essay belum dinilai -> sementara 60, belum selesai.
        assert_eq!(hitung_nilai(30.0, &[(20, None)], 50), (60, false));
        // Essay 100 -> (30+20)/50 = 100, selesai.
        assert_eq!(hitung_nilai(30.0, &[(20, Some(100))], 50), (100, true));
        // Essay 50 -> (30+10)/50 = 80.
        assert_eq!(hitung_nilai(30.0, &[(20, Some(50))], 50), (80, true));
        assert_eq!(hitung_nilai(0.0, &[], 0), (0, true));
    }
    // ---------- Milestone 4 ----------

    fn config_dari(pasangan: &[(&str, &str)]) -> Result<Konfigurasi, String> {
        let peta: HashMap<String, String> = pasangan
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Konfigurasi::dari_sumber(|k| peta.get(k).cloned())
    }

    #[test]
    fn avatar_daftar_putih_dan_parameter() {
        let a = Avatar::validasi("biru", "kacamata", "topi-anyaman").unwrap();
        assert_eq!(a.parameter(), "biru-kacamata-topi-anyaman");
        assert_eq!(a.warna_hex(), "#2456a6");
        assert_eq!(Avatar::default().parameter(), "hijau-tidak-ada-tidak-ada");
        assert_eq!(
            Avatar::dari_parameter("merah-ransel-kupluk")
                .unwrap()
                .parameter(),
            "merah-ransel-kupluk"
        );
        assert!(Avatar::dari_parameter("merah-ransel-helm").is_none());
        assert!(Avatar::dari_parameter("xxx-yyy-zzz").is_none());
        // Nilai asing / injeksi ditolak.
        assert!(Avatar::validasi("emas", "tidak-ada", "tidak-ada").is_none());
        assert!(Avatar::validasi("hijau", "sayap", "tidak-ada").is_none());
        assert!(Avatar::validasi("hijau", "tidak-ada", "../etc").is_none());
        assert!(Avatar::validasi("hijau;rm", "tidak-ada", "tidak-ada").is_none());
        assert!(Avatar::validasi("", "", "").is_none());
        // Setiap slug daftar putih valid dan unik.
        for (pakaian, _, _) in AVATAR_PAKAIAN {
            assert!(Avatar::validasi(pakaian, "tidak-ada", "tidak-ada").is_some());
        }
        for (aksesori, _) in AVATAR_AKSESORI {
            assert!(Avatar::validasi("hijau", aksesori, "tidak-ada").is_some());
        }
        for (topi, _) in AVATAR_TOPI {
            assert!(Avatar::validasi("hijau", "tidak-ada", topi).is_some());
        }
    }

    #[test]
    fn format_indonesia() {
        assert_eq!(format_angka_id(0), "0");
        assert_eq!(format_angka_id(999), "999");
        assert_eq!(format_angka_id(1_234_567), "1.234.567");
        assert_eq!(format_angka_id(-12_345), "-12.345");
        assert_eq!(format_desimal_id(85.0, 1), "85,0");
        assert_eq!(format_desimal_id(0.5, 2), "0,50");
        assert_eq!(format_ukuran_id(512), "512 B");
        assert_eq!(format_ukuran_id(1536), "1,5 KB");
        assert_eq!(format_ukuran_id(2 * 1024 * 1024), "2,0 MB");
        assert_eq!(format_tanggal_id("2026-12-18"), "18 Desember 2026");
        assert_eq!(format_tanggal_id("2027-01-11"), "11 Januari 2027");
        // UTC 11.30 -> WITA 19.30 hari yang sama.
        assert_eq!(
            format_waktu_id("2026-12-18 11:30"),
            "18 Desember 2026 pukul 19.30 WITA"
        );
        // UTC 20.00 -> WITA 04.00 hari berikutnya (lintas tahun).
        assert_eq!(
            format_waktu_id("2026-12-31 20:00"),
            "1 Januari 2027 pukul 04.00 WITA"
        );
        assert_eq!(format_waktu_id("2026-12-18"), "18 Desember 2026");
        assert_eq!(nama_ruangan_id("Business Gallery"), "Galeri Usaha");
        assert_eq!(nama_ruangan_id("Kios Modal"), "Kios Modal");
    }

    #[test]
    fn konfigurasi_produksi_dan_admin_awal() {
        let prod = config_dari(&[("LMS_ENV", "production")]).unwrap();
        assert!(prod.produksi && prod.cookie_secure && !prod.seed_demo);
        let dev = config_dari(&[]).unwrap();
        assert!(!dev.produksi && !dev.cookie_secure && dev.seed_demo);
        // Seed demo di produksi hanya bila eksplisit.
        let prod_demo = config_dari(&[("LMS_ENV", "production"), ("LMS_SEED_DEMO", "1")]).unwrap();
        assert!(prod_demo.seed_demo);
        // Cookie Secure bisa dipaksa di dev (mis. HTTPS lokal).
        let dev_secure = config_dari(&[("LMS_COOKIE_SECURE", "1")]).unwrap();
        assert!(dev_secure.cookie_secure);
        // Admin awal: berpasangan + kata sandi produksi minimal 12.
        assert!(config_dari(&[("LMS_ADMIN_EMAIL", "a@b.id")]).is_err());
        assert!(config_dari(&[
            ("LMS_ENV", "production"),
            ("LMS_ADMIN_EMAIL", "admin@contoh.id"),
            ("LMS_ADMIN_PASSWORD", "pendek123"),
        ])
        .is_err());
        let dengan_admin = config_dari(&[
            ("LMS_ENV", "production"),
            ("LMS_ADMIN_EMAIL", "Admin@Contoh.id"),
            ("LMS_ADMIN_PASSWORD", "kata-sandi-panjang-123"),
            ("LMS_ADMIN_NAME", "Admin Uji"),
        ])
        .unwrap();
        assert_eq!(
            dengan_admin.admin_awal.as_ref().map(|a| a.1.as_str()),
            Some("admin@contoh.id")
        );
        // Batas sesi ter-clamp.
        let sesi = config_dari(&[
            ("LMS_SESSION_TTL_DAYS", "90"),
            ("LMS_SESSION_MAX_PER_USER", "99"),
        ])
        .unwrap();
        assert_eq!(sesi.sesi_maks_detik, 30 * 86_400);
        assert_eq!(sesi.sesi_maks_per_pengguna, 20);
    }

    #[test]
    fn seed_produksi_tanpa_demo_admin_dari_env() {
        let config = config_dari(&[
            ("LMS_ENV", "production"),
            ("LMS_ADMIN_EMAIL", "admin@contoh.id"),
            ("LMS_ADMIN_PASSWORD", "kata-sandi-panjang-123"),
        ])
        .unwrap();
        let conn = buka_db_dengan_konfigurasi(Path::new(":memory:"), &config);
        // Idempoten: seed ulang tidak menggandakan admin/misi/FAQ.
        seed(&conn, &config);
        let hitung = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(hitung("SELECT COUNT(*) FROM pengguna"), 1);
        assert_eq!(
            hitung("SELECT COUNT(*) FROM pengguna WHERE role='admin' AND status='aktif'"),
            1
        );
        // Tidak ada akun demo berkatasandi dikenal.
        assert_eq!(
            hitung("SELECT COUNT(*) FROM pengguna WHERE email LIKE '%@mulaiusaha.id'"),
            0
        );
        assert_eq!(hitung("SELECT COUNT(*) FROM kursus"), 0);
        // Konten produk tetap ada.
        assert_eq!(hitung("SELECT COUNT(*) FROM misi"), 3);
        assert_eq!(hitung("SELECT COUNT(*) FROM faq"), 10);
        // Admin bisa diverifikasi dengan kata sandi env.
        let hash: String = conn
            .query_row(
                "SELECT kata_sandi_hash FROM pengguna WHERE email='admin@contoh.id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let parsed = PasswordHash::new(&hash).unwrap();
        assert!(Argon2::default()
            .verify_password(b"kata-sandi-panjang-123", &parsed)
            .is_ok());
    }

    #[test]
    fn migrasi_avatar_sesi_idempoten_dari_skema_lama() {
        // DB skema lama (pengguna/sesi minimal) di berkas sementara.
        let path = std::env::temp_dir().join(format!("lms-m4-migrasi-{}.db", uuid::Uuid::new_v4()));
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE pengguna(id INTEGER PRIMARY KEY, nama TEXT NOT NULL,
                    email TEXT NOT NULL UNIQUE, kata_sandi_hash TEXT NOT NULL,
                    role TEXT NOT NULL DEFAULT 'siswa');
                 CREATE TABLE sesi(token TEXT PRIMARY KEY,
                    pengguna_id INTEGER NOT NULL,
                    dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
                 INSERT INTO pengguna(id,nama,email,kata_sandi_hash,role)
                    VALUES(1,'Pengguna Lama','lama@contoh.id','x','siswa');
                 INSERT INTO sesi(token,pengguna_id) VALUES('token-lama',1);",
            )
            .unwrap();
        }
        let config = Konfigurasi::pengembangan();
        for _ in 0..2 {
            let conn = buka_db_dengan_konfigurasi(&path, &config);
            let avatar: (String, String, String) = conn
                .query_row(
                    "SELECT avatar_pakaian,avatar_aksesori,avatar_topi
                     FROM pengguna WHERE id=1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(
                avatar,
                ("hijau".into(), "tidak-ada".into(), "tidak-ada".into())
            );
            // Sesi lama mendapat kedaluwarsa backfill.
            let kedaluwarsa: Option<i64> = conn
                .query_row(
                    "SELECT kedaluwarsa_epoch FROM sesi WHERE token='token-lama'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(kedaluwarsa.is_some_and(|k| k > epoch_sekarang()));
        }
        std::fs::remove_file(&path).ok();
        std::fs::remove_file(path.with_extension("db-wal")).ok();
        std::fs::remove_file(path.with_extension("db-shm")).ok();
    }

    fn state_uji(config: Konfigurasi) -> AppState {
        let db = buka_db_dengan_konfigurasi(Path::new(":memory:"), &config);
        AppState {
            db: Arc::new(Mutex::new(db)),
            static_dir: PathBuf::from("static"),
            data_dir: std::env::temp_dir(),
            config,
            pembatas: Arc::new(Mutex::new(PembatasLaju::default())),
            metaverse: metaverse::Hub::baru(),
        }
    }

    #[test]
    fn sesi_kedaluwarsa_dan_batas_jumlah() {
        let mut config = Konfigurasi::pengembangan();
        config.sesi_maks_per_pengguna = 2;
        let state = state_uji(config);
        // Pengguna demo siswa id=3 dari seed pengembangan.
        let t1 = buat_sesi(&state, 3);
        let t2 = buat_sesi(&state, 3);
        let t3 = buat_sesi(&state, 3);
        let jumlah: i64 = state
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sesi WHERE pengguna_id=3", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(jumlah, 2, "sesi tertua dicabut saat melewati batas");
        let kepala = |token: &str| {
            let mut h = HeaderMap::new();
            h.insert(
                header::COOKIE,
                format!("{COOKIE_SESI}={token}").parse().unwrap(),
            );
            h
        };
        assert!(pengguna_dari_cookie(&state, &kepala(&t1)).is_none());
        assert!(pengguna_dari_cookie(&state, &kepala(&t2)).is_some());
        assert!(pengguna_dari_cookie(&state, &kepala(&t3)).is_some());
        // Kedaluwarsakan t3: ditolak dan barisnya dihapus.
        state
            .db
            .lock()
            .unwrap()
            .execute(
                "UPDATE sesi SET kedaluwarsa_epoch=?1 WHERE token=?2",
                params![epoch_sekarang() - 1, t3],
            )
            .unwrap();
        assert!(pengguna_dari_cookie(&state, &kepala(&t3)).is_none());
        let sisa: i64 = state
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sesi WHERE token=?1",
                params![t3],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sisa, 0);
    }

    #[test]
    fn cookie_sesi_secure_di_produksi() {
        let prod = config_dari(&[("LMS_ENV", "production")]).unwrap();
        let cookie = cookie_sesi(&prod, "token-uji", 604_800);
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("Max-Age=604800"));
        let dev = config_dari(&[]).unwrap();
        assert!(!cookie_sesi(&dev, "token-uji", 60).contains("Secure"));
    }

    #[test]
    fn pembatas_laju_jendela_geser() {
        let mut p = PembatasLaju::default();
        // Batas 3 per 60 detik.
        assert!(p.izinkan("masuk:1.2.3.4:a@b.id", 3, 60, 1000));
        assert!(p.izinkan("masuk:1.2.3.4:a@b.id", 3, 60, 1010));
        assert!(p.izinkan("masuk:1.2.3.4:a@b.id", 3, 60, 1020));
        assert!(!p.izinkan("masuk:1.2.3.4:a@b.id", 3, 60, 1030));
        // Kunci lain tidak terpengaruh.
        assert!(p.izinkan("masuk:1.2.3.4:lain@b.id", 3, 60, 1030));
        assert!(p.izinkan("asisten:7", 3, 60, 1030));
        // Setelah jendela lewat, boleh lagi.
        assert!(p.izinkan("masuk:1.2.3.4:a@b.id", 3, 60, 1061));
    }

    #[test]
    fn csp_dan_kebijakan_cache() {
        assert!(CSP.contains("'wasm-unsafe-eval'"));
        assert!(CSP.contains("frame-src 'self' https://www.youtube-nocookie.com"));
        assert!(CSP.contains("object-src 'none'"));
        assert!(CSP.contains("frame-ancestors 'self'"));
        assert_eq!(
            kebijakan_cache("/static/app.css"),
            "public, max-age=3600, must-revalidate"
        );
        assert_eq!(
            kebijakan_cache("/game/game.wasm"),
            "private, max-age=3600, must-revalidate"
        );
        assert_eq!(kebijakan_cache("/game/index.html"), "private, no-cache");
        assert_eq!(kebijakan_cache("/dashboard"), "no-store");
        assert_eq!(kebijakan_cache("/healthz"), "no-store");
        assert_eq!(kebijakan_cache("/materi/1/berkas/video"), "no-store");
    }

    /// Uji HTTP nyata mode produksi: header keamanan/HSTS, tanpa
    /// petunjuk demo, masuk admin env (cookie Secure), simpan avatar
    /// valid/invalid, parameter avatar + lazy di praktik, /readyz,
    /// dan pembatas laju masuk + asisten.
    #[tokio::test]
    async fn http_produksi_avatar_dan_batas_laju() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        // static/game sementara agar /readyz siap.
        let akar = std::env::temp_dir().join(format!("lms-m4-http-{}", uuid::Uuid::new_v4()));
        let game_dir = akar.join("static/game");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(game_dir.join("index.html"), "<html>game</html>").unwrap();
        std::fs::write(game_dir.join("game.wasm"), b"\0asm").unwrap();
        std::fs::write(game_dir.join("mq_js_bundle.js"), "// bundle uji").unwrap();

        let config = config_dari(&[
            ("LMS_ENV", "production"),
            ("LMS_ADMIN_EMAIL", "admin@contoh.id"),
            ("LMS_ADMIN_PASSWORD", "kata-sandi-panjang-123"),
        ])
        .unwrap();
        let mut state = state_uji(config);
        state.static_dir = akar.join("static");
        let app = buat_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .ok();
        });

        async fn minta(port: u16, permintaan: String) -> String {
            let mut aliran = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            aliran.write_all(permintaan.as_bytes()).await.unwrap();
            let mut isi = Vec::new();
            aliran.read_to_end(&mut isi).await.unwrap();
            String::from_utf8_lossy(&isi).into_owned()
        }
        fn get(port: u16, path: &str, cookie: Option<&str>) -> String {
            let cookie = cookie
                .map(|c| format!("Cookie: {c}\r\n"))
                .unwrap_or_default();
            format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{cookie}Connection: close\r\n\r\n"
            )
        }
        fn post_form(port: u16, path: &str, cookie: Option<&str>, isi: &str) -> String {
            let cookie = cookie
                .map(|c| format!("Cookie: {c}\r\n"))
                .unwrap_or_default();
            format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{cookie}\
                 Origin: http://127.0.0.1:{port}\r\n\
                 Content-Type: application/x-www-form-urlencoded\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{isi}",
                isi.len()
            )
        }

        // healthz/readyz + header keamanan.
        let r = minta(port, get(port, "/healthz", None)).await;
        assert!(r.contains("200"), "{r}");
        assert!(r.to_lowercase().contains("content-security-policy:"));
        assert!(r.to_lowercase().contains("wasm-unsafe-eval"));
        assert!(r.to_lowercase().contains("strict-transport-security:"));
        assert!(r.to_lowercase().contains("cache-control: no-store"));
        let r = minta(port, get(port, "/readyz", None)).await;
        assert!(
            r.contains("200") && r.contains("\"status\":\"siap\""),
            "{r}"
        );

        // Halaman masuk produksi: tanpa petunjuk demo.
        let r = minta(port, get(port, "/masuk", None)).await;
        assert!(r.contains("200"));
        assert!(!r.contains("siswa123"), "petunjuk demo bocor: {r}");

        // Masuk admin dari env -> cookie Secure.
        let r = minta(
            port,
            post_form(
                port,
                "/masuk",
                None,
                "email=admin%40contoh.id&kata_sandi=kata-sandi-panjang-123",
            ),
        )
        .await;
        assert!(r.contains("303"), "{r}");
        let cookie_baris = r
            .lines()
            .find(|b| b.to_lowercase().starts_with("set-cookie:"))
            .expect("set-cookie ada")
            .to_string();
        assert!(cookie_baris.contains("Secure"), "{cookie_baris}");
        assert!(cookie_baris.contains("HttpOnly"));
        assert!(cookie_baris.contains("SameSite=Lax"));
        let cookie = cookie_baris
            .split(':')
            .nth(1)
            .unwrap()
            .trim()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // Profil memuat pratinjau + pilihan avatar; ambil CSRF.
        let r = minta(port, get(port, "/profil", Some(&cookie))).await;
        assert!(r.contains("Avatar Praktik"), "{r}");
        assert!(r.contains("avatar-pratinjau"));
        let csrf = r
            .split("name=\"_csrf\" value=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .expect("csrf ada")
            .to_string();

        // Avatar tidak valid ditolak 400.
        let isi = format!(
            "_csrf={csrf}&avatar_pakaian=emas&avatar_aksesori=tidak-ada&avatar_topi=tidak-ada"
        );
        let r = minta(port, post_form(port, "/profil/avatar", Some(&cookie), &isi)).await;
        assert!(r.contains("400"), "{r}");

        // Avatar valid tersimpan dan diteruskan ke praktik.
        let isi = format!(
            "_csrf={csrf}&avatar_pakaian=biru&avatar_aksesori=kacamata&avatar_topi=topi-anyaman"
        );
        let r = minta(port, post_form(port, "/profil/avatar", Some(&cookie), &isi)).await;
        assert!(r.contains("303"), "{r}");
        let r = minta(port, get(port, "/praktik", Some(&cookie))).await;
        assert!(r.contains("avatar=biru-kacamata-topi-anyaman"), "{r}");
        assert!(r.contains("loading=\"lazy\""), "{r}");
        let r = minta(port, get(port, "/praktik?misi=ide-usaha", Some(&cookie))).await;
        assert!(
            r.contains("misi=ide-usaha&avatar=biru-kacamata-topi-anyaman")
                || r.contains("misi=ide-usaha&amp;avatar=biru-kacamata-topi-anyaman"),
            "{r}"
        );

        // CSS publik ter-cache + ETag.
        let r = minta(port, get(port, "/static/app.css", None)).await;
        assert!(r.to_lowercase().contains("cache-control: public"), "{r}");
        assert!(r.to_lowercase().contains("etag:"));

        // Pembatas laju asisten: 20/menit per pengguna, ke-21 = 429.
        let mut status_terakhir = String::new();
        for _ in 0..21 {
            let isi = format!("_csrf={csrf}&pertanyaan=apa+itu+NIB");
            status_terakhir = minta(port, post_form(port, "/asisten", Some(&cookie), &isi)).await;
        }
        assert!(status_terakhir.contains("429"), "{status_terakhir}");
        assert!(status_terakhir.to_lowercase().contains("retry-after:"));

        // Pembatas laju masuk: 10 percobaan/5 menit per IP+email.
        let mut status_terakhir = String::new();
        for _ in 0..11 {
            status_terakhir = minta(
                port,
                post_form(
                    port,
                    "/masuk",
                    None,
                    "email=bukan%40contoh.id&kata_sandi=salah-salah",
                ),
            )
            .await;
        }
        assert!(status_terakhir.contains("429"), "{status_terakhir}");

        server.abort();
        std::fs::remove_dir_all(&akar).ok();
    }

    /// Unifikasi LMS x Entrepreneur World (v0.14.0): SATU akun login
    /// lintas perangkat. /api/masuk mengembalikan token sesi yang sama
    /// dengan cookie website; /api/dasbor, progres misi, koin, dan
    /// inventaris jalan lewat Bearer tanpa Origin (jalur APK/EXE);
    /// penjaga Origin tetap menolak cookie lintas-asal.
    #[tokio::test]
    async fn unifikasi_api_bearer_dan_dasbor() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let config = Konfigurasi::pengembangan();
        let state = state_uji(config);
        let app = buat_router(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .ok();
        });

        async fn minta(port: u16, permintaan: String) -> String {
            let mut aliran = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            aliran.write_all(permintaan.as_bytes()).await.unwrap();
            let mut isi = Vec::new();
            aliran.read_to_end(&mut isi).await.unwrap();
            String::from_utf8_lossy(&isi).into_owned()
        }
        fn permintaan(
            port: u16,
            metode: &str,
            path: &str,
            header_tambahan: &str,
            isi: Option<&str>,
        ) -> String {
            let isi = isi.unwrap_or("");
            format!(
                "{metode} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n{header_tambahan}\r\n{isi}",
                isi.len()
            )
        }
        fn isi_body(r: &str) -> &str {
            r.split("\r\n\r\n").nth(1).unwrap_or("")
        }
        fn ambil_token(r: &str) -> String {
            let b = isi_body(r);
            let i = b.find("\"token\":\"").expect("token ada di balasan") + 9;
            let s = &b[i..];
            s[..s.find('"').expect("token terutup")].to_owned()
        }

        // Login JSON salah ->401 tanpa token.
        let r = minta(
            port,
            permintaan(
                port,
                "POST",
                "/api/masuk",
                "",
                Some(r#"{"email":"siswa@mulaiusaha.id","kata_sandi":"salah"}"#),
            ),
        )
        .await;
        assert!(r.contains("401"), "{r}");

        // Login JSON benar -> token sesi + identitas akun yang sama.
        let r = minta(
            port,
            permintaan(
                port,
                "POST",
                "/api/masuk",
                "",
                Some(r#"{"email":"siswa@mulaiusaha.id","kata_sandi":"siswa123"}"#),
            ),
        )
        .await;
        assert!(r.contains("200"), "{r}");
        assert!(isi_body(&r).contains("Budi Santoso"), "{r}");
        let token = ambil_token(&r);
        let bearer = format!("Authorization: Bearer {token}\r\n");

        // Preflight CORS /api/*.
        let r = minta(
            port,
            permintaan(
                port,
                "OPTIONS",
                "/api/masuk",
                "Origin: http://shell.apk\r\n",
                None,
            ),
        )
        .await;
        assert!(r.contains("204"), "{r}");
        assert!(
            r.to_lowercase()
                .contains("access-control-allow-origin: http://shell.apk"),
            "{r}"
        );

        // Dasbor Bearer tanpa Origin: identitas + status awal.
        let r = minta(port, permintaan(port, "GET", "/api/dasbor", &bearer, None)).await;
        assert!(r.contains("200"), "{r}");
        let b = isi_body(&r);
        assert!(b.contains("\"ok\":true"), "{b}");
        assert!(b.contains("Budi Santoso"), "{b}");
        assert!(b.contains("\"misi_selesai\":[]"), "{b}");
        assert!(b.contains("\"inventaris\":[0,0,0,0,0]"), "{b}");

        // Ringkasan ekonomi + inventaris lewat Bearer, Origin asing
        // ditolerir untuk Bearer (bukan cookie).
        let r = minta(
            port,
            permintaan(
                port,
                "POST",
                "/api/ringkasan-ekonomi",
                &format!("{bearer}X-EW-Event: 1\r\nOrigin: http://contoh.lain\r\n"),
                Some(r#"{"event_id":"ekonomi-1","koin":100,"nilai_usaha":140,"misi_harian_selesai":1,"inventaris":[2,0,1,0,0]}"#),
            ),
        )
        .await;
        assert!(r.contains("200"), "{r}");
        assert!(isi_body(&r).contains("\"koin\":100"), "{r}");

        // Selesaikan misi pertama lewat Bearer tanpa Origin sama sekali.
        let r = minta(
            port,
            permintaan(
                port,
                "POST",
                "/api/progres-game",
                &format!("{bearer}X-EW-Event: 1\r\n"),
                Some(r#"{"misi":"ide-usaha","event_id":"ide-usaha-selesai"}"#),
            ),
        )
        .await;
        assert!(r.contains("200"), "{r}");
        assert!(isi_body(&r).contains("\"ok\":true"), "{r}");
        assert!(isi_body(&r).contains("\"duplikat\":false"), "{r}");

        // Koin ikut bertambah (100 + hadiah25); badge + misi terekam.
        let r = minta(port, permintaan(port, "GET", "/api/dasbor", &bearer, None)).await;
        let b = isi_body(&r).to_owned();
        assert!(b.contains("\"koin\":125"), "{b}");
        assert!(b.contains("\"misi_selesai\":[\"ide-usaha\"]"), "{b}");
        assert!(b.contains("Ide Usaha"), "{b}");
        assert!(b.contains("\"inventaris\":[2,0,1,0,0]"), "{b}");

        // Cookie + Origin asing TETAP ditolak (CSRF tetap dijaga).
        // Ambil cookie lewat form login (Origin sama host).
        let r_form = minta(
            port,
            format!(
                "POST /masuk HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Origin: http://127.0.0.1:{port}\r\n\
                 Content-Type: application/x-www-form-urlencoded\r\n\
                 Content-Length: 47\r\nConnection: close\r\n\r\n\
                 email=siswa%40mulaiusaha.id&kata_sandi=siswa123"
            ),
        )
        .await;
        let _ = r;
        let cookie = r_form
            .to_lowercase()
            .split("set-cookie:")
            .nth(1)
            .and_then(|s| s.split(';').next())
            .map(|s| s.trim().to_owned())
            .expect("cookie sesi terbit");
        let r = minta(
            port,
            permintaan(
                port,
                "POST",
                "/api/progres-game",
                &format!("Cookie: {cookie}\r\nX-EW-Event: 1\r\nOrigin: http://jahat.example\r\n"),
                Some(r#"{"misi":"modal-awal","event_id":"modal-awal-selesai"}"#),
            ),
        )
        .await;
        assert!(r.contains("403"), "cookie lintas-asal wajib403: {r}");

        server.abort();
    }
}
