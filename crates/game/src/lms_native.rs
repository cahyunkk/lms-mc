//! Klien LMS native (EXE Windows) — SATU akun dengan website & APK.
//!
//! HTTP/1.1 polos lewat `std::net::TcpStream` (tanpa dependensi baru,
//! tanpa TLS: server LMS lokal `http://`). Semua permintaan memakai
//! `Authorization: Bearer <token>` dari tabel sesi yang sama dengan
//! cookie website. Progres yang belum tersampaikan ditahan di antrean
//! offline sementara (`entrepreneur-world-antrean.txt` di samping
//! save) dan dikirim ulang saat server terjangkau — cache sementara,
//! bukan progres lokal terpisah.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

/// Hasil pekerjaan latar untuk layar (dikirim dari thread jaringan).
pub enum Balas {
    /// Login: token sesi (sukses) atau pesan galat.
    Masuk(Result<String, String>),
    /// Ringkasan dasbor dari server.
    Dasbor(Result<Dasbor, String>),
    /// Jumlah item yang masih tersisa di antrean offline.
    Kirim(usize),
}

/// Ringkasan dasbor /api/dasbor.
#[derive(Default, Clone)]
pub struct Dasbor {
    pub nama: String,
    pub email: String,
    pub avatar: String,
    pub koin: i64,
    /// (judul misi, ruangan, hadiah).
    pub badges: Vec<(String, String, i64)>,
    pub misi_selesai: Vec<String>,
    pub inventaris: [i64; 5],
}

struct Tujuan {
    host: String,
    port: u16,
}

fn tujuan_dari(server: &str) -> Result<Tujuan, String> {
    let s = server.trim().trim_end_matches('/');
    if s.starts_with("https://") {
        return Err("Server LMS harus http:// (EXE tidak memakai TLS).".to_owned());
    }
    let s = s
        .strip_prefix("http://")
        .ok_or("Alamat server harus diawali http://")?;
    let s = s.split('/').next().unwrap_or(s);
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (
            h.to_owned(),
            p.parse::<u16>().map_err(|_| "Port server tidak valid")?,
        ),
        _ => (s.to_owned(), 80),
    };
    if host.is_empty() {
        return Err("Host server kosong.".to_owned());
    }
    Ok(Tujuan { host, port })
}

fn parse_http(teks: &str) -> Result<(u16, String), String> {
    let pertama = teks.lines().next().ok_or("Balasan server kosong")?;
    let status: u16 = pertama
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("Balasan server bukan HTTP")?;
    let (kepala, body) = teks
        .split_once("\r\n\r\n")
        .map(|(k, b)| (k.to_ascii_lowercase(), b.to_owned()))
        .unwrap_or_default();
    let body = if kepala.contains("transfer-encoding: chunked") {
        dechunk(&body)
    } else {
        body
    };
    Ok((status, body))
}

/// Buka framing chunked sederhana (hex size per blok, akhir "0").
fn dechunk(teks: &str) -> String {
    let mut out = String::new();
    let mut sisa = teks;
    loop {
        let Some(nl) = sisa.find("\r\n") else { break };
        let ukuran_hex = sisa[..nl].trim();
        let ukuran = usize::from_str_radix(ukuran_hex, 16).unwrap_or(0);
        if ukuran == 0 {
            break;
        }
        let mulai = nl + 2;
        if sisa.len() < mulai + ukuran {
            break;
        }
        out.push_str(&sisa[mulai..mulai + ukuran]);
        sisa = &sisa[mulai + ukuran..];
        if sisa.starts_with("\r\n") {
            sisa = &sisa[2..];
        }
    }
    out
}

fn kirim_http(
    tujuan: &Tujuan,
    metode: &str,
    path: &str,
    token: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let addrs = (tujuan.host.as_str(), tujuan.port)
        .to_socket_addrs()
        .map_err(|e| format!("Alamat server tidak terpecahkan: {e}"))?;
    let alamat = addrs
        .into_iter()
        .next()
        .ok_or("Alamat server tidak terpecahkan")?;
    let mut aliran =
        TcpStream::connect_timeout(&alamat, Duration::from_millis(4000)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                "Server LMS tidak terjangkau (koneksi habis waktu).".to_owned()
            } else {
                format!("Koneksi ke server gagal: {e}")
            }
        })?;
    aliran
        .set_read_timeout(Some(Duration::from_millis(8000)))
        .ok();
    aliran
        .set_write_timeout(Some(Duration::from_millis(8000)))
        .ok();
    let body = body.unwrap_or("");
    let mut req = format!(
        "{metode} {path} HTTP/1.1\r\nHost: {}:{}\r\n\
         Connection: close\r\nAccept-Encoding: identity\r\n",
        tujuan.host, tujuan.port
    );
    if !token.is_empty() {
        req.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if metode == "POST" {
        req.push_str("Content-Type: application/json\r\nX-EW-Event: 1\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    req.push_str(body);
    aliran
        .write_all(req.as_bytes())
        .map_err(|e| format!("Gagal menulis permintaan: {e}"))?;
    let mut buf = Vec::new();
    aliran
        .read_to_end(&mut buf)
        .map_err(|e| format!("Gagal membaca balasan: {e}"))?;
    parse_http(&String::from_utf8_lossy(&buf))
}

// ---------- pembantu JSON (respon serde_json ringkas, tanpa crate) ----------

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn cari_kunci<'a>(isi: &'a str, kunci: &str) -> Option<&'a str> {
    let pola = format!("\"{kunci}\":");
    let i = isi.find(&pola)? + pola.len();
    Some(isi[i..].trim_start())
}

/// Nilai string setelah `"kunci":` (escape JSON dasar di-unescape).
fn json_string(isi: &str, kunci: &str) -> Option<String> {
    let sisa = cari_kunci(isi, kunci)?;
    let rest = sisa.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn json_bilangan(isi: &str, kunci: &str) -> Option<i64> {
    let sisa = cari_kunci(isi, kunci)?;
    let akhir = sisa
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '+'))
        .unwrap_or(sisa.len());
    sisa[..akhir].parse().ok()
}

fn json_daftar_bilangan(isi: &str, kunci: &str) -> Vec<i64> {
    let Some(sisa) = cari_kunci(isi, kunci) else {
        return Vec::new();
    };
    let Some(rest) = sisa.strip_prefix('[') else {
        return Vec::new();
    };
    let Some(tutup) = rest.find(']') else {
        return Vec::new();
    };
    rest[..tutup]
        .split(',')
        .filter_map(|x| x.trim().parse::<i64>().ok())
        .collect()
}

/// Potong objek JSON setelah marker (mis. `"pengguna":{`) sampai
/// kurung kurawal penutupnya (dengan penghitung, aman terhadap {}).
fn blok_objek<'a>(isi: &'a str, marker: &str) -> Option<&'a str> {
    let i = isi.find(marker)? + marker.len();
    let sisa = &isi[i..];
    let mut kedalaman = 1usize;
    let mut dalam_string = false;
    let mut escape = false;
    for (idx, c) in sisa.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' if dalam_string => escape = true,
            '"' => dalam_string = !dalam_string,
            '{' if !dalam_string => kedalaman += 1,
            '}' if !dalam_string => {
                kedalaman -= 1;
                if kedalaman == 0 {
                    return Some(&sisa[..idx]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Daftar string di dalam array (untuk `misi_selesai`).
fn json_daftar_string(isi: &str, kunci: &str) -> Vec<String> {
    let Some(sisa) = cari_kunci(isi, kunci) else {
        return Vec::new();
    };
    let Some(rest) = sisa.strip_prefix('[') else {
        return Vec::new();
    };
    let Some(tutup) = rest.find(']') else {
        return Vec::new();
    };
    let daerah = &rest[..tutup];
    let bytes = daerah.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        i += 1;
        let mut teks = String::new();
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                teks.push(bytes[i + 1] as char);
                i += 2;
            } else if bytes[i] == b'"' {
                i += 1;
                break;
            } else {
                let ch = daerah[i..].chars().next().unwrap_or('?');
                teks.push(ch);
                i += ch.len_utf8();
            }
        }
        out.push(teks);
    }
    out
}

// ---------- sesi (string k=v, file terpisah dari save i32) ----------

fn folder_simpan() -> PathBuf {
    if let Ok(jalur) = std::env::var("EW_SAVE_PATH") {
        if !jalur.trim().is_empty() {
            let p = PathBuf::from(jalur);
            if let Some(d) = p.parent() {
                return d.to_path_buf();
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            return d.to_path_buf();
        }
    }
    PathBuf::from(".")
}

pub fn jalur_sesi() -> PathBuf {
    folder_simpan().join("entrepreneur-world-sesi.txt")
}

pub fn jalur_antrean() -> PathBuf {
    folder_simpan().join("entrepreneur-world-antrean.txt")
}

/// Simpan sesi aplikasi: server, email, token (satu akun lintas device).
pub fn simpan_sesi(server: &str, email: &str, token: &str) {
    let isi = format!(
        "server={}\nemail={}\ntoken={}\n",
        server.trim(),
        email.trim(),
        token.trim()
    );
    let _ = std::fs::write(jalur_sesi(), isi);
}

/// (server, email, token) — default server http://127.0.0.1:3100.
pub fn baca_sesi() -> (String, String, String) {
    let mut server = std::env::var("EW_LMS_SERVER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:3100".to_owned());
    let mut email = String::new();
    let mut token = String::new();
    if let Ok(isi) = std::fs::read_to_string(jalur_sesi()) {
        for baris in isi.lines() {
            if let Some((k, v)) = baris.split_once('=') {
                match k.trim() {
                    "server" if !v.trim().is_empty() => server = v.trim().to_owned(),
                    "email" => email = v.trim().to_owned(),
                    "token" => token = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
    }
    (server, email, token)
}

pub fn hapus_sesi() {
    let _ = std::fs::remove_file(jalur_sesi());
}

// ---------- antrean offline sementara ----------

static KUNCI_ANTRE: Mutex<()> = Mutex::new(());

fn baca_antrean() -> Vec<(String, String)> {
    let Ok(isi) = std::fs::read_to_string(jalur_antrean()) else {
        return Vec::new();
    };
    isi.lines()
        .filter_map(|b| {
            let (path, body) = b.split_once('\t')?;
            Some((path.to_owned(), body.to_owned()))
        })
        .collect()
}

fn tulis_antrean(item: &[(String, String)]) {
    if item.is_empty() {
        let _ = std::fs::remove_file(jalur_antrean());
        return;
    }
    let isi: String = item
        .iter()
        .map(|(p, b)| format!("{p}\t{}\n", b.replace('\n', " ")))
        .collect();
    let _ = std::fs::write(jalur_antrean(), isi);
}

/// Tambah satu permintaan ke antrean offline + kirim bila server ada.
pub fn antre_lalu_kirim(path: &str, body: String) {
    {
        let _g = KUNCI_ANTRE.lock().unwrap_or_else(|e| e.into_inner());
        let mut semua = baca_antrean();
        let kunci = (path.to_owned(), body);
        if !semua.contains(&kunci) {
            semua.push(kunci);
            tulis_antrean(&semua);
        }
    }
    let (server, _, token) = baca_sesi();
    if token.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let _ = kirim_antrean(&server, &token);
    });
}

/// Kirim semua antrean (FIFO). Berhenti pada galat sementara; buang
/// item yang ditolak permanen (4xx selain 401/409/429). Idempoten
/// di sisi server (UNIQUE event_id) membuat pengiriman ulang aman.
pub fn kirim_antrean(server: &str, token: &str) -> usize {
    if token.is_empty() {
        return baca_antrean().len();
    }
    let _g = KUNCI_ANTRE.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(tujuan) = tujuan_dari(server) else {
        return baca_antrean().len();
    };
    loop {
        let semua = baca_antrean();
        let Some((path, body)) = semua.first() else {
            break;
        };
        match kirim_http(&tujuan, "POST", path, token, Some(body)) {
            Ok((200..=299, _)) => tulis_antrean(&semua[1..]),
            // 409 = misi prasyarat; 401/403 = sesi; 429 = laju.
            Ok((409, _)) | Ok((401, _)) | Ok((403, _)) | Ok((429, _)) => break,
            Ok((400..=499, _)) => tulis_antrean(&semua[1..]),
            _ => break, // offline / 5xx: coba lagi nanti
        }
    }
    baca_antrean().len()
}

/// Kirim antrean di thread terpisah; hasil (sisa) dikirim ke `tx`.
pub fn kirim_antrean_async(server: String, token: String, tx: Sender<Balas>) {
    std::thread::spawn(move || {
        let sisa = kirim_antrean(&server, &token);
        let _ = tx.send(Balas::Kirim(sisa));
    });
}

// ---------- API ----------

/// POST /api/masuk -> token sesi (tabel sesi yang sama dengan website).
pub fn login(server: &str, email: &str, sandi: &str) -> Result<String, String> {
    let tujuan = tujuan_dari(server)?;
    let body = format!(
        "{{\"email\":\"{}\",\"kata_sandi\":\"{}\"}}",
        json_escape(email),
        json_escape(sandi)
    );
    let (status, isi) = kirim_http(&tujuan, "POST", "/api/masuk", "", Some(&body))?;
    if status != 200 {
        return Err(json_string(&isi, "pesan").unwrap_or_else(|| format!("HTTP {status} masuk.")));
    }
    json_string(&isi, "token").ok_or_else(|| "Balasan server tanpa token.".to_owned())
}

/// POST /api/ws-tiket -> tiket pendek; token LMS hanya di header Bearer.
pub fn tiket_ws(server: &str, token: &str) -> Result<String, String> {
    if token.is_empty() {
        return Err("Sesi LMS tidak ada. Masuk lagi.".to_owned());
    }
    let tujuan = tujuan_dari(server)?;
    let (status, isi) = kirim_http(&tujuan, "POST", "/api/ws-tiket", token, Some("{}"))?;
    if status != 200 {
        return Err(json_string(&isi, "pesan")
            .unwrap_or_else(|| format!("Tiket WebSocket ditolak (HTTP {status}).")));
    }
    let tiket = json_string(&isi, "tiket")
        .ok_or_else(|| "Server tidak mengembalikan tiket WebSocket.".to_owned())?;
    if !(8..=128).contains(&tiket.len())
        || !tiket
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Format tiket WebSocket tidak valid.".to_owned());
    }
    Ok(tiket)
}

/// GET /api/dasbor -> ringkasan akun (koin, badge, misi, inventaris).
pub fn ambil_dasbor(server: &str, token: &str) -> Result<Dasbor, String> {
    let tujuan = tujuan_dari(server)?;
    let (status, isi) = kirim_http(&tujuan, "GET", "/api/dasbor", token, None)?;
    if status == 401 {
        return Err("Sesi berakhir — masuk kembali.".to_owned());
    }
    if status != 200 {
        return Err(format!("HTTP {status} dasbor."));
    }
    let mut d = Dasbor::default();
    if let Some(p) = blok_objek(&isi, "\"pengguna\":{") {
        d.nama = json_string(p, "nama").unwrap_or_default();
        d.email = json_string(p, "email").unwrap_or_default();
        d.avatar = json_string(p, "avatar").unwrap_or_default();
    }
    if let Some(e) = blok_objek(&isi, "\"ekonomi\":{") {
        d.koin = json_bilangan(e, "koin").unwrap_or(0);
    }
    let inv = json_daftar_bilangan(&isi, "inventaris");
    for (i, v) in inv.iter().take(5).enumerate() {
        d.inventaris[i] = *v;
    }
    // badges: array objek — potong manual (blok_objek hanya untuk {}).
    if let Some(i) = isi.find("\"badges\":[") {
        let sisa = &isi[i + "\"badges\":[".len()..];
        if let Some(tutup) = sisa.find("],\"misi_selesai\"") {
            let isi_badges = &sisa[..tutup];
            let mut sisa = isi_badges;
            while let Some(mulai) = sisa.find('{') {
                let Some(akhir) = sisa[mulai..].find('}') else {
                    break;
                };
                let obj = &sisa[mulai..mulai + akhir];
                d.badges.push((
                    json_string(obj, "judul").unwrap_or_default(),
                    json_string(obj, "ruangan").unwrap_or_default(),
                    json_bilangan(obj, "hadiah").unwrap_or(0),
                ));
                sisa = &sisa[mulai + akhir + 1..];
            }
        }
    }
    d.misi_selesai = json_daftar_string(&isi, "misi_selesai");
    Ok(d)
}

/// Login + dasbor sekaligus (dipakai thread layar masuk).
pub fn masuk_dan_dasbor(
    server: &str,
    email: &str,
    sandi: &str,
) -> Result<(String, Dasbor), String> {
    let token = login(server, email, sandi)?;
    let dasbor = ambil_dasbor(server, &token).unwrap_or_default();
    Ok((token, dasbor))
}

// ---------- penanaman status server ke simpanan lokal ----------

/// Peta warna avatar -> indeks skin bawaan (sama dengan jembatan JS
/// EW_SKIN_DARI_WARNA di halaman game).
pub const SKIN_DARI_WARNA: [i32; 6] = [0, 3, 16, 2, 17, 23];

/// Parse slug avatar `warna-aksesori-topi` (komponen boleh mengandung
/// strip, mis. `tidak-ada` / `topi-anyaman`) -> kode 0..n per bagian.
pub fn avatar_dari_slug(slug: &str) -> (i32, i32, i32) {
    let (warna_teks, sisa) = slug.split_once('-').unwrap_or((slug, ""));
    let mut w = crate::AVATAR_WARNA
        .iter()
        .position(|(s, _, _)| *s == warna_teks)
        .unwrap_or(0);
    let mut a = 0usize;
    let mut sisa_topi = "";
    for (i, (s, _)) in crate::AVATAR_AKSESORI.iter().enumerate() {
        if sisa == *s {
            a = i;
            sisa_topi = "";
            break;
        }
        if sisa.starts_with(&format!("{s}-")) {
            a = i;
            sisa_topi = &sisa[s.len() + 1..];
            break;
        }
    }
    if sisa_topi.is_empty() && sisa != crate::AVATAR_AKSESORI[a].0 {
        sisa_topi = sisa; // aksesori tidak dikenal: coba selamatkan topi
    }
    let mut t = 0usize;
    for (i, (s, _)) in crate::AVATAR_TOPI.iter().enumerate() {
        if sisa_topi == *s || sisa_topi.ends_with(&format!("-{s}")) {
            t = i;
            break;
        }
    }
    w = w.min(crate::AVATAR_WARNA.len() - 1);
    (w as i32, a as i32, t as i32)
}

/// Tanam status akun dari server ke simpanan lokal (misi, avatar ->
/// skin, koin bila lokal masih segar). Dipakai saat boot bertoken dan
/// saat menekan MASUK DUNIA — sumber kebenaran tetap server.
pub fn tanam_status_save(d: &Dasbor) {
    let mut misi = [0i32, 0, 0];
    for slug in &d.misi_selesai {
        match slug.as_str() {
            "ide-usaha" => misi[0] = 1,
            "modal-awal" => misi[1] = 1,
            "tantangan-usaha" => misi[2] = 1,
            _ => {}
        }
    }
    if misi[2] == 1 {
        misi[1] = 1;
    }
    if misi[1] == 1 {
        misi[0] = 1;
    }
    crate::tulis_simpanan_native(&[("misi0", misi[0]), ("misi1", misi[1]), ("misi2", misi[2])]);
    let (w, a, t) = avatar_dari_slug(&d.avatar);
    crate::tulis_simpanan_native(&[("avatar0", w), ("avatar1", a), ("avatar2", t)]);
    let skin = SKIN_DARI_WARNA.get(w as usize).copied().unwrap_or(0);
    crate::tulis_simpanan_native(&[
        ("skin_sumber", 0),
        ("skin_indeks", skin),
        ("skin_model", -1),
        ("skin_npc", -1),
        ("skin_npc_indeks", -1),
    ]);
    // Koin: bila simpanan lokal masih pemain baru (belum pernah main
    // di perangkat ini), pakai koin server agar dasbor EXE konsisten
    // dengan website. Sesudah itu ekonomi lokal yang jalan (sinkron
    // bolak-balik lewat /api/ringkasan-ekonomi).
    if crate::muat_field(0) == -99999 && d.koin > 0 && d.koin <= i64::from(i32::MAX) {
        crate::tulis_simpanan_native(&[("eko0", d.koin as i32)]);
    }
}

/// Boot bertoken: ambil dasbor (bila server ada) lalu tanam status
/// SEBELUM dunia/ekonomi diinisialisasi. Offline = diam, lanjut lokal.
pub fn seed_awal_dari_server() {
    let (server, _, token) = baca_sesi();
    if token.is_empty() {
        return;
    }
    if let Ok(d) = ambil_dasbor(&server, &token) {
        tanam_status_save(&d);
    }
}
