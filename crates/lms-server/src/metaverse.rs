//! Dunia bersama multiplayer (metaverse Entrepreneur World).
//!
//! Hub WebSocket di `/ws`: klien menukar sesi login LMS untuk TIKET
//! WS sekali pakai berumur pendek (`POST /api/ws-tiket` →
//! `GET /ws?tiket=` — token sesi tidak pernah masuk URL), lalu semua
//! pesan teks dipisah `|` dengan
//! escape `\`→`\\`, `|`→`\p`, newline→`\n` (protokol ringan tanpa
//! dependensi JSON di klien game). C→S: `G` gerak, `K` chat, `E` emote,
//! `P` profil, `A` aksi (misalnya misi kelompok), `Q` keluar. S→C:
//! `S` sapa+posisi tersimpan, `D` distrik/ruang, `J`/`L` masuk/keluar,
//! `R` gerak, `C` chat, `X` emote, `F` profil, `T` galat/info, `O`
//! daftar online, `W` koreksi posisi, `N` status misi kelompok.
//!
//! Keamanan: validasi kecepatan/lompat/batas dunia (anti teleport dan
//! speed hack), rate limit chat, filter kasar, mute/kick admin, laporan,
//! kapasitas global + instance per ruang/distrik bila ramai, dan posisi
//! terakhir dipersistensikan ke `dunia_posisi`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use rusqlite::params;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

use crate::{epoch_sekarang, notifikasi, AppState, Pengguna};

/// Batas pemain per ruang/instance distrik (target performa ≥20).
const CAP_RUANG: usize = 20;
/// Batas pemain global di satu server (env `EW_KAPASITAS_DUNIA`).
const CAP_GLOBAL_DEFAULT: usize = 60;
/// Kecepatan horizontal maksimum (satuan/detik) — lari normal ±8,4;
/// di atas ini dianggap speed hack.
const KECEPATAN_MAKS: f32 = 16.0;
/// Lompatan vertikal maksimum per pesan gerak (±40 ms) — lompat normal
/// <1 satuan; di atas ini dianggap teleport.
const LOMPAT_MAKS: f32 = 2.0;
/// Jeda minimum antar pesan gerak (ms) — klien mengirim ±15 Hz.
const JEDA_GERAK_MS: u64 = 40;
/// Radius aktivitas misi kelompok di Plaza Pusat (pusat 0,5).
const RADIUS_KELOMPOK: f32 = 10.0;
/// Hadiah misi kelompok per peserta (EW Coin).
const HADIAH_KELOMPOK: i64 = 25;
/// Jendela (detik) peserta menekan "gabung" agar dihitung bersama.
const JENDULA_KELOMPOK: i64 = 20;

/// Nomor sesi unik (menjaga sesi lama tidak menghapus sesi baru saat
/// akun yang sama login dua kali).
static NOMOR_SESI: AtomicU64 = AtomicU64::new(1);

/// Kapasitas global (env `EW_KAPASITAS_DUNIA`, default 60).
fn cap_global() -> usize {
    std::env::var("EW_KAPASITAS_DUNIA")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(CAP_GLOBAL_DEFAULT)
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Satu baris distrik dari `shared/distrik.csv` (sumber data bersama
/// dengan klien — dijaga oleh uji `distrik_sama_dengan_shared`).
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DistrikServer {
    pub nama: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub radius: f32,
}

/// Tabel distrik hasil parse CSV (sekali saat pertama dipakai).
pub fn distrik_server() -> &'static [DistrikServer] {
    static D: OnceLock<Vec<DistrikServer>> = OnceLock::new();
    D.get_or_init(|| {
        include_str!("../../../shared/distrik.csv")
            .lines()
            .filter(|baris| !baris.trim().is_empty())
            .filter_map(|baris| {
                let f: Vec<&str> = baris.split('|').collect();
                if f.len() != 6 {
                    return None;
                }
                Some(DistrikServer {
                    nama: f[0].to_owned(),
                    x: f[1].parse().ok()?,
                    y: f[2].parse().ok()?,
                    z: f[3].parse().ok()?,
                    radius: f[5].parse().ok()?,
                })
            })
            .collect()
    })
}

/// Indeks distrik terdekat dari posisi (tanpa jarak potong — sama
/// dengan cara klien memilih label distrik untuk HUD/minimap).
pub fn distrik_dari_posisi(x: f32, z: f32) -> usize {
    let tabel = distrik_server();
    let mut terbaik = 0usize;
    let mut jarak2_terbaik = f32::MAX;
    for (i, d) in tabel.iter().enumerate() {
        let dx = x - d.x;
        let dz = z - d.z;
        let jarak2 = dx * dx + dz * dz;
        if jarak2 < jarak2_terbaik {
            jarak2_terbaik = jarak2;
            terbaik = i;
        }
    }
    terbaik
}

/// Escape satu bidang pesan protokol.
pub fn escape(teks: &str) -> String {
    let mut hasil = String::with_capacity(teks.len());
    for c in teks.chars() {
        match c {
            '\\' => hasil.push_str("\\\\"),
            '|' => hasil.push_str("\\p"),
            '\n' => hasil.push_str("\\n"),
            '\r' => {}
            _ => hasil.push(c),
        }
    }
    hasil
}

/// Balik dari [`escape`].
pub fn unescape(teks: &str) -> String {
    let mut hasil = String::with_capacity(teks.len());
    let mut karakter = teks.chars();
    while let Some(c) = karakter.next() {
        if c != '\\' {
            if c != '\n' && c != '\r' {
                hasil.push(c);
            }
            continue;
        }
        match karakter.next() {
            Some('\\') => hasil.push('\\'),
            Some('p') => hasil.push('|'),
            Some('n') => hasil.push('\n'),
            Some(lain) => hasil.push(lain),
            None => {}
        }
    }
    hasil
}

/// Filter kasar sederhana (kata kasar Indonesia + Inggris umum).
fn kata_kasar(teks: &str) -> bool {
    const DAFTAR: &[&str] = &[
        "anjing", "bangsat", "kontol", "memek", "goblok", "babi", "bajingan", "fuck", "shit",
        "bitch", "pantek", "kampret",
    ];
    let huruf_besar = teks.to_lowercase();
    DAFTAR.iter().any(|kata| huruf_besar.contains(kata))
}

/// Validasi gerak murni (unit-test): kecepatan horizontal, lompatan
/// vertikal, dan batas dunia 512×512 (±256) + ketinggian wajar.
pub fn gerak_valid(lama: (f32, f32, f32), baru: (f32, f32, f32), dt_ms: u64) -> bool {
    let (x0, y0, z0) = lama;
    let (x1, y1, z1) = baru;
    if !x1.is_finite() || !y1.is_finite() || !z1.is_finite() {
        return false;
    }
    let _ = (y0, z0);
    if x1.abs() > 256.0 || z1.abs() > 256.0 || y1 < -12.0 || y1 > 90.0 {
        return false;
    }
    let dt = (dt_ms.max(1) as f32) / 1000.0;
    let dx = x1 - x0;
    let dz = z1 - z0;
    let horizontal = (dx * dx + dz * dz).sqrt();
    if horizontal / dt > KECEPATAN_MAKS {
        return false;
    }
    let dy = y1 - y0;
    if dy > LOMPAT_MAKS || dy < -KECEPATAN_MAKS * dt * 2.5 {
        return false;
    }
    true
}

/// Satu pemain yang sedang terhubung ke dunia.
pub struct PemainHub {
    pub nama: String,
    pub role: String,
    pub sesi: u64,
    pub distrik: usize,
    pub ruang: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub heading: f32,
    pub anim: u8,
    pub tx: UnboundedSender<String>,
    /// Waktu (epoch ms) pesan gerak terakhir diterima.
    pub gerak_terakhir: u64,
    /// Waktu (epoch detik) chat terakhir lolos rate limit.
    pub chat_terakhir: VecDeque<i64>,
    /// Di-mute sampai epoch detik ini (0 = tidak dimute).
    pub mute_sampai: i64,
    /// Waktu (epoch detik) terakhir menekan "gabung" misi kelompok.
    pub kelompok_tekan: i64,
    /// Posisi berubah sejak penyimpanan terakhir.
    pub kotor: bool,
    /// Menyala bila sesi harus ditutup (kick/duplikat login).
    pub lepas: Arc<AtomicBool>,
}

impl PemainHub {
    fn peran_admin(&self) -> bool {
        self.role == "admin" || self.role == "pemedit"
    }
}

/// State hub dunia bersama (dibagikan ke semua sesi WS).
#[derive(Default)]
pub struct Hub {
    pub pemain: HashMap<i64, PemainHub>,
}

impl Hub {
    pub fn baru() -> Arc<Mutex<Hub>> {
        Arc::new(Mutex::new(Hub::default()))
    }

    /// Jumlah pemain aktif (untuk dasbor).
    pub fn online(&self) -> usize {
        self.pemain.len()
    }

    /// Nama pemain online terurut id (untuk dasbor).
    pub fn nama_online(&self) -> Vec<String> {
        let mut ids: Vec<i64> = self.pemain.keys().copied().collect();
        ids.sort_unstable();
        ids.into_iter()
            .map(|id| {
                self.pemain
                    .get(&id)
                    .map(|p| p.nama.clone())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// Semua pengirim pesan (untuk siaran global).
    fn semua_tx(&self) -> Vec<UnboundedSender<String>> {
        self.pemain.values().map(|p| p.tx.clone()).collect()
    }

    /// Pengirim dalam satu lingkar minat (distrik + ruang), kecuali diri.
    fn lingkar_tx(&self, kecuali: i64, distrik: usize, ruang: u32) -> Vec<UnboundedSender<String>> {
        self.pemain
            .iter()
            .filter(|(id, p)| **id != kecuali && p.distrik == distrik && p.ruang == ruang)
            .map(|(_, p)| p.tx.clone())
            .collect()
    }

    /// Pilih ruang/instance yang masih muat untuk distrik.
    fn pilih_ruang(&self, distrik: usize) -> u32 {
        for ruang in 0..64u32 {
            let isi = self
                .pemain
                .values()
                .filter(|p| p.distrik == distrik && p.ruang == ruang)
                .count();
            if isi < CAP_RUANG {
                return ruang;
            }
        }
        64
    }
}

fn kirim_banyak(daftar: &[UnboundedSender<String>], teks: &str) {
    for tx in daftar {
        let _ = tx.send(teks.to_owned());
    }
}

fn siaran_online(hub: &Hub) -> String {
    let mut ids: Vec<i64> = hub.pemain.keys().copied().collect();
    ids.sort_unstable();
    let mut pesan = format!("O|{}", ids.len());
    for id in ids {
        if let Some(p) = hub.pemain.get(&id) {
            pesan.push('|');
            pesan.push_str(&escape(&p.nama));
        }
    }
    pesan
}

/// Tabel yang dipakai dunia bersama (idempoten, dipanggil dari
/// `buka_db_dengan_konfigurasi`).
pub fn inisialisasi(conn: &rusqlite::Connection) {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS dunia_posisi(
            pengguna_id INTEGER PRIMARY KEY,
            x REAL NOT NULL, y REAL NOT NULL, z REAL NOT NULL,
            heading REAL NOT NULL DEFAULT 0,
            distrik INTEGER NOT NULL DEFAULT 0,
            ruang INTEGER NOT NULL DEFAULT 0,
            diperbarui_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
         CREATE TABLE IF NOT EXISTS kelompok_event(
            pengguna_id INTEGER NOT NULL,
            event_id TEXT NOT NULL,
            koin INTEGER NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY(pengguna_id, event_id));
         CREATE TABLE IF NOT EXISTS metaverse_laporan(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            pelapor_id INTEGER NOT NULL,
            terlapor_id INTEGER NOT NULL,
            alasan TEXT NOT NULL,
            dibuat_pada TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);",
    )
    .expect("gagal membuat tabel dunia bersama");
}

/// Simpan posisi terakhir. Pemanggil memegang kunci `db` (urutan kunci
/// tetap: hub dulu, db sesudahnya — jangan dibalik).
fn simpan_posisi(db: &rusqlite::Connection, id: i64, p: &PemainHub) {
    db.execute(
        "INSERT INTO dunia_posisi(pengguna_id,x,y,z,heading,distrik,ruang,diperbarui_pada)
         VALUES(?1,?2,?3,?4,?5,?6,?7,CURRENT_TIMESTAMP)
         ON CONFLICT(pengguna_id) DO UPDATE SET x=?2,y=?3,z=?4,heading=?5,
         distrik=?6,ruang=?7,diperbarui_pada=CURRENT_TIMESTAMP",
        params![
            id,
            p.x,
            p.y,
            p.z,
            p.heading,
            p.distrik as i64,
            p.ruang as i64
        ],
    )
    .ok();
}

fn muat_posisi(db: &rusqlite::Connection, id: i64) -> Option<(f32, f32, f32, f32, usize)> {
    db.query_row(
        "SELECT x,y,z,heading,distrik FROM dunia_posisi WHERE pengguna_id=?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )
    .ok()
}

/// Handler HTTP: tukar TIKET WS sekali pakai (`?tiket=` dari POST
/// /api/ws-tiket) lalu upgrade WS. Token sesi LMS DITOLAK di URL
/// (audit: token tidak boleh berada di query string — log/proxy bisa
/// menyimpannya); tiket acak berumur pendek hanya berlaku sekali.
pub async fn handler_ws(
    State(state): State<AppState>,
    Query(kueri): Query<HashMap<String, String>>,
    ws: WebSocketUpgrade,
) -> Response {
    if kueri.contains_key("token") {
        return (
            StatusCode::UNAUTHORIZED,
            "token LMS tidak diizinkan di URL; minta tiket WS sekali pakai di POST /api/ws-tiket",
        )
            .into_response();
    }
    let Some(tiket) = kueri.get("tiket").map(|s| s.as_str()) else {
        return (
            StatusCode::UNAUTHORIZED,
            "tiket wajib: GET /ws?tiket=<dari POST /api/ws-tiket>",
        )
            .into_response();
    };
    let pengguna = match crate::tiket_ws_tukar(&state, tiket) {
        Ok(p) => p,
        Err(alasan) => {
            return (
                StatusCode::UNAUTHORIZED,
                format!("tiket WS {alasan}; minta lagi di POST /api/ws-tiket"),
            )
                .into_response()
        }
    };
    // Kapasitas global: admin tetap boleh masuk (untuk moderasi).
    let admin = pengguna.role == "admin" || pengguna.role == "pemedit";
    {
        let hub = state.metaverse.lock().unwrap();
        if hub.pemain.len() >= cap_global() && !admin {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "dunia penuh, coba lagi nanti",
            )
                .into_response();
        }
    }
    ws.on_upgrade(move |socket| sesi_dunia(state, socket, pengguna))
}

/// Sesi satu pemain: baca pesan klien, terapkan ke hub, teruskan
/// keluaran dari kanal. Berakhir saat klien putus/kick/`Q`.
async fn sesi_dunia(state: AppState, socket: WebSocket, pengguna: Pengguna) {
    let (mut tulis, mut baca) = socket.split();
    let (tx, mut rx) = unbounded_channel::<String>();
    let lepas = Arc::new(AtomicBool::new(false));
    let sesi_saya = NOMOR_SESI.fetch_add(1, Ordering::Relaxed);

    // Posisi tersimpan (kunci db dilepas sebelum kunci hub diambil).
    let tersimpan = {
        let db = state.db.lock().unwrap();
        muat_posisi(&db, pengguna.id)
    };
    let (x0, y0, z0, heading0, distrik0) = match tersimpan {
        Some((x, y, z, h, d)) => (x, y, z, h, d.min(distrik_server().len().saturating_sub(1))),
        None => (0.0, 0.0, 5.0, 0.0, distrik_dari_posisi(0.0, 5.0)),
    };

    // Daftar ke hub; login duplikat lama dilepas (sesi lamanya batal).
    let (distrik_saya, ruang_saya, lingkar_awal, semua_awal, online_awal) = {
        let mut hub = state.metaverse.lock().unwrap();
        if let Some(lama) = hub.pemain.remove(&pengguna.id) {
            let _ = lama.lepas.store(true, Ordering::Relaxed);
        }
        let ruang = hub.pilih_ruang(distrik0);
        hub.pemain.insert(
            pengguna.id,
            PemainHub {
                nama: pengguna.nama.clone(),
                role: pengguna.role.clone(),
                sesi: sesi_saya,
                distrik: distrik0,
                ruang,
                x: x0,
                y: y0,
                z: z0,
                heading: heading0,
                anim: 0,
                tx: tx.clone(),
                gerak_terakhir: 0,
                chat_terakhir: VecDeque::new(),
                mute_sampai: 0,
                kelompok_tekan: 0,
                kotor: false,
                lepas: lepas.clone(),
            },
        );
        let lingkar = hub.lingkar_tx(pengguna.id, distrik0, ruang);
        let semua = hub.semua_tx();
        let online = siaran_online(&hub);
        (distrik0, ruang, lingkar, semua, online)
    };

    // Sapa diri: id, nama, posisi (ada=1 bila ada simpanan), distrik.
    let nama_distrik = distrik_server()
        .get(distrik_saya)
        .map(|d| d.nama.clone())
        .unwrap_or_else(|| "Dunia".to_owned());
    let ada_pos = tersimpan.is_some() as u8;
    let _ = tx.send(format!(
        "S|{}|{}|{}|{}|{}|{}",
        pengguna.id,
        escape(&pengguna.nama),
        x0,
        y0,
        z0,
        ada_pos
    ));
    let _ = tx.send(format!(
        "D|{}|{}|{}",
        distrik_saya,
        ruang_saya,
        escape(&nama_distrik)
    ));
    // Pemain sekitar (untuk avatar yang sudah ada).
    let sekitar_awal = sekitar(&state, pengguna.id, distrik_saya, ruang_saya);
    println!(
        "gabung-ws: id={} distrik={} ruang={} sekitar={}",
        pengguna.id,
        distrik_saya,
        ruang_saya,
        sekitar_awal.len()
    );
    for (id_lain, (nama, x, y, z, h, a)) in sekitar_awal {
        let _ = tx.send(format!(
            "J|{}|{}|{}|{}|{}|{}|{}",
            id_lain,
            escape(&nama),
            x,
            y,
            z,
            h,
            a
        ));
    }
    // Beritahu lingkar + seluruh dunia.
    kirim_banyak(
        &lingkar_awal,
        &format!(
            "J|{}|{}|{}|{}|{}|{}|{}",
            pengguna.id,
            escape(&pengguna.nama),
            x0,
            y0,
            z0,
            heading0,
            0
        ),
    );
    kirim_banyak(&semua_awal, &online_awal);

    let mut tik = tokio::time::interval(std::time::Duration::from_millis(500));
    tik.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        if lepas.load(Ordering::Relaxed) {
            let _ = tx.send("T|Kamu dikeluarkan moderator dari dunia.".to_owned());
            break;
        }
        tokio::select! {
            masuk = baca.next() => {
                match masuk {
                    Some(Ok(Message::Text(teks))) => {
                        if !proses_teks(&state, pengguna.id, &teks.to_string()).await {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(balik))) => {
                        let _ = tulis.send(Message::Pong(balik)).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
            keluar = rx.recv() => {
                match keluar {
                    Some(teks) => {
                        if tulis.send(Message::Text(teks.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            _ = tik.tick() => {
                // Simpan posisi berkala bila berubah (throttle ±5 dtk).
                let perlu = {
                    let hub = state.metaverse.lock().unwrap();
                    hub.pemain.get(&pengguna.id)
                        .map(|p| p.sesi == sesi_saya && p.kotor)
                        .unwrap_or(false)
                };
                if perlu {
                    let mut hub = state.metaverse.lock().unwrap();
                    let sesi_sama = hub.pemain.get(&pengguna.id)
                        .map(|p| p.sesi == sesi_saya).unwrap_or(false);
                    if sesi_sama {
                        if let Some(p) = hub.pemain.get_mut(&pengguna.id) {
                            p.kotor = false;
                            let db = state.db.lock().unwrap();
                            simpan_posisi(&db, pengguna.id, p);
                        }
                    }
                }
            }
        }
    }

    // Bersih: simpan posisi terakhir + siarkan keluar (hanya bila entri
    // masih milik sesi ini — login ganda tidak boleh menghapus sesi baru).
    {
        let mut hub = state.metaverse.lock().unwrap();
        let milik_saya = hub
            .pemain
            .get(&pengguna.id)
            .map(|p| p.sesi == sesi_saya)
            .unwrap_or(false);
        if milik_saya {
            let (distrik_akhir, ruang_akhir) = hub
                .pemain
                .get(&pengguna.id)
                .map(|p| (p.distrik, p.ruang))
                .unwrap_or((distrik_saya, ruang_saya));
            if let Some(p) = hub.pemain.remove(&pengguna.id) {
                let db = state.db.lock().unwrap();
                simpan_posisi(&db, pengguna.id, &p);
            }
            let lingkar = hub.lingkar_tx(pengguna.id, distrik_akhir, ruang_akhir);
            let semua = hub.semua_tx();
            let online = siaran_online(&hub);
            kirim_banyak(&lingkar, &format!("L|{}", pengguna.id));
            kirim_banyak(&semua, &online);
        }
    }
}

/// Info ringkas pemain sekitar untuk pesan `J`.
fn sekitar(
    state: &AppState,
    kecuali: i64,
    distrik: usize,
    ruang: u32,
) -> Vec<(i64, (String, f32, f32, f32, f32, u8))> {
    let hub = state.metaverse.lock().unwrap();
    let mut ids: Vec<i64> = hub
        .pemain
        .iter()
        .filter(|(id, p)| **id != kecuali && p.distrik == distrik && p.ruang == ruang)
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    ids.into_iter()
        .filter_map(|id| {
            let p = hub.pemain.get(&id)?;
            Some((id, (p.nama.clone(), p.x, p.y, p.z, p.heading, p.anim)))
        })
        .collect()
}

/// Proses satu pesan teks dari klien. `false` = sesi berakhir (`Q`).
async fn proses_teks(state: &AppState, id: i64, teks: &str) -> bool {
    let bagian: Vec<&str> = teks.split('|').collect();
    if bagian.is_empty() {
        return true;
    }
    match bagian[0] {
        "G" => {
            if bagian.len() >= 6 {
                let x: f32 = bagian[1].parse().unwrap_or(f32::NAN);
                let y: f32 = bagian[2].parse().unwrap_or(f32::NAN);
                let z: f32 = bagian[3].parse().unwrap_or(f32::NAN);
                let heading: f32 = bagian[4].parse().unwrap_or(0.0);
                let anim: u8 = bagian[5].parse().unwrap_or(0).min(9);
                gerak(state, id, x, y, z, heading, anim);
            }
            true
        }
        "K" => {
            if bagian.len() >= 4 {
                let kanal = unescape(bagian[1]);
                let ke = unescape(bagian[2]);
                let isi = unescape(bagian[3]);
                chat(state, id, &kanal, &ke, &isi).await;
            }
            true
        }
        "E" => {
            if bagian.len() >= 2 {
                let jenis: u8 = bagian[1].parse().unwrap_or(0).min(9);
                let hasil = {
                    let hub = state.metaverse.lock().unwrap();
                    hub.pemain
                        .get(&id)
                        .map(|p| (p.nama.clone(), hub.lingkar_tx(id, p.distrik, p.ruang)))
                };
                if let Some((nama, lingkar)) = hasil {
                    kirim_banyak(&lingkar, &format!("X|{}|{}|{}", id, escape(&nama), jenis));
                }
            }
            true
        }
        "P" => {
            if bagian.len() >= 2 {
                if let Ok(target) = bagian[1].parse::<i64>() {
                    profil(state, id, target);
                }
            }
            true
        }
        "A" => {
            if bagian.len() >= 2 && bagian[1] == "gabung" {
                kelompok_gabung(state, id);
            }
            true
        }
        "Q" => false,
        _ => true,
    }
}

/// Terima gerak: validasi anti teleport/speed hack + siaran ke lingkar
/// minat (distrik + ruang sama).
fn gerak(state: &AppState, id: i64, x: f32, y: f32, z: f32, heading: f32, anim: u8) {
    let now = epoch_ms();
    let mut hub = state.metaverse.lock().unwrap();

    // Ambil referensi pemain untuk validasi.
    let (distrik_lama, ruang_lama, nama, tx_saya, ditolak) = {
        let Some(p) = hub.pemain.get_mut(&id) else {
            return;
        };
        // Rate: ≥40 ms antar pesan (klien ±15 Hz punya margin).
        if now.saturating_sub(p.gerak_terakhir) < JEDA_GERAK_MS {
            return;
        }
        let dt = now.saturating_sub(p.gerak_terakhir).max(1);
        p.gerak_terakhir = now;
        let lama = (p.x, p.y, p.z);
        if !gerak_valid(lama, (x, y, z), dt) {
            let koreksi = format!("W|{}|{}|{}", p.x, p.y, p.z);
            let _ = p.tx.send(koreksi);
            return;
        }
        p.x = x;
        p.y = y;
        p.z = z;
        if heading.is_finite() {
            p.heading = heading;
        }
        p.anim = anim;
        p.kotor = true;
        (p.distrik, p.ruang, p.nama.clone(), p.tx.clone(), false)
    };
    let _ = ditolak;

    let pesan_gerak = format!("R|{}|{}|{}|{}|{}|{}", id, x, y, z, heading, anim);
    let lingkar_lama = hub.lingkar_tx(id, distrik_lama, ruang_lama);
    // Log gerak hanya bila LMS_LOG_GERAK=1 — uji beban membaca t_ms dari
    // baris ini untuk assert span broadcast; default mati (produksi tenang).
    if std::env::var("LMS_LOG_GERAK").as_deref() == Ok("1") {
        println!(
            "gerak: id={id} ruang={ruang_lama} penerima={} t_ms={}",
            lingkar_lama.len(),
            epoch_ms()
        );
    }
    kirim_banyak(&lingkar_lama, &pesan_gerak);

    // Pindah distrik? (ruang baru bila instance penuh)
    let distrik_baru = distrik_dari_posisi(x, z);
    if distrik_baru != distrik_lama {
        let ruang_baru = hub.pilih_ruang(distrik_baru);
        kirim_banyak(&lingkar_lama, &format!("L|{}", id));
        if let Some(p) = hub.pemain.get_mut(&id) {
            p.distrik = distrik_baru;
            p.ruang = ruang_baru;
        }
        let nama_distrik = distrik_server()
            .get(distrik_baru)
            .map(|d| d.nama.clone())
            .unwrap_or_default();
        let _ = tx_saya.send(format!(
            "D|{}|{}|{}",
            distrik_baru,
            ruang_baru,
            escape(&nama_distrik)
        ));
        let lingkar_baru = hub.lingkar_tx(id, distrik_baru, ruang_baru);
        kirim_banyak(
            &lingkar_baru,
            &format!(
                "J|{}|{}|{}|{}|{}|{}|{}",
                id,
                escape(&nama),
                x,
                y,
                z,
                heading,
                anim
            ),
        );
        // Anggota distrik baru → pemain yang pindah: tanpa ini pemain tak
        // pernah menerima J untuk yang sudah ada di sana (avatar hilang
        // selamanya sampai saling menyentuh distrik lagi).
        let anggota_baru: Vec<(i64, String, f32, f32, f32, f32, u8)> = hub
            .pemain
            .iter()
            .filter(|(pid, p)| **pid != id && p.distrik == distrik_baru && p.ruang == ruang_baru)
            .map(|(pid, p)| (*pid, p.nama.clone(), p.x, p.y, p.z, p.heading, p.anim))
            .collect();
        for (id_lain, nama_lain, x_lain, y_lain, z_lain, h_lain, a_lain) in anggota_baru {
            let _ = tx_saya.send(format!(
                "J|{}|{}|{}|{}|{}|{}|{}",
                id_lain,
                escape(&nama_lain),
                x_lain,
                y_lain,
                z_lain,
                h_lain,
                a_lain
            ));
        }
    }
}

/// Chat global/distrik/bisik + rate limit, filter kasar, mute.
async fn chat(state: &AppState, id: i64, kanal: &str, ke: &str, isi: &str) {
    let sekarang = epoch_sekarang();
    let isi_bersih: String = isi.trim().chars().take(200).collect();
    if isi_bersih.is_empty() {
        return;
    }

    // Perintah admin/pelaporan.
    if isi_bersih.starts_with('/') {
        perintah(state, id, &isi_bersih);
        return;
    }

    if kata_kasar(&isi_bersih) {
        let tx = {
            let hub = state.metaverse.lock().unwrap();
            hub.pemain.get(&id).map(|p| p.tx.clone())
        };
        if let Some(tx) = tx {
            let _ = tx.send("T|Pesan mengandung kata kasar dan tidak dikirim.".to_owned());
        }
        return;
    }

    // Rate limit + mute.
    let (tx, distrik, ruang, nama) = {
        let mut hub = state.metaverse.lock().unwrap();
        let Some(p) = hub.pemain.get_mut(&id) else {
            return;
        };
        if p.mute_sampai > sekarang {
            let sisa = p.mute_sampai - sekarang;
            let tx = p.tx.clone();
            let _ = tx.send(format!("T|Kamu dimute {} detik lagi.", sisa));
            return;
        }
        // 6 pesan / 10 detik.
        while p.chat_terakhir.front().is_some_and(|t| *t <= sekarang - 10) {
            p.chat_terakhir.pop_front();
        }
        if p.chat_terakhir.len() >= 6 {
            let tx = p.tx.clone();
            let _ = tx.send("T|Terlalu cepat mengirim chat. Tunggu sebentar.".to_owned());
            return;
        }
        p.chat_terakhir.push_back(sekarang);
        (p.tx.clone(), p.distrik, p.ruang, p.nama.clone())
    };

    let pesan = format!(
        "C|{}|{}|{}|{}",
        escape(kanal),
        escape(&nama),
        id,
        escape(&isi_bersih)
    );
    match kanal {
        "bisik" => {
            let target = {
                let hub = state.metaverse.lock().unwrap();
                hub.pemain
                    .iter()
                    .find(|(_, p)| p.nama.eq_ignore_ascii_case(ke))
                    .map(|(tid, p)| (*tid, p.tx.clone()))
            };
            match target {
                Some((tid, tx_tujuan)) if tid != id => {
                    let _ = tx_tujuan.send(pesan.clone());
                    let _ = tx.send(pesan); // gema ke pengirim
                }
                _ => {
                    let _ = tx.send("T|Pemain target tidak online.".to_owned());
                }
            }
        }
        "distrik" => {
            let lingkar = {
                let hub = state.metaverse.lock().unwrap();
                hub.lingkar_tx(id, distrik, ruang)
            };
            kirim_banyak(&lingkar, &pesan);
            let _ = tx.send(pesan); // gema agar pengirim tahu terkirim
        }
        _ => {
            // global: semua_tx sudah termasuk pengirim (tanpa gema
            // duplikat), tetap aman bila tx pengirim sudah lepas.
            let semua = {
                let hub = state.metaverse.lock().unwrap();
                hub.semua_tx()
            };
            kirim_banyak(&semua, &pesan);
        }
    }
}

/// Perintah chat: `/kick`, `/mute`, `/lapor`.
fn perintah(state: &AppState, id: i64, teks: &str) {
    let mut bagian = teks.split_whitespace();
    let cmd = bagian.next().unwrap_or("");
    let argumen: Vec<&str> = bagian.collect();
    let (tx_saya, saya_admin) = {
        let hub = state.metaverse.lock().unwrap();
        match hub.pemain.get(&id) {
            Some(p) => (p.tx.clone(), p.peran_admin()),
            None => return,
        }
    };
    match cmd {
        "/kick" => {
            if !saya_admin {
                let _ = tx_saya.send("T|Perintah hanya untuk moderator.".to_owned());
                return;
            }
            let Some(target_nama) = argumen.first() else {
                let _ = tx_saya.send("T|Pakai: /kick NAMA".to_owned());
                return;
            };
            let target = {
                let hub = state.metaverse.lock().unwrap();
                hub.pemain
                    .iter()
                    .find(|(_, p)| p.nama.eq_ignore_ascii_case(target_nama))
                    .map(|(_tid, p)| (p.tx.clone(), p.lepas.clone()))
            };
            match target {
                Some((tx_target, lepas)) => {
                    let _ = tx_target.send("T|Kamu dikeluarkan moderator.".to_owned());
                    lepas.store(true, Ordering::Relaxed);
                    let _ = tx_saya.send(format!("T|{} dikeluarkan.", target_nama));
                }
                None => {
                    let _ = tx_saya.send("T|Pemain tidak ditemukan.".to_owned());
                }
            }
        }
        "/mute" => {
            if !saya_admin {
                let _ = tx_saya.send("T|Perintah hanya untuk moderator.".to_owned());
                return;
            }
            let Some(target_nama) = argumen.first() else {
                let _ = tx_saya.send("T|Pakai: /mute NAMA [MENIT]".to_owned());
                return;
            };
            let menit: i64 = argumen
                .get(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or(5)
                .clamp(1, 60);
            let sekarang = epoch_sekarang();
            let hasil = {
                let mut hub = state.metaverse.lock().unwrap();
                hub.pemain
                    .iter_mut()
                    .find(|(_, p)| p.nama.eq_ignore_ascii_case(target_nama))
                    .map(|(_tid, p)| {
                        p.mute_sampai = sekarang + menit * 60;
                        let _ =
                            p.tx.send(format!("T|Kamu dimute {} menit oleh moderator.", menit));
                    })
            };
            if hasil.is_some() {
                let _ = tx_saya.send(format!("T|{} dimute {} menit.", target_nama, menit));
            } else {
                let _ = tx_saya.send("T|Pemain tidak ditemukan.".to_owned());
            }
        }
        "/lapor" => {
            let Some(target_nama) = argumen.first() else {
                let _ = tx_saya.send("T|Pakai: /lapor NAMA ALASAN".to_owned());
                return;
            };
            let alasan_mentah: String = argumen[1..].join(" ");
            let alasan: String = if alasan_mentah.trim().is_empty() {
                "tanpa keterangan".to_owned()
            } else {
                alasan_mentah.chars().take(200).collect()
            };
            let target_id = {
                let hub = state.metaverse.lock().unwrap();
                hub.pemain
                    .iter()
                    .find(|(_, p)| p.nama.eq_ignore_ascii_case(target_nama))
                    .map(|(tid, _)| *tid)
            };
            let Some(target_id) = target_id else {
                let _ = tx_saya.send("T|Pemain tidak ditemukan.".to_owned());
                return;
            };
            let db = state.db.lock().unwrap();
            db.execute(
                "INSERT INTO metaverse_laporan(pelapor_id,terlapor_id,alasan) VALUES(?1,?2,?3)",
                params![id, target_id, alasan],
            )
            .ok();
            let admin_ids: Vec<i64> = db
                .prepare("SELECT id FROM pengguna WHERE role='admin' AND status='aktif'")
                .ok()
                .and_then(|mut stmt| {
                    stmt.query_map([], |r| r.get(0))
                        .ok()
                        .map(|mut rows| rows.filter_map(|r| r.ok()).collect())
                })
                .unwrap_or_default();
            for admin_id in admin_ids {
                notifikasi(
                    &db,
                    admin_id,
                    "Laporan chat dunia bersama",
                    &format!("Pemain ID {} melaporkan {}: {}", id, target_nama, alasan),
                );
            }
            let _ = tx_saya.send("T|Laporan terkirim ke moderator.".to_owned());
        }
        _ => {
            let _ = tx_saya
                .send("T|Perintah: /lapor NAMA ALASAN; moderator: /kick /mute NAMA.".to_owned());
        }
    }
}

/// Profil ringkas pemain lain (untuk interaksi dekat).
fn profil(state: &AppState, dari_id: i64, target_id: i64) {
    let (tx, info) = {
        let hub = state.metaverse.lock().unwrap();
        let Some(pengirim) = hub.pemain.get(&dari_id) else {
            return;
        };
        let tx = pengirim.tx.clone();
        let info = hub.pemain.get(&target_id).map(|p| p.nama.clone());
        (tx, info)
    };
    let Some(nama) = info else {
        let _ = tx.send("T|Pemain tidak online.".to_owned());
        return;
    };
    let db = state.db.lock().unwrap();
    let role: String = db
        .query_row(
            "SELECT role FROM pengguna WHERE id=?1",
            params![target_id],
            |r| r.get(0),
        )
        .unwrap_or_default();
    let koin: i64 = db
        .query_row(
            "SELECT koin FROM ringkasan_ekonomi WHERE pengguna_id=?1",
            params![target_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let badge: String = db
        .query_row(
            "SELECT m.judul FROM progres_game pg JOIN misi m ON m.id=pg.misi_id
             WHERE pg.pengguna_id=?1 ORDER BY pg.id DESC LIMIT 1",
            params![target_id],
            |r| r.get(0),
        )
        .unwrap_or_default();
    drop(db);
    let _ = tx.send(format!(
        "F|{}|{}|{}|{}|{}",
        target_id,
        escape(&nama),
        escape(&role),
        koin,
        escape(&badge)
    ));
}

/// Misi kelompok: ≥2 pemain dalam radius Plaza Pusat yang menekan
/// "gabung" dalam jendela 20 detik → hadiah masuk akun masing-masing.
/// CAP ANTI-FARMING: maksimal 1× hadiah per akun per hari (idempoten
/// via PK `kelompok_event` + `event_id` harian) — menekan berulang
/// dalam cooldown tidak menambah koin; akun yang sudah klaim mendapat
/// pesan `N|cooldown`, hanya akun yang benar-benar dikreditkan yang
/// mendapat `N|sukses`.
fn kelompok_gabung(state: &AppState, id: i64) {
    let sekarang = epoch_sekarang();
    let (tx_saya, dekat_plaza_saya, peserta) = {
        let mut hub = state.metaverse.lock().unwrap();
        // Catat tekanan + data diri dulu (pinjam get_mut selesai di sini).
        let (tx_saya, dekat_saya, distrik, ruang) = {
            let Some(p) = hub.pemain.get_mut(&id) else {
                return;
            };
            p.kelompok_tekan = sekarang;
            let dekat =
                ((p.x).powi(2) + (p.z - 5.0).powi(2)).sqrt() <= RADIUS_KELOMPOK && p.y.abs() <= 6.0;
            (p.tx.clone(), dekat, p.distrik, p.ruang)
        };
        let mut peserta: Vec<(i64, UnboundedSender<String>)> = Vec::new();
        if dekat_saya {
            for (pid, q) in hub.pemain.iter() {
                let dekat = ((q.x).powi(2) + (q.z - 5.0).powi(2)).sqrt() <= RADIUS_KELOMPOK
                    && q.y.abs() <= 6.0
                    && q.distrik == distrik
                    && q.ruang == ruang;
                if dekat && q.kelompok_tekan + JENDULA_KELOMPOK >= sekarang {
                    peserta.push((*pid, q.tx.clone()));
                }
            }
        }
        (tx_saya, dekat_saya, peserta)
    };
    println!(
        "kelompok: id={id} dekat={dekat_plaza_saya} peserta={}",
        peserta.len()
    );

    if !dekat_plaza_saya {
        let _ = tx_saya.send(
            "N|galat|Misi kelompok hanya di Plaza Pusat — berjalan ke pusat kota dulu.".to_owned(),
        );
        return;
    }
    if peserta.len() < 2 {
        let _ = tx_saya.send(format!(
            "N|menunggu|Ajak minimal 1 teman ke Plaza Pusat lalu tekan Gabung bersama. ({})",
            peserta.len()
        ));
        return;
    }

    // Kredit hadiah idempoten per akun: CAP harian 1×/akun (bukan
    // per-menit — audit farming koin). `event_id` harian + PK
    // (pengguna_id,event_id) menolak baris kedua, sehingga tekan
    // berulang dalam cooldown TIDAK menambah koin. Pesan dikirim
    // PER AKUN: `N|sukses` hanya bila baris baru + koin benar-benar
    // naik; yang sudah klaim hari ini mendapat `N|cooldown` jelas.
    let event_id = format!("kelompok-harian-{}", sekarang / 86_400);
    let db = state.db.lock().unwrap();
    for (pid, tx) in &peserta {
        let baru = match db.execute(
            "INSERT INTO kelompok_event(pengguna_id,event_id,koin) VALUES(?1,?2,?3)",
            params![*pid, event_id, HADIAH_KELOMPOK],
        ) {
            Ok(n) => n == 1,
            Err(_) => {
                // Gagal INSERT: hanya "sudah ada" yang berarti cooldown;
                // galat nyata dilaporkan, tanpa klaim apa pun.
                let ada: i64 = db
                    .query_row(
                        "SELECT COUNT(*) FROM kelompok_event
                         WHERE pengguna_id=?1 AND event_id=?2",
                        params![*pid, event_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(-1);
                if ada != 1 {
                    println!("kelompok: event gagal pid={pid} (bukan duplikat)");
                    let _ = tx.send("N|galat|Pencatatan hadiah gagal. Coba lagi nanti.".to_owned());
                    continue;
                }
                false
            }
        };
        if baru {
            // UPSERT: baris ringkasan dibuat bila belum ada, supaya
            // "+25" benar-benar masuk (bukan UPDATE yang senyap nol).
            let ok_koin = db
                .execute(
                    "INSERT INTO ringkasan_ekonomi
                         (pengguna_id,koin,nilai_usaha,misi_harian_selesai,diperbarui_pada)
                     VALUES(?1,?2,0,0,CURRENT_TIMESTAMP)
                     ON CONFLICT(pengguna_id) DO UPDATE SET
                         koin=koin+?2, diperbarui_pada=CURRENT_TIMESTAMP",
                    params![*pid, HADIAH_KELOMPOK],
                )
                .is_ok();
            if !ok_koin {
                // Kredit gagal → baris event ditarik supaya tidak
                // mengunci klaim tanpa koin.
                db.execute(
                    "DELETE FROM kelompok_event WHERE pengguna_id=?1 AND event_id=?2",
                    params![*pid, event_id],
                )
                .ok();
                println!("kelompok: kredit gagal pid={pid}");
                let _ = tx.send("N|galat|Hadiah gagal dicatat. Coba lagi nanti.".to_owned());
                continue;
            }
            notifikasi(
                &db,
                *pid,
                "Misi kelompok selesai",
                &format!(
                    "Kerja sama tim di Plaza Pusat: +{} EW Coin masuk akunmu.",
                    HADIAH_KELOMPOK
                ),
            );
            let _ = tx.send(format!(
                "N|sukses|Kerja sama tim tercatat. +{} EW Coin masuk akunmu.",
                HADIAH_KELOMPOK
            ));
        } else {
            // Sudah menerima hadiah hari ini → cooldown yang jelas.
            let _ = tx.send(
                "N|cooldown|Hadiah kelompok hari ini sudah kamu terima \
                 (maks 1× per hari). Tekan GABUNG lagi besok."
                    .to_owned(),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Uji unit (tanpa jaringan): escape, distrik CSV, validasi gerak, filter.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn escape_balik_untuk_karakter_khusus() {
        for asli in [
            "sederhana",
            "ada|pipa",
            "balik\\slash",
            "baris\nbaru",
            "gabung|\\p\n",
        ] {
            assert_eq!(unescape(&escape(asli)), asli, "untuk {asli:?}");
        }
    }

    #[test]
    fn distrik_csv_terbaca_dan_plaza_pusat_pertama() {
        let tabel = distrik_server();
        assert_eq!(tabel.len(), 28, "jumlah distrik harus sama dengan game");
        assert_eq!(tabel[0].nama, "Plaza Pusat");
        assert_eq!(distrik_dari_posisi(0.0, 5.0), 0);
        assert_eq!(distrik_dari_posisi(-56.0, 5.0), 2);
        assert_eq!(distrik_dari_posisi(176.0, 176.0), 27);
    }

    #[test]
    fn gerak_valid_menolak_teleport_dan_speed_hack() {
        // Normal: jalan 1 satuan dalam 100 ms.
        assert!(gerak_valid((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), 100));
        // Teleport horizontal 100 satuan.
        assert!(!gerak_valid((0.0, 0.0, 0.0), (100.0, 0.0, 0.0), 100));
        // Speed hack: 30 satuan/detik.
        assert!(!gerak_valid((0.0, 0.0, 0.0), (3.0, 0.0, 0.0), 100));
        // Lompat wajar.
        assert!(gerak_valid((0.0, 0.0, 0.0), (0.0, 0.5, 0.0), 100));
        // Naik mendadak 20 satuan.
        assert!(!gerak_valid((0.0, 0.0, 0.0), (0.0, 20.0, 0.0), 100));
        // Di luar batas dunia.
        assert!(!gerak_valid((0.0, 0.0, 0.0), (300.0, 0.0, 0.0), 100));
        // NaN ditolak.
        assert!(!gerak_valid((0.0, 0.0, 0.0), (f32::NAN, 0.0, 0.0), 100));
    }

    #[test]
    fn filter_kasar_menangkap_kata_terlarang() {
        assert!(kata_kasar("dasar ANJING lo"));
        assert!(kata_kasar("you fucker"));
        assert!(!kata_kasar("semangat belajar ya"));
    }

    /// Audit farming koin: hadiah kelompok maks 1×/hari/akun. Menekan
    /// GABUNG berulang dalam cooldown TIDAK menambah koin, akun yang
    /// sudah klaim hanya menerima `N|cooldown`, dan `N|sukses` hanya
    /// sampai ke akun yang benar-benar dikreditkan.
    #[test]
    fn kelompok_harian_cooldown_tidak_menambah_koin() {
        use std::path::PathBuf;
        let config = crate::Konfigurasi::pengembangan();
        let db = crate::buka_db_dengan_konfigurasi(std::path::Path::new(":memory:"), &config);
        let state = AppState {
            db: Arc::new(Mutex::new(db)),
            static_dir: PathBuf::from("static"),
            data_dir: std::env::temp_dir(),
            config,
            pembatas: Arc::new(Mutex::new(crate::PembatasLaju::default())),
            metaverse: Hub::baru(),
            tiket_ws: Arc::new(Mutex::new(HashMap::new())),
        };
        // Tiga akun uji + baris ringkasan (koin awal 0).
        {
            let conn = state.db.lock().unwrap();
            for (id, nama) in [(71i64, "UjiA"), (72, "UjiB"), (73, "UjiC")] {
                conn.execute(
                    "INSERT INTO pengguna
                     (id,nama,email,kata_sandi_hash,role,status,bio,kota,
                      avatar_pakaian,avatar_aksesori,avatar_topi)
                     VALUES(?1,?2,?3,'x','siswa','aktif','','',0,0,0)",
                    params![id, nama, format!("{nama}@uji.id")],
                )
                .expect("insert pengguna uji");
                conn.execute(
                    "INSERT INTO ringkasan_ekonomi
                     (pengguna_id,koin,nilai_usaha,misi_harian_selesai)
                     VALUES(?1,0,0,0)",
                    params![id],
                )
                .expect("insert ringkasan uji");
            }
        }
        let koin = |id: i64| -> i64 {
            state
                .db
                .lock()
                .unwrap()
                .query_row(
                    "SELECT koin FROM ringkasan_ekonomi WHERE pengguna_id=?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(-1)
        };
        let jumlah_event = || -> i64 {
            state
                .db
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM kelompok_event", [], |r| r.get(0))
                .unwrap()
        };
        // Dua pemain berdiri di Plaza Pusat (0,5), masing-masing dengan
        // kanal pesan sendiri untuk memeriksa pesan per akun.
        let mut penerima: Vec<tokio::sync::mpsc::UnboundedReceiver<String>> = Vec::new();
        {
            let mut hub = state.metaverse.lock().unwrap();
            for (id, nama) in [(71i64, "UjiA"), (72, "UjiB")] {
                let (tx, rx) = unbounded_channel();
                penerima.push(rx);
                hub.pemain.insert(
                    id,
                    PemainHub {
                        nama: nama.to_owned(),
                        role: "siswa".to_owned(),
                        sesi: id as u64,
                        distrik: 0,
                        ruang: 0,
                        x: 0.0,
                        y: 0.0,
                        z: 5.0,
                        heading: 0.0,
                        anim: 0,
                        tx,
                        gerak_terakhir: 0,
                        chat_terakhir: VecDeque::new(),
                        mute_sampai: 0,
                        kelompok_tekan: 0,
                        kotor: false,
                        lepas: Arc::new(AtomicBool::new(false)),
                    },
                );
            }
        }
        let (mut rx1, mut rx2) = (penerima.remove(0), penerima.remove(0));

        // Tekan pertama oleh A: baru 1 pemain → menunggu (belum kredit).
        kelompok_gabung(&state, 71);
        let m = rx1.try_recv().expect("pesan utk A");
        assert!(m.starts_with("N|menunggu"), "A menunggu teman: {m}");
        assert_eq!(koin(71), 0, "belum ada kredit saat menunggu");

        // B ikut menekan → DUA-DUANYA dikreditkan, `N|sukses` hanya
        // ke yang benar-benar dikreditkan.
        kelompok_gabung(&state, 72);
        let m1 = rx1.try_recv().expect("pesan sukses utk A");
        let m2 = rx2.try_recv().expect("pesan sukses utk B");
        assert!(m1.starts_with("N|sukses"), "A dikreditkan: {m1}");
        assert!(m2.starts_with("N|sukses"), "B dikreditkan: {m2}");
        assert_eq!((koin(71), koin(72)), (25, 25), "kedua akun +25");
        assert_eq!(jumlah_event(), 2, "satu baris per akun");

        // WAJIB (audit): tekan GABUNG BERULANG dalam cooldown →
        // koin TIDAK bertambah, yang datang hanya pesan cooldown.
        kelompok_gabung(&state, 71);
        kelompok_gabung(&state, 72);
        kelompok_gabung(&state, 71);
        for (label, rx) in [("A", &mut rx1), ("B", &mut rx2)] {
            let mut lihat_sukses = false;
            while let Ok(m) = rx.try_recv() {
                assert!(
                    m.starts_with("N|cooldown"),
                    "{label} tidak boleh dapat sukses saat cooldown: {m}"
                );
                assert!(m.contains("1× per hari"), "pesan cooldown jelas: {m}");
                lihat_sukses |= m.starts_with("N|sukses");
            }
            assert!(!lihat_sukses, "{label} tidak menerima sukses di cooldown");
        }
        assert_eq!(
            (koin(71), koin(72)),
            (25, 25),
            "tekan berulang dalam cooldown TIDAK menambah koin"
        );
        assert_eq!(jumlah_event(), 2, "baris event tidak bertambah");

        // Akun BARU yang menekan masih dikreditkan (sukses), sementara
        // akun lama tetap cooldown — pesan sukses ≠ broadcast buta.
        {
            let mut hub = state.metaverse.lock().unwrap();
            let (tx, rx) = unbounded_channel();
            penerima.push(rx);
            hub.pemain.insert(
                73,
                PemainHub {
                    nama: "UjiC".to_owned(),
                    role: "siswa".to_owned(),
                    sesi: 73,
                    distrik: 0,
                    ruang: 0,
                    x: 0.0,
                    y: 0.0,
                    z: 5.0,
                    heading: 0.0,
                    anim: 0,
                    tx,
                    gerak_terakhir: 0,
                    chat_terakhir: VecDeque::new(),
                    mute_sampai: 0,
                    kelompok_tekan: 0,
                    kotor: false,
                    lepas: Arc::new(AtomicBool::new(false)),
                },
            );
        }
        let mut rx3 = penerima.remove(0);
        kelompok_gabung(&state, 73);
        let m3 = rx3.try_recv().expect("pesan utk C");
        assert!(
            m3.starts_with("N|sukses"),
            "C yang belum klaim hari ini: {m3}"
        );
        assert_eq!(koin(73), 25, "C dikreditkan penuh");
        // A & B yang sudah klaim tetap mendapat cooldown, bukan sukses.
        for (label, rx) in [("A", &mut rx1), ("B", &mut rx2)] {
            while let Ok(m) = rx.try_recv() {
                assert!(
                    !m.starts_with("N|sukses"),
                    "{label} sudah klaim hari ini tidak boleh sukses lagi: {m}"
                );
            }
        }
        assert_eq!(jumlah_event(), 3, "hanya akun baru yang menambah baris");
    }
}
