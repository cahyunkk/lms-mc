//! Klien dunia bersama (metaverse) untuk game Entrepreneur World.
//!
//! Satu API untuk dua transport: EXE/Windows memakai WebSocket RFC6455
//! hand-rolled di thread terpisah (hanya std + TCP), sedangkan web/APK
//! (wasm) memakai glue JavaScript `io.env.ew_ws_*` di `index.html`.
//! Protokol teks dipisah `|` dengan escape `\`→`\\`, `|`→`\p`,
//! newline→`\n` — sama dengan server `lms-server/src/metaverse.rs`.

use std::collections::{HashMap, VecDeque};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Protokol
// ---------------------------------------------------------------------------

/// Escape satu bidang pesan (sama dengan server).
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

/// Status koneksi ke server dunia.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Mati,
    Menyambung,
    Terhubung,
}

/// Antrean bersama antara loop game dan thread transport.
pub struct Jaring {
    pub status: Status,
    /// Pesan keluar (game → server).
    pub keluar: VecDeque<String>,
    /// Pesan masuk (server → game).
    pub masuk: VecDeque<String>,
    /// Galat transport terakhir (untuk pesan sistem).
    pub galat: Option<String>,
}

impl Jaring {
    fn baru() -> Self {
        Jaring {
            status: Status::Mati,
            keluar: VecDeque::new(),
            masuk: VecDeque::new(),
            galat: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Transport wasm (web/APK): glue JS io.env.ew_ws_*
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn ew_ws_buka() -> i32;
    fn ew_ws_status() -> i32;
    fn ew_ws_kirim(ptr: i32, panjang: i32);
    fn ew_ws_ukuran() -> i32;
    fn ew_ws_baca(tujuan: i32, kap: i32) -> i32;
    fn ew_ws_tutup();
    fn ew_muat_mv(indeks: i32) -> i32;
    fn ew_simpan_mv(a: i32, b: i32, c: i32);
}

// ---------------------------------------------------------------------------
// Transport native (EXE): WebSocket RFC6455 hand-rolled di thread.
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
mod ws_native {
    use super::{Jaring, Status};
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// `ws://host:port/path?query` → (host, port, path).
    fn parse_url(url: &str) -> Option<(String, u16, String)> {
        let sisa = url
            .strip_prefix("ws://")
            .or_else(|| url.strip_prefix("wss://"))?;
        // wss (TLS) tidak didukung transport lokal; server default http.
        let (hostport, path) = match sisa.find('/') {
            Some(i) => (&sisa[..i], &sisa[i..]),
            None => (sisa, "/"),
        };
        let (host, port) = match hostport.rfind(':') {
            Some(i) => (
                hostport[..i].to_owned(),
                hostport[i + 1..].parse().unwrap_or(80),
            ),
            None => (hostport.to_owned(), 80),
        };
        Some((host, port, path.to_owned()))
    }

    fn base64_16(b: &[u8; 16]) -> String {
        const TABEL: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut hasil = String::with_capacity(24);
        for blok in b.chunks(3) {
            let b0 = blok[0] as u32;
            let b1 = *blok.get(1).unwrap_or(&0) as u32;
            let b2 = *blok.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            hasil.push(TABEL[(n >> 18) as usize & 63] as char);
            hasil.push(TABEL[(n >> 12) as usize & 63] as char);
            hasil.push(if blok.len() > 1 {
                TABEL[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            hasil.push(if blok.len() > 2 {
                TABEL[n as usize & 63] as char
            } else {
                '='
            });
        }
        hasil
    }

    /// Acak 16 byte (campuran waktu + counter — cukup untuk kunci mask).
    fn acak16() -> [u8; 16] {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64 ^ d.as_secs())
            .unwrap_or(0x9E3779B9);
        let mut s = nanos | 1;
        let mut out = [0u8; 16];
        for slot in out.iter_mut() {
            // LCG 64-bit (xorshift-ish) — bukan kripto, hanya mask frame.
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *slot = (s >> 24) as u8;
        }
        out
    }

    /// Susun frame teks klien (wajib mask).
    pub fn bungkus_teks(payload: &[u8]) -> Vec<u8> {
        let mask = acak16();
        let mut v = Vec::with_capacity(payload.len() + 14);
        v.push(0x81); // FIN + text
        let n = payload.len();
        if n < 126 {
            v.push(0x80 | n as u8);
        } else if n < 65536 {
            v.push(0x80 | 126);
            v.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            v.push(0x80 | 127);
            v.extend_from_slice(&(n as u64).to_be_bytes());
        }
        v.extend_from_slice(&mask[..4]);
        for (i, b) in payload.iter().enumerate() {
            v.push(b ^ mask[i % 4]);
        }
        v
    }

    fn bungkus_payload(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mask = acak16();
        let mut v = Vec::with_capacity(payload.len() + 14);
        v.push(0x80 | opcode);
        let n = payload.len();
        if n < 126 {
            v.push(0x80 | n as u8);
        } else if n < 65536 {
            v.push(0x80 | 126);
            v.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            v.push(0x80 | 127);
            v.extend_from_slice(&(n as u64).to_be_bytes());
        }
        v.extend_from_slice(&mask[..4]);
        for (i, b) in payload.iter().enumerate() {
            v.push(b ^ mask[i % 4]);
        }
        v
    }

    /// Coba ambil SATU frame utuh dari buffer. Mengembalikan
    /// `(opcode, payload, jumlah_baca)` atau `None` bila belum lengkap.
    pub fn ambil_frame(buf: &[u8]) -> Option<(u8, Vec<u8>, usize)> {
        if buf.len() < 2 {
            return None;
        }
        let opcode = buf[0] & 0x0F;
        let mask = buf[1] & 0x80 != 0;
        let mut isi = (buf[1] & 0x7F) as usize;
        let mut off = 2usize;
        if isi == 126 {
            if buf.len() < 4 {
                return None;
            }
            isi = u16::from_be_bytes([buf[2], buf[3]]) as usize;
            off = 4;
        } else if isi == 127 {
            if buf.len() < 10 {
                return None;
            }
            isi = u64::from_be_bytes(buf[2..10].try_into().ok()?) as usize;
            off = 10;
        }
        if isi > 16 * 1024 * 1024 {
            // Frame wajar: paksa putus dengan menandai panjang mustahil.
            return Some((0xFF, Vec::new(), buf.len()));
        }
        let mut kunci = [0u8; 4];
        if mask {
            if buf.len() < off + 4 {
                return None;
            }
            kunci.copy_from_slice(&buf[off..off + 4]);
            off += 4;
        }
        if buf.len() < off + isi {
            return None;
        }
        let mut payload = buf[off..off + isi].to_vec();
        if mask {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= kunci[i % 4];
            }
        }
        Some((opcode, payload, off + isi))
    }

    /// URL WebSocket memakai tiket, bukan token sesi LMS.
    fn url_tiket(server: &str, tiket: &str) -> String {
        let dasar = server
            .trim_end_matches('/')
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        format!("{dasar}/ws?tiket={tiket}")
    }

    /// Buka koneksi + handshake, lalu loop baca/tulis selamanya. Tiket
    /// diminta baru di thread ini setiap kali (termasuk reconnect).
    pub fn buka(server: String, token: String, jaring: Arc<Mutex<Jaring>>) {
        let hasil = crate::lms_native::tiket_ws(&server, &token)
            .and_then(|tiket| handshakedan_loop(&url_tiket(&server, &tiket), &jaring));
        let mut j = jaring.lock().unwrap();
        j.status = Status::Mati;
        if let Err(e) = hasil {
            j.galat = Some(e);
        }
    }

    fn handshakedan_loop(url: &str, jaring: &Arc<Mutex<Jaring>>) -> Result<(), String> {
        let (host, port, path) = parse_url(url).ok_or("URL WS tidak valid")?;
        let alamat = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS: {e}"))?
            .next()
            .ok_or("alamat server kosong")?;
        let mut stream = TcpStream::connect_timeout(&alamat, Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_millis(60)))
            .ok();
        stream.set_nodelay(true).ok();

        let kunci = base64_16(&acak16());
        let minta = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: {kunci}\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(minta.as_bytes())
            .map_err(|e| format!("tulis handshake: {e}"))?;

        // Baca respons sampai \r\n\r\n (maks 8 KB).
        let mut buf: Vec<u8> = Vec::with_capacity(1024);
        let mut satu = [0u8; 1];
        loop {
            let n = stream
                .read(&mut satu)
                .map_err(|e| format!("baca handshake: {e}"))?;
            if n == 0 {
                return Err("server menutup saat handshake".into());
            }
            buf.push(satu[0]);
            if buf.len() > 8192 {
                return Err("respons handshake terlalu besar".into());
            }
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let teks = String::from_utf8_lossy(&buf);
        if !teks.starts_with("HTTP/1.1 101") && !teks.starts_with("HTTP/1.0 101") {
            return Err(format!(
                "handshake ditolak: {}",
                teks.lines().next().unwrap_or("?")
            ));
        }

        {
            let mut j = jaring.lock().unwrap();
            j.status = Status::Terhubung;
            j.galat = None;
        }

        let mut sisa: Vec<u8> = Vec::new();
        let mut temp: Vec<u8> = [0u8; 4096].to_vec();
        let mut parsial: Vec<u8> = Vec::new(); // lintasan continuation
        loop {
            // 1) Kirim antrean keluar.
            loop {
                let berikut = {
                    let mut j = jaring.lock().unwrap();
                    j.keluar.pop_front()
                };
                let Some(pesan) = berikut else { break };
                stream
                    .write_all(&bungkus_teks(pesan.as_bytes()))
                    .map_err(|e| format!("tulis: {e}"))?;
            }
            // 2) Baca data masuk (timeout 60 ms = jeda loop).
            match stream.read(&mut temp) {
                Ok(0) => return Err("koneksi ditutup server".into()),
                Ok(n) => sisa.extend_from_slice(&temp[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue
                }
                Err(e) => return Err(format!("baca: {e}")),
            }
            // 3) Parse frame sebanyak mungkin.
            loop {
                let Some((opcode, payload, pakai)) = ambil_frame(&sisa) else {
                    break;
                };
                if opcode == 0xFF {
                    return Err("frame terlalu besar".into());
                }
                sisa.drain(..pakai);
                match opcode {
                    0x1 => {
                        let mut j = jaring.lock().unwrap();
                        if j.masuk.len() < 512 {
                            j.masuk
                                .push_back(String::from_utf8_lossy(&payload).into_owned());
                        }
                    }
                    0x0 => {
                        parsial.extend_from_slice(&payload);
                        let teks = String::from_utf8_lossy(&parsial).into_owned();
                        parsial.clear();
                        let mut j = jaring.lock().unwrap();
                        if j.masuk.len() < 512 {
                            j.masuk.push_back(teks);
                        }
                    }
                    0x8 => {
                        let _ = stream
                            .write_all(&bungkus_payload(0x8, &payload[..0.min(payload.len())]));
                        return Err("ditutup server".into());
                    }
                    0x9 => {
                        stream
                            .write_all(&bungkus_payload(0xA, &payload))
                            .map_err(|e| format!("pong: {e}"))?;
                    }
                    0xA | 0x2 => {}
                    _ => {}
                }
            }
        }
    }

    #[cfg(test)]
    mod uji {
        use super::*;

        #[test]
        fn frame_teks_roundtrip_dengan_mask() {
            let payload = b"G|1.5|0|2.0|3.14|1";
            let frame = bungkus_teks(payload);
            assert_eq!(frame[0], 0x81);
            assert_eq!(frame[1] & 0x80, 0x80, "frame klien wajib mask");
            let (opcode, isi, pakai) = ambil_frame(&frame).expect("frame utuh");
            assert_eq!(opcode, 0x1);
            assert_eq!(isi, payload);
            assert_eq!(pakai, frame.len());
        }

        #[test]
        fn frame_panjang_16bit_terurai() {
            let payload = vec![b'a'; 300];
            let frame = bungkus_teks(&payload);
            let (opcode, isi, _) = ambil_frame(&frame).expect("frame utuh");
            assert_eq!(opcode, 0x1);
            assert_eq!(isi.len(), 300);
        }

        #[test]
        fn frame_belum_lengkap_mengembalikan_none() {
            let frame = bungkus_teks(b"halo dunia");
            assert!(ambil_frame(&frame[..5]).is_none());
        }

        #[test]
        fn parse_url_ws_dasar() {
            let url = url_tiket("http://127.0.0.1:3100/", "tiket-uji");
            let (h, p, path) = parse_url(&url).unwrap();
            assert_eq!(h, "127.0.0.1");
            assert_eq!(p, 3100);
            assert_eq!(path, "/ws?tiket=tiket-uji");
            assert!(!url.contains("token="));
        }
    }
}

// ---------------------------------------------------------------------------
// State aplikasi
// ---------------------------------------------------------------------------

/// Pemain lain yang terlihat di dunia.
pub struct Remote {
    pub nama: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub heading: f32,
    pub anim: u8,
    /// Posisi sebelum update terakhir (untuk interpolasi).
    pub x_lama: f32,
    pub y_lama: f32,
    pub z_lama: f32,
    pub heading_lama: f32,
    pub waktu_pindah: f64,
    /// Fase langkah lokal (animasi jalan).
    pub fase: f32,
    /// Sisa detik gesture emote.
    pub emote_sisa: f32,
}

/// Satu baris riwayat chat.
pub struct ChatBaris {
    pub kanal: String,
    pub dari: String,
    pub teks: String,
    pub waktu: f64,
}

/// Hasil permintaan profil (`F`).
pub struct Profil {
    pub id: i64,
    pub nama: String,
    pub peran: String,
    pub koin: i64,
    pub badge: String,
    pub waktu: f64,
}

/// Klien dunia bersama: satu API untuk transport native & wasm.
pub struct Metaverse {
    jaring: Arc<Mutex<Jaring>>,
    /// Sudah pernah mencoba sambung (mencegah sambung ganda).
    pub sudah_sambung: bool,
    coba_lagi_pada: f64,

    // Identitas & ruang (dari `S`/`D`).
    pub id_saya: i64,
    pub distrik: usize,
    pub ruang: u32,
    pub nama_distrik: String,
    pub ada_posisi_server: bool,

    // Pemain remote.
    pub pemain: HashMap<i64, Remote>,

    // Chat & sosial.
    pub chat_terbuka: bool,
    pub chat_kotak: String,
    pub chat_salu: u8, // 0 global, 1 distrik, 2 bisik
    pub chat_target: String,
    pub chat_baris: VecDeque<ChatBaris>,
    pub sistem: VecDeque<String>,
    pub online: Vec<String>,
    pub profil: Option<Profil>,
    hadiah_terkini: Option<i64>,

    // Koreksi posisi dari server (anti teleport) + posisi tersimpan.
    pub koreksi: Option<(f32, f32, f32)>,
    pub posisi_server: Option<(f32, f32, f32)>,

    // Kirim gerak (rate limit 15 Hz).
    gerak_antre: Option<(f32, f32, f32, f32, u8)>,
    terakhir_kirim: f64,
    pub pernah_kirim_gerak: bool,
    /// Posisi spawn dari server sudah dipakai sekali (awal sesi saja).
    pub spawn_diterapkan: bool,
    /// Sapaan server (S) sudah diproses — G baru boleh mengalir.
    s_diterima: bool,
    /// Waktu poll pertama (timeout bila server tak pernah kirim S/offline).
    pertama_poll: Option<f64>,

    // Opsi tampilan (disimpan lokal; 0=normal,1=jauh,2=mati utk render).
    pub sembunyi_nama: bool,
    pub bisu_chat: bool,
    pub pemain_render: i32,
}

const KECEPATAN_KIRIM_GERAK: f64 = 1.0 / 15.0; // ±15 Hz
const RETRY_DETIK: f64 = 5.0;

impl Metaverse {
    pub fn baru() -> Self {
        let mut mv = Metaverse {
            jaring: Arc::new(Mutex::new(Jaring::baru())),
            sudah_sambung: false,
            coba_lagi_pada: 0.0,
            id_saya: 0,
            distrik: 0,
            ruang: 0,
            nama_distrik: String::new(),
            ada_posisi_server: false,
            pemain: HashMap::new(),
            chat_terbuka: false,
            chat_kotak: String::new(),
            chat_salu: 0,
            chat_target: String::new(),
            chat_baris: VecDeque::new(),
            sistem: VecDeque::new(),
            online: Vec::new(),
            profil: None,
            hadiah_terkini: None,
            koreksi: None,
            posisi_server: None,
            gerak_antre: None,
            terakhir_kirim: 0.0,
            pernah_kirim_gerak: false,
            spawn_diterapkan: false,
            s_diterima: false,
            pertama_poll: None,
            sembunyi_nama: false,
            bisu_chat: false,
            pemain_render: 0,
        };
        // Muat opsi tersimpan.
        let (a, b, c) = muat_mv();
        mv.atur_opsi_dari_simpanan(a, b, c);
        mv
    }

    fn atur_opsi_dari_simpanan(&mut self, a: i32, b: i32, c: i32) {
        self.sembunyi_nama = a == 1;
        self.bisu_chat = b == 1;
        self.pemain_render = c.clamp(0, 2);
    }

    /// Simpan opsi (nama sembunyi, chat bisu, render pemain 0/1/2).
    pub fn simpan_opsi(&mut self, sembunyi: bool, bisu: bool, render: i32) {
        self.sembunyi_nama = sembunyi;
        self.bisu_chat = bisu;
        self.pemain_render = render.clamp(0, 2);
        simpan_mv(i32::from(sembunyi), i32::from(bisu), render.clamp(0, 2));
    }

    /// Sambung ke server (token & url hanya dipakai transport native;
    /// wasm membaca token/basis dari glue JS sendiri).
    pub fn sambung(&mut self, token: &str, server: &str) {
        if self.sudah_sambung {
            return;
        }
        self.sudah_sambung = true;
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (token, server);
            let mut j = self.jaring.lock().unwrap();
            j.status = Status::Menyambung;
            drop(j);
            // SAFETY: fungsi JS membuka WebSocket sendiri.
            unsafe {
                ew_ws_buka();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dasar = if server.is_empty() {
                "http://127.0.0.1:3100".to_owned()
            } else {
                server.trim_end_matches('/').to_owned()
            };
            let token = token.to_owned();
            {
                let mut j = self.jaring.lock().unwrap();
                j.status = Status::Menyambung;
            }
            let jaring = self.jaring.clone();
            let _ = std::thread::spawn(move || ws_native::buka(dasar, token, jaring));
        }
    }

    /// Sambung ulang otomatis bila koneksi mati (mis. server restart).
    pub fn jaga(&mut self, token: &str, server: &str, waktu: f64) {
        let status = self.status();
        if status == Status::Mati && self.sudah_sambung && waktu >= self.coba_lagi_pada {
            self.coba_lagi_pada = waktu + RETRY_DETIK;
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (token, server);
                let mut j = self.jaring.lock().unwrap();
                j.status = Status::Menyambung;
                j.galat = None;
                drop(j);
                // SAFETY: fungsi JS.
                unsafe {
                    ew_ws_buka();
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let dasar = if server.is_empty() {
                    "http://127.0.0.1:3100".to_owned()
                } else {
                    server.trim_end_matches('/').to_owned()
                };
                let token = token.to_owned();
                {
                    let mut j = self.jaring.lock().unwrap();
                    j.status = Status::Menyambung;
                    j.galat = None;
                }
                let jaring = self.jaring.clone();
                let _ = std::thread::spawn(move || ws_native::buka(dasar, token, jaring));
            }
        }
    }

    pub fn status(&self) -> Status {
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: fungsi JS murni membaca status.
            let s = unsafe { ew_ws_status() };
            return match s {
                1 => Status::Menyambung,
                2 => Status::Terhubung,
                _ => Status::Mati,
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.jaring.lock().unwrap().status
        }
    }

    /// Tarik pesan masuk dari transport + jalankan tick (kirim gerak
    /// berjata + animasi remote). Panggil SEKALI per frame.
    pub fn poll(&mut self, dt: f32, waktu: f64) {
        let t0 = *self.pertama_poll.get_or_insert(waktu);
        // 1) Pindahkan antrean masuk.
        #[cfg(target_arch = "wasm32")]
        {
            // SAFETY: baca antrean JS ke memori wasm sementara.
            unsafe {
                loop {
                    let panjang = ew_ws_ukuran();
                    if panjang <= 0 {
                        break;
                    }
                    let mut buf = vec![0u8; panjang as usize];
                    let n = ew_ws_baca(buf.as_mut_ptr() as i32, panjang);
                    if n <= 0 {
                        break;
                    }
                    buf.truncate(n as usize);
                    let teks = String::from_utf8_lossy(&buf).into_owned();
                    self.terapkan(&teks);
                }
                // Kirim keluar.
                while let Some(pesan) = {
                    let mut j = self.jaring.lock().unwrap();
                    j.keluar.pop_front()
                } {
                    ew_ws_kirim(pesan.as_ptr() as i32, pesan.len() as i32);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            loop {
                let berikut = {
                    let mut j = self.jaring.lock().unwrap();
                    j.masuk.pop_front()
                };
                let Some(pesan) = berikut else { break };
                self.terapkan(&pesan);
            }
        }

        // 2) Animasi remote + emote.
        for p in self.pemain.values_mut() {
            let kecepatan_fase = match p.anim {
                1 => 7.0,
                2 => 11.0,
                _ => 0.0,
            };
            if kecepatan_fase > 0.0 {
                p.fase = (p.fase + dt * kecepatan_fase) % std::f32::consts::TAU;
            } else {
                p.fase = (p.fase + dt * 1.2) % std::f32::consts::TAU;
            }
            p.emote_sisa = (p.emote_sisa - dt).max(0.0);
        }

        // 3) Kirim gerak berjata ±15 Hz. Tahan G pertama sampai S diproses
        // (timeout 3 dtk bila offline): bila G keluar sebelum S, posisi
        // server jadi spawn game (TITIK_SPAWN), lalu spawn pusat plaza dari S
        // ditolak sebagai teleport dan dikoreksi W| balik ke TITIK_SPAWN.
        if self.s_diterima || waktu - t0 > 3.0 {
            if let Some((x, y, z, h, anim)) = self.gerak_antre {
                if waktu - self.terakhir_kirim >= KECEPATAN_KIRIM_GERAK {
                    self.terakhir_kirim = waktu;
                    self.gerak_antre = None;
                    self.pernah_kirim_gerak = true;
                    let pesan = format!("G|{}|{}|{}|{}|{}", x, y, z, h, anim);
                    let mut j = self.jaring.lock().unwrap();
                    if j.keluar.len() < 64 {
                        j.keluar.push_back(pesan);
                    }
                }
            }
        }

        // 4) Galat transport → pesan sistem sekali.
        let galat = {
            let mut j = self.jaring.lock().unwrap();
            j.galat.take()
        };
        if let Some(g) = galat {
            self.sistem.push_back(format!("Koneksi dunia: {g}"));
            self.pangkas();
        }

        // 5) Sambung ulang otomatis (wasm; native ditangani jaga()).
        #[cfg(target_arch = "wasm32")]
        if self.status() == Status::Mati && self.sudah_sambung && waktu >= self.coba_lagi_pada {
            self.coba_lagi_pada = waktu + RETRY_DETIK;
            {
                let mut j = self.jaring.lock().unwrap();
                j.status = Status::Menyambung;
                j.galat = None;
            }
            // SAFETY: fungsi JS membuka WebSocket sendiri.
            unsafe {
                ew_ws_buka();
            }
        }

        // 6) Kirim keluar sisa (chat/emote/profil yang menunggu).
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Keluaran native sudah dikuras thread; tidak perlu di sini.
        }
    }

    /// Catat posisi terakhir (dipanggil tiap frame setelah gerak).
    pub fn kirim_gerak(&mut self, x: f32, y: f32, z: f32, heading: f32, anim: u8) {
        self.gerak_antre = Some((x, y, z, heading, anim));
    }

    fn kirim(&mut self, pesan: String) {
        let mut j = self.jaring.lock().unwrap();
        if j.keluar.len() < 128 {
            j.keluar.push_back(pesan);
        }
    }

    // ----- Chat -----

    pub fn chat_buka(&mut self) {
        self.chat_terbuka = true;
        if self.chat_kotak.is_empty() {
            self.chat_kotak.clear();
        }
    }

    pub fn chat_tutup(&mut self) {
        self.chat_terbuka = false;
        self.chat_kotak.clear();
    }

    pub fn chat_tambah_karakter(&mut self, c: char) {
        if self.chat_kotak.chars().count() < 160 && !c.is_control() {
            self.chat_kotak.push(c);
        }
    }

    pub fn chat_hapus(&mut self) {
        self.chat_kotak.pop();
    }

    pub fn chat_salu_next(&mut self) {
        self.chat_salu = (self.chat_salu + 1) % 3;
        if self.chat_salu == 2 && self.chat_target.is_empty() {
            // Target default: pengirim chat terakhir.
            if let Some(baris) = self.chat_baris.iter().rev().find(|b| b.kanal != "sistem") {
                self.chat_target = baris.dari.clone();
            }
        }
    }

    pub fn nama_salu(&self) -> &'static str {
        match self.chat_salu {
            1 => "distrik",
            2 => "bisik",
            _ => "global",
        }
    }

    /// Kirim isi kotak chat (Enter). `true` bila terkirim.
    pub fn chat_kirim(&mut self) -> bool {
        let isi = self.chat_kotak.trim().to_owned();
        if isi.is_empty() {
            return false;
        }
        // Perintah lokal: gabung misi kelompok di Plaza Pusat.
        if isi == "/gabung" {
            self.chat_kotak.clear();
            self.gabung_kelompok();
            return true;
        }
        if self.status() != Status::Terhubung {
            self.sistem
                .push_back("Belum terhubung server dunia.".into());
            self.pangkas();
            self.chat_kotak.clear();
            return false;
        }
        let kanal = self.nama_salu().to_owned();
        let ke = self.chat_target.clone();
        self.kirim(format!(
            "K|{}|{}|{}",
            escape(&kanal),
            escape(&ke),
            escape(&isi)
        ));
        self.chat_kotak.clear();
        true
    }

    /// Kirim frasa cepat (HUD mobile tanpa papan ketik).
    pub fn chat_frasa(&mut self, frasa: &str) {
        self.chat_kotak = frasa.to_owned();
        let _ = self.chat_kirim();
    }

    pub fn emote(&mut self, jenis: u8) {
        if self.status() != Status::Terhubung {
            return;
        }
        self.kirim(format!("E|{}", jenis));
        // Gesture diri sendiri ikut tampil lewat jalur X? Tidak —
        // server menyiarkan ke lingkar; pengirim tidak termasuk.
        // Tampilkan lokal:
        self.sistem
            .push_back(format!("Emote #{} dikirim.", jenis + 1));
        self.pangkas();
    }

    pub fn minta_profil(&mut self, id: i64) {
        if self.status() != Status::Terhubung {
            return;
        }
        self.kirim(format!("P|{id}"));
    }

    /// Tekan "Gabung" misi kelompok (Plaza Pusat).
    pub fn gabung_kelompok(&mut self) {
        if self.status() != Status::Terhubung {
            self.sistem
                .push_back("Belum terhubung server dunia.".into());
            self.pangkas();
            return;
        }
        self.kirim("A|gabung".into());
    }

    /// Pilih target bisik dari daftar online (ketuk nama di panel).
    pub fn pilih_target_bisik(&mut self, nama: &str) {
        self.chat_target = nama.to_owned();
        self.chat_salu = 2;
    }

    // ----- Konsumsi hasil -----

    /// Ambil hadiah yang benar-benar dikreditkan server (sekali pakai).
    pub fn ambil_hadiah(&mut self) -> Option<i64> {
        self.hadiah_terkini.take()
    }

    /// Ambil koreksi posisi server (sekali pakai).
    pub fn ambil_koreksi(&mut self) -> Option<(f32, f32, f32)> {
        self.koreksi.take()
    }

    /// Ambil posisi tersimpan server (sekali pakai, untuk spawn awal).
    pub fn ambil_posisi_server(&mut self) -> Option<(f32, f32, f32)> {
        self.posisi_server.take()
    }

    fn pangkas(&mut self) {
        while self.chat_baris.len() > 60 {
            self.chat_baris.pop_front();
        }
        while self.sistem.len() > 12 {
            self.sistem.pop_front();
        }
        while self.pemain.len() > 64 {
            // Lepas pemain paling jauh? Ringkas: hapus acak pertama
            // selain id sendiri (server akan mengirim ulang bila masih
            // sekitar).
            if let Some(id) = self.pemain.keys().next().copied() {
                self.pemain.remove(&id);
            } else {
                break;
            }
        }
    }

    /// Terapkan SATU pesan S→C.
    fn terapkan(&mut self, pesan: &str) {
        let bagian: Vec<&str> = pesan.split('|').collect();
        if bagian.is_empty() {
            return;
        }
        match bagian[0] {
            "S" => {
                if bagian.len() >= 7 {
                    self.id_saya = bagian[1].parse().unwrap_or(0);
                    let x: f32 = bagian[3].parse().unwrap_or(0.0);
                    let y: f32 = bagian[4].parse().unwrap_or(0.0);
                    let z: f32 = bagian[5].parse().unwrap_or(0.0);
                    self.ada_posisi_server = bagian[6] == "1";
                    // Posisi server selalu disimpan: fresh join memakai spawn
                    // server (pusat plaza) supaya klien dan server satu titik —
                    // tanpa ini klien berdiri di TITIK_SPAWN aman (11.5,12.4),
                    // ~13.5 m dari pusat, di luar radius misi kelompok. Penerapan
                    // di main dikecualikan untuk deep-link ?misi.
                    self.posisi_server = Some((x, y, z));
                    self.s_diterima = true;
                    // Buang G yang terantre sebelum S: posisinya masih spawn
                    // game (TITIK_SPAWN) — kalau lolos, server menyimpan titik
                    // itu dan spawn pusat plaza ditolak sebagai teleport (W|).
                    self.gerak_antre = None;
                    self.sistem
                        .push_back(format!("Terhubung dunia sebagai {}.", unescape(bagian[2])));
                    self.pangkas();
                }
            }
            "D" => {
                if bagian.len() >= 4 {
                    self.distrik = bagian[1].parse().unwrap_or(0);
                    self.ruang = bagian[2].parse().unwrap_or(0);
                    self.nama_distrik = unescape(bagian[3]);
                    self.sistem.push_back(if self.ruang == 0 {
                        format!("Masuk distrik {}.", self.nama_distrik)
                    } else {
                        format!(
                            "Masuk distrik {} (ruang {}).",
                            self.nama_distrik, self.ruang
                        )
                    });
                    self.pangkas();
                }
            }
            "J" => {
                if bagian.len() >= 8 {
                    let id: i64 = bagian[1].parse().unwrap_or(0);
                    if id == self.id_saya {
                        return;
                    }
                    let x: f32 = bagian[3].parse().unwrap_or(0.0);
                    let y: f32 = bagian[4].parse().unwrap_or(0.0);
                    let z: f32 = bagian[5].parse().unwrap_or(0.0);
                    let h: f32 = bagian[6].parse().unwrap_or(0.0);
                    let anim: u8 = bagian[7].parse().unwrap_or(0);
                    let waktu = waktu_sekarang();
                    self.pemain.insert(
                        id,
                        Remote {
                            nama: unescape(bagian[2]),
                            x,
                            y,
                            z,
                            heading: h,
                            anim,
                            x_lama: x,
                            y_lama: y,
                            z_lama: z,
                            heading_lama: h,
                            waktu_pindah: waktu,
                            fase: (id as f32).abs() % std::f32::consts::TAU,
                            emote_sisa: 0.0,
                        },
                    );
                    self.pangkas();
                }
            }
            "L" => {
                if bagian.len() >= 2 {
                    if let Ok(id) = bagian[1].parse::<i64>() {
                        self.pemain.remove(&id);
                    }
                }
            }
            "R" => {
                if bagian.len() >= 7 {
                    let id: i64 = bagian[1].parse().unwrap_or(0);
                    if id == self.id_saya {
                        return;
                    }
                    let x: f32 = bagian[2].parse().unwrap_or(f32::NAN);
                    let y: f32 = bagian[3].parse().unwrap_or(f32::NAN);
                    let z: f32 = bagian[4].parse().unwrap_or(f32::NAN);
                    let h: f32 = bagian[5].parse().unwrap_or(0.0);
                    let anim: u8 = bagian[6].parse().unwrap_or(0);
                    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                        return;
                    }
                    let waktu = waktu_sekarang();
                    if let Some(p) = self.pemain.get_mut(&id) {
                        p.x_lama = p.x;
                        p.y_lama = p.y;
                        p.z_lama = p.z;
                        p.heading_lama = p.heading;
                        p.x = x;
                        p.y = y;
                        p.z = z;
                        p.heading = h;
                        p.anim = anim;
                        p.waktu_pindah = waktu;
                    } else {
                        // Pemain belum dikenal (pesanan R sampai duluan).
                        self.terapkan(&format!(
                            "J|{}|{}|{}|{}|{}|{}|{}",
                            id,
                            escape("?"),
                            x,
                            y,
                            z,
                            h,
                            anim
                        ));
                    }
                }
            }
            "C" => {
                if bagian.len() >= 5 {
                    self.chat_baris.push_back(ChatBaris {
                        kanal: unescape(bagian[1]),
                        dari: unescape(bagian[2]),
                        teks: unescape(bagian[4]),
                        waktu: waktu_sekarang(),
                    });
                    self.pangkas();
                }
            }
            "X" => {
                if bagian.len() >= 3 {
                    let id: i64 = bagian[1].parse().unwrap_or(0);
                    let jenis: u8 = bagian[2].parse().unwrap_or(0);
                    let _ = jenis;
                    if let Some(p) = self.pemain.get_mut(&id) {
                        p.emote_sisa = 2.5;
                    }
                }
            }
            "F" => {
                if bagian.len() >= 6 {
                    self.profil = Some(Profil {
                        id: bagian[1].parse().unwrap_or(0),
                        nama: unescape(bagian[2]),
                        peran: unescape(bagian[3]),
                        koin: bagian[4].parse().unwrap_or(0),
                        badge: unescape(bagian[5]),
                        waktu: waktu_sekarang(),
                    });
                }
            }
            "T" => {
                if bagian.len() >= 2 {
                    self.sistem.push_back(unescape(bagian[1]));
                    self.pangkas();
                }
            }
            "O" => {
                if bagian.len() >= 2 {
                    let n: usize = bagian[1].parse().unwrap_or(0);
                    self.online = bagian[2..].iter().take(n).map(|s| unescape(s)).collect();
                }
            }
            "W" => {
                if bagian.len() >= 4 {
                    let x: f32 = bagian[1].parse().unwrap_or(f32::NAN);
                    let y: f32 = bagian[2].parse().unwrap_or(f32::NAN);
                    let z: f32 = bagian[3].parse().unwrap_or(f32::NAN);
                    if x.is_finite() && y.is_finite() && z.is_finite() {
                        self.koreksi = Some((x, y, z));
                    }
                }
            }
            "N" => {
                if bagian.len() >= 2 {
                    let isi = if bagian.len() >= 3 {
                        unescape(bagian[2])
                    } else {
                        String::new()
                    };
                    if bagian[1] == "sukses" && bagian.len() >= 4 {
                        if let Ok(jumlah) = bagian[3].parse::<i64>() {
                            if jumlah > 0 && jumlah <= 25 {
                                self.hadiah_terkini = Some(jumlah);
                            }
                        }
                    }
                    self.sistem.push_back(isi);
                    self.pangkas();
                }
            }
            _ => {}
        }
    }
}

fn waktu_sekarang() -> f64 {
    // Di unit test tidak ada jendela macroquad (THREAD_ID) — pakai jam
    // monotonic lokal; di produksi tetap get_time() milik macroquad.
    #[cfg(test)]
    {
        static MULAI: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        MULAI
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
    }
    #[cfg(not(test))]
    {
        macroquad::prelude::get_time()
    }
}

// ---------------------------------------------------------------------------
// Render HUD + nama pemain (dipanggil dari loop utama)
// ---------------------------------------------------------------------------

use macroquad::prelude::*;

/// Frasa cepat untuk HUD mobile (tanpa papan ketik).
pub const FRASA: [&str; 4] = [
    "Halo!",
    "Ayo misi kelompok!",
    "Terima kasih",
    "Di mana kamu?",
];

/// Rect HUD chat (sumber tunggal untuk gambar + sentuh).
pub struct HudChat {
    pub tombol: Rect,
    pub gabung: Rect,
    pub panel: Rect,
    pub saluan: Rect,
    pub tutup: Rect,
    pub kotak: Rect,
    pub kirim: Rect,
    pub frasa: [Rect; 4],
    pub online: Vec<Rect>,
}

/// Ukuran sentuh minimum tombol chat (px logis): semua tombol
/// interaksi chat >= 44 px agar mudah ditekan di HP.
pub const SENTUH_MIN_CHAT: f32 = 44.0;

/// Hitung tata letak panel chat untuk ukuran layar ini.
/// Semua tombol >= 44 px di mode sentuh; panel tidak menumpuk
/// joystick/LOMPAT/INTERAKSI/MENU (tombol CHAT di atas joystick,
/// GABUNG di kanan panel atau di atas panel).
pub fn rect_hud_chat(lebar: f32, tinggi: f32, mode_sentuh: bool) -> HudChat {
    let skala = if mode_sentuh {
        (lebar.min(tinggi) / 480.0).clamp(0.8, 1.4)
    } else {
        1.0
    };
    let h_tombol = if mode_sentuh {
        SENTUH_MIN_CHAT
    } else {
        40.0
    };
    // Tombol CHAT saat tertutup: kiri bawah, di atas zona joystick
    // (joystick di tinggi-68 jari ~48, atasnya ~tinggi-116).
    let tombol = Rect::new(
        12.0,
        tinggi - if mode_sentuh { 170.0 } else { 60.0 },
        (124.0 * skala).min(lebar - 24.0).max(96.0),
        h_tombol,
    );
    let panel_w = (560.0 * skala).min(lebar - 24.0);
    // Panel ringkas di landscape pendek (HP 800x360): 220 px agar
    // masih ada ruang game di atasnya; lebih tinggi di portrait/desktop.
    let panel_h = if mode_sentuh && tinggi < 480.0 {
        220.0
    } else if mode_sentuh {
        276.0
    } else {
        240.0
    };
    let panel = Rect::new(12.0, tinggi - panel_h - 8.0, panel_w, panel_h);
    let saluan = Rect::new(panel.x + 10.0, panel.y + 8.0, 150.0 * skala, h_tombol);
    let tutup = Rect::new(
        panel.x + panel.w - h_tombol - 8.0,
        panel.y + 8.0,
        h_tombol,
        h_tombol,
    );
    let kotak = Rect::new(
        panel.x + 10.0,
        panel.y + panel.h - h_tombol - 10.0,
        (panel.w - 150.0 * skala - 26.0).max(80.0),
        h_tombol,
    );
    let kirim = Rect::new(kotak.x + kotak.w + 6.0, kotak.y, 120.0 * skala, h_tombol);
    let mut frasa = [Rect::new(0.0, 0.0, 0.0, 0.0); 4];
    let frasa_w = (panel.w - 20.0 - 12.0) / 4.0;
    for (i, r) in frasa.iter_mut().enumerate() {
        *r = Rect::new(
            panel.x + 10.0 + i as f32 * (frasa_w + 4.0),
            panel.y + 8.0 + h_tombol + 8.0,
            frasa_w,
            h_tombol,
        );
    }
    // Kolom daftar online di kanan panel: hanya bila muat lebar DAN
    // tinggi (landscape pendek menyembunyikan daftar; jumlah online
    // tetap tampil di baris status, bisik memakai pengirim terakhir).
    let mut online = Vec::new();
    if panel.w >= 470.0 && tinggi >= 480.0 {
        let x = panel.x + panel.w - 152.0;
        for i in 0..3 {
            online.push(Rect::new(
                x,
                panel.y + 8.0 + h_tombol + 8.0 + h_tombol + 8.0 + i as f32 * (h_tombol + 4.0),
                144.0,
                h_tombol,
            ));
        }
    }
    // Tombol GABUNG misi kelompok: di kanan tombol chat bila muat,
    // kalau tidak di atas panel (kanan atas) agar tak tertutup.
    let gabung = if lebar - (panel.x + panel.w) >= 140.0 {
        Rect::new(panel.x + panel.w + 8.0, tombol.y, 124.0 * skala, h_tombol)
    } else {
        Rect::new(
            (lebar - 136.0).max(12.0),
            (panel.y - h_tombol - 12.0).max(8.0),
            124.0 * skala,
            h_tombol,
        )
    };
    HudChat {
        tombol,
        gabung,
        panel,
        saluan,
        tutup,
        kotak,
        kirim,
        frasa,
        online,
    }
}

/// Posisi & heading remote hasil interpolasi antar update jaringan
/// (jendela 150 ms, smoothstep) — dipakai gambar avatar & nama.
pub fn posisi_remote(p: &Remote, waktu: f32) -> (Vec3, f32) {
    let t = (((waktu as f64 - p.waktu_pindah) / 0.15).clamp(0.0, 1.0)) as f32;
    let t = t * t * (3.0 - 2.0 * t);
    let pos = vec3(
        p.x_lama + (p.x - p.x_lama) * t,
        p.y_lama + (p.y - p.y_lama) * t,
        p.z_lama + (p.z - p.z_lama) * t,
    );
    let mut selisih = p.heading - p.heading_lama;
    while selisih > std::f32::consts::PI {
        selisih -= std::f32::consts::TAU;
    }
    while selisih < -std::f32::consts::PI {
        selisih += std::f32::consts::TAU;
    }
    (pos, p.heading_lama + selisih * t)
}

fn warna_kanal(kanal: &str) -> Color {
    match kanal {
        "distrik" => Color::new(0.55, 0.9, 1.0, 1.0),
        "bisik" => Color::new(1.0, 0.7, 0.95, 1.0),
        "sistem" => Color::new(1.0, 0.85, 0.4, 1.0),
        _ => Color::new(0.93, 0.95, 0.93, 1.0),
    }
}

fn potong(teks: &str, maks: usize) -> String {
    if teks.chars().count() <= maks {
        teks.to_owned()
    } else {
        let mut s: String = teks.chars().take(maks.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

/// `true` bila tombol sedang ditekan (mouse ditahan di dalamnya atau
/// jari sentuh masih menahannya). Dipakai untuk status visual
/// ditekan pada semua tombol chat.
fn tombol_ditekan(rect: Rect) -> bool {
    let (mx, my) = mouse_position();
    if rect.contains(vec2(mx, my)) && is_mouse_button_down(MouseButton::Left) {
        return true;
    }
    touches().iter().any(|t| {
        rect.contains(t.position)
            && !matches!(t.phase, TouchPhase::Ended | TouchPhase::Cancelled)
    })
}

/// Gambar elemen dunia bersama di layar (setelah set_default_camera):
/// nama di atas avatar, tombol/panel chat, daftar online, pesan
/// sistem, dan kartu profil singkat.
pub fn gambar_metaverse(
    mv: &Metaverse,
    matriks: Mat4,
    lebar: f32,
    tinggi: f32,
    mode_sentuh: bool,
    nama_tampil: bool,
    waktu: f32,
) {
    // 1) Nama di atas avatar (proyeksi kamera3D → layar).
    if nama_tampil && !mv.sembunyi_nama && mv.pemain_render != 2 {
        for p in mv.pemain.values() {
            let (pos, _) = posisi_remote(p, waktu);
            let titik = pos + vec3(0.0, 2.05, 0.0);
            let clip = matriks * Vec4::new(titik.x, titik.y, titik.z, 1.0);
            if clip.w <= 0.05 {
                continue;
            }
            let ndc = clip.xyz() / clip.w;
            if ndc.z < -1.0 || ndc.z > 1.0 {
                continue;
            }
            let sx = (ndc.x * 0.5 + 0.5) * lebar;
            let sy = (0.5 - ndc.y * 0.5) * tinggi;
            if sx < -90.0 || sx > lebar + 90.0 || sy < -40.0 || sy > tinggi + 40.0 {
                continue;
            }
            let nama = potong(&p.nama, 18);
            let ukuran = measure_text(&nama, None, 17, 1.0);
            let x = sx - ukuran.width / 2.0;
            draw_rectangle(
                x - 5.0,
                sy - 15.0,
                ukuran.width + 10.0,
                21.0,
                Color::new(0.0, 0.0, 0.0, 0.5),
            );
            draw_text(&nama, x, sy, 17.0, Color::new(1.0, 0.96, 0.75, 1.0));
        }
    }

    let hud = rect_hud_chat(lebar, tinggi, mode_sentuh);

    // Tombol GABUNG misi kelompok (selalu terlihat; di luar panel).
    let gabung_ditekan = tombol_ditekan(hud.gabung);
    draw_rectangle(
        hud.gabung.x + if gabung_ditekan { 1.0 } else { 0.0 },
        hud.gabung.y + if gabung_ditekan { 1.0 } else { 0.0 },
        hud.gabung.w,
        hud.gabung.h,
        if gabung_ditekan {
            Color::new(0.10, 0.16, 0.06, 0.95)
        } else {
            Color::new(0.16, 0.24, 0.1, 0.92)
        },
    );
    draw_rectangle_lines(
        hud.gabung.x,
        hud.gabung.y,
        hud.gabung.w,
        hud.gabung.h,
        2.0,
        Color::new(0.85, 0.75, 0.3, 1.0),
    );
    draw_text(
        "GABUNG",
        hud.gabung.x + 6.0,
        hud.gabung.y + hud.gabung.h - 12.0,
        15.0,
        Color::new(1.0, 0.95, 0.7, 1.0),
    );

    // 2) Tombol CHAT saat tertutup + indikator singkat.
    if !mv.chat_terbuka {
        let chat_ditekan = tombol_ditekan(hud.tombol);
        draw_rectangle(
            hud.tombol.x + if chat_ditekan { 1.0 } else { 0.0 },
            hud.tombol.y + if chat_ditekan { 1.0 } else { 0.0 },
            hud.tombol.w,
            hud.tombol.h,
            if chat_ditekan {
                Color::new(0.03, 0.06, 0.05, 0.95)
            } else {
                Color::new(0.06, 0.11, 0.09, 0.85)
            },
        );
        draw_rectangle_lines(
            hud.tombol.x,
            hud.tombol.y,
            hud.tombol.w,
            hud.tombol.h,
            2.0,
            Color::new(0.45, 0.72, 0.30, 1.0),
        );
        let label = if mode_sentuh { "CHAT" } else { "CHAT (Enter)" };
        let uk = measure_text(label, None, 16, 1.0);
        draw_text(
            label,
            hud.tombol.x + (hud.tombol.w - uk.width).max(4.0) / 2.0,
            hud.tombol.y + hud.tombol.h - 13.0,
            16.0,
            Color::new(0.9, 1.0, 0.9, 1.0),
        );
        // Titik status koneksi di kanan tombol.
        let (titik, warna) = match mv.status() {
            Status::Terhubung => ("●", Color::new(0.4, 0.95, 0.5, 1.0)),
            Status::Menyambung => ("◌", Color::new(0.95, 0.85, 0.4, 1.0)),
            Status::Mati => ("○", Color::new(0.95, 0.5, 0.4, 1.0)),
        };
        draw_text(
            titik,
            hud.tombol.x + hud.tombol.w + 8.0,
            hud.tombol.y + hud.tombol.h - 9.0,
            17.0,
            warna,
        );
        return;
    }

    // 3) Panel chat terbuka.
    draw_rectangle(
        hud.panel.x,
        hud.panel.y,
        hud.panel.w,
        hud.panel.h,
        Color::new(0.05, 0.08, 0.07, 0.92),
    );
    draw_rectangle_lines(
        hud.panel.x,
        hud.panel.y,
        hud.panel.w,
        hud.panel.h,
        2.0,
        Color::new(0.45, 0.72, 0.30, 1.0),
    );

    // Saluran aktif (ketuk untuk ganti global/distrik/bisik).
    let label_salu = if mv.chat_salu == 2 && !mv.chat_target.is_empty() {
        format!("[bisik: {}]", potong(&mv.chat_target, 12))
    } else {
        format!("[{}]", mv.nama_salu())
    };
    let salu_ditekan = tombol_ditekan(hud.saluan);
    draw_rectangle(
        hud.saluan.x + if salu_ditekan { 1.0 } else { 0.0 },
        hud.saluan.y + if salu_ditekan { 1.0 } else { 0.0 },
        hud.saluan.w,
        hud.saluan.h,
        if salu_ditekan {
            Color::new(0.08, 0.14, 0.09, 1.0)
        } else {
            Color::new(0.14, 0.24, 0.16, 1.0)
        },
    );
    draw_rectangle_lines(
        hud.saluan.x,
        hud.saluan.y,
        hud.saluan.w,
        hud.saluan.h,
        2.0,
        Color::new(0.45, 0.72, 0.30, 1.0),
    );
    draw_text(
        &label_salu,
        hud.saluan.x + 8.0,
        hud.saluan.y + hud.saluan.h - 13.0,
        15.0,
        Color::new(0.85, 1.0, 0.8, 1.0),
    );
    // Tombol tutup.
    let tutup_ditekan = tombol_ditekan(hud.tutup);
    draw_rectangle(
        hud.tutup.x,
        hud.tutup.y,
        hud.tutup.w,
        hud.tutup.h,
        if tutup_ditekan {
            Color::new(0.35, 0.12, 0.10, 1.0)
        } else {
            Color::new(0.20, 0.10, 0.10, 1.0)
        },
    );
    draw_rectangle_lines(
        hud.tutup.x,
        hud.tutup.y,
        hud.tutup.w,
        hud.tutup.h,
        2.0,
        Color::new(0.85, 0.45, 0.40, 1.0),
    );
    draw_text(
        "×",
        hud.tutup.x + hud.tutup.w / 2.0 - 6.0,
        hud.tutup.y + hud.tutup.h - 12.0,
        24.0,
        Color::new(0.95, 0.85, 0.80, 1.0),
    );
    // Status distrik/koneksi/online di kanan saluran.
    let status_koneksi = match mv.status() {
        Status::Terhubung => "live",
        Status::Menyambung => "menyambung",
        Status::Mati => "putus",
    };
    let status = format!(
        "{} • ruang {} • {} online • {}",
        if mv.nama_distrik.is_empty() {
            "Dunia"
        } else {
            mv.nama_distrik.as_str()
        },
        mv.ruang,
        mv.online.len(),
        status_koneksi
    );
    draw_text(
        &status,
        hud.saluan.x + hud.saluan.w + 10.0,
        hud.saluan.y + hud.saluan.h - 13.0,
        14.0,
        Color::new(0.75, 0.85, 0.75, 1.0),
    );

    // Frasa cepat (utama untuk sentuh; desktop juga bisa diklik).
    for (i, r) in hud.frasa.iter().enumerate() {
        let ditekan = tombol_ditekan(*r);
        draw_rectangle(
            r.x + if ditekan { 1.0 } else { 0.0 },
            r.y + if ditekan { 1.0 } else { 0.0 },
            r.w,
            r.h,
            if ditekan {
                Color::new(0.06, 0.10, 0.07, 1.0)
            } else {
                Color::new(0.12, 0.18, 0.14, 1.0)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.0,
            Color::new(0.30, 0.45, 0.30, 1.0),
        );
        let label = potong(FRASA[i], 16);
        draw_text(
            &label,
            r.x + 6.0,
            r.y + r.h - 12.0,
            14.0,
            Color::new(0.85, 0.95, 0.85, 1.0),
        );
    }

    // Riwayat chat (terakhir; landscape pendek 3 baris).
    let mut tampil: Vec<&ChatBaris> = mv
        .chat_baris
        .iter()
        .rev()
        .take(if mode_sentuh && tinggi < 480.0 {
            3
        } else if mode_sentuh {
            4
        } else {
            5
        })
        .collect();
    tampil.reverse();
    let lebar_log = if hud.online.is_empty() {
        hud.panel.w - 20.0
    } else {
        hud.panel.w - 172.0
    };
    let y_awal = hud.frasa[0].y + hud.frasa[0].h + 12.0;
    let mut y = y_awal;
    if tampil.is_empty() {
        draw_text(
            "Belum ada pesan. Ketuk saluran untuk ganti, tulis lalu KIRIM.",
            hud.panel.x + 10.0,
            y,
            14.0,
            Color::new(0.6, 0.7, 0.6, 1.0),
        );
    }
    for baris in tampil {
        let teks = format!("[{}] {}: {}", baris.kanal, baris.dari, baris.teks);
        let teks = if measure_text(&teks, None, 14, 1.0).width > lebar_log {
            let potong_lebar = (lebar_log / 7.0) as usize;
            format!("{}…", potong(&teks, potong_lebar.max(8)))
        } else {
            teks
        };
        draw_text(
            &teks,
            hud.panel.x + 10.0,
            y,
            14.0,
            warna_kanal(&baris.kanal),
        );
        y += 19.0;
    }

    // Pesan sistem (2 terakhir) di atas panel.
    for (i, s) in mv.sistem.iter().rev().take(2).enumerate() {
        let teks = potong(s, 72);
        let uk = measure_text(&teks, None, 14, 1.0);
        let sy = hud.panel.y - 10.0 - i as f32 * 20.0;
        draw_rectangle(
            hud.panel.x,
            sy - 14.0,
            uk.width + 12.0,
            19.0,
            Color::new(0.0, 0.0, 0.0, 0.55),
        );
        draw_text(&teks, hud.panel.x + 6.0, sy, 14.0, warna_kanal("sistem"));
    }

    // Kotak input + tombol kirim. Di HP (sentuh) mod wasm, bilah
    // HTML (#ew-chat) menggantikan kotak ini: input asli + keyboard
    // virtual tidak tertutup dan tidak menggambar ganda; tombol
    // KIRIM/SALURAN/TUTUP HTML yang dipakai.
    let kotak_lewat_html = cfg!(target_arch = "wasm32") && mode_sentuh;
    if !kotak_lewat_html {
        draw_rectangle(
            hud.kotak.x,
            hud.kotak.y,
            hud.kotak.w,
            hud.kotak.h,
            Color::new(0.1, 0.14, 0.12, 1.0),
        );
        draw_rectangle_lines(
            hud.kotak.x,
            hud.kotak.y,
            hud.kotak.w,
            hud.kotak.h,
            1.0,
            Color::new(0.4, 0.6, 0.4, 1.0),
        );
        let isi = if mv.chat_kotak.is_empty() {
            "Tulis pesan…".to_owned()
        } else {
            mv.chat_kotak.clone()
        };
        let warna_isi = if mv.chat_kotak.is_empty() {
            Color::new(0.55, 0.62, 0.55, 1.0)
        } else {
            Color::new(0.95, 0.98, 0.95, 1.0)
        };
        let isi_terbatas = potong(&isi, 64);
        draw_text(
            &isi_terbatas,
            hud.kotak.x + 8.0,
            hud.kotak.y + hud.kotak.h - 13.0,
            15.0,
            warna_isi,
        );
        if (waktu * 2.0) % 2.0 < 1.0 {
            let uk = measure_text(&isi_terbatas, None, 15, 1.0);
            draw_text(
                "_",
                hud.kotak.x + 10.0 + uk.width,
                hud.kotak.y + hud.kotak.h - 13.0,
                15.0,
                Color::new(0.8, 1.0, 0.8, 1.0),
            );
        }
        // Tombol kirim: nonaktif (abu) bila belum terhubung; memuat
        // (label …) saat menyambung; ditekan lebih gelap + geser 1 px.
        let terhubung = mv.status() == Status::Terhubung;
        let menyambung = mv.status() == Status::Menyambung;
        let kirim_ditekan = terhubung && tombol_ditekan(hud.kirim);
        draw_rectangle(
            hud.kirim.x + if kirim_ditekan { 1.0 } else { 0.0 },
            hud.kirim.y + if kirim_ditekan { 1.0 } else { 0.0 },
            hud.kirim.w,
            hud.kirim.h,
            if !terhubung {
                Color::new(0.22, 0.22, 0.22, 1.0)
            } else if kirim_ditekan {
                Color::new(0.10, 0.22, 0.11, 1.0)
            } else {
                Color::new(0.18, 0.38, 0.2, 1.0)
            },
        );
        draw_rectangle_lines(
            hud.kirim.x,
            hud.kirim.y,
            hud.kirim.w,
            hud.kirim.h,
            2.0,
            if terhubung {
                Color::new(0.45, 0.72, 0.30, 1.0)
            } else {
                Color::new(0.45, 0.45, 0.45, 1.0)
            },
        );
        let label_kirim = if menyambung {
            "MENYAMBUNG…".to_owned()
        } else if !terhubung {
            "OFFLINE".to_owned()
        } else if mode_sentuh {
            "KIRIM".to_owned()
        } else {
            "KIRIM (Enter)".to_owned()
        };
        let uk_kirim = measure_text(&label_kirim, None, 14, 1.0);
        draw_text(
            &label_kirim,
            hud.kirim.x + (hud.kirim.w - uk_kirim.width).max(4.0) / 2.0,
            hud.kirim.y + hud.kirim.h - 13.0,
            14.0,
            if terhubung {
                Color::new(0.9, 1.0, 0.9, 1.0)
            } else {
                Color::new(0.65, 0.65, 0.65, 1.0)
            },
        );
    }

    // Daftar online (ketuk = target bisik).
    if !hud.online.is_empty() {
        draw_text(
            "ONLINE",
            hud.online[0].x,
            hud.frasa[0].y + hud.frasa[0].h + 12.0,
            13.0,
            Color::new(0.7, 0.8, 0.7, 1.0),
        );
        for (i, r) in hud.online.iter().enumerate() {
            let Some(nama) = mv.online.get(i) else {
                continue;
            };
            let aktif = mv.chat_salu == 2 && mv.chat_target.eq_ignore_ascii_case(nama);
            let ditekan = tombol_ditekan(*r);
            if aktif || ditekan {
                draw_rectangle(
                    r.x - 2.0,
                    r.y,
                    r.w + 4.0,
                    r.h,
                    if ditekan {
                        Color::new(0.10, 0.18, 0.11, 1.0)
                    } else {
                        Color::new(0.2, 0.34, 0.22, 1.0)
                    },
                );
            }
            draw_rectangle_lines(
                r.x - 2.0,
                r.y,
                r.w + 4.0,
                r.h,
                1.0,
                Color::new(0.30, 0.45, 0.30, 1.0),
            );
            let label = format!("{}{}", if aktif { "▸ " } else { "" }, potong(nama, 14));
            draw_text(
                &label,
                r.x,
                r.y + r.h - 12.0,
                14.0,
                if aktif {
                    Color::new(0.7, 1.0, 0.7, 1.0)
                } else {
                    Color::new(0.8, 0.88, 0.8, 1.0)
                },
            );
        }
    }

    // Kartu profil (hasil `P`, tampil ±6 detik).
    if let Some(pr) = &mv.profil {
        if waktu as f64 - pr.waktu < 6.0 {
            let kartu = Rect::new((lebar - 300.0).max(12.0) / 2.0, 64.0, 300.0, 92.0);
            draw_rectangle(
                kartu.x,
                kartu.y,
                kartu.w,
                kartu.h,
                Color::new(0.06, 0.09, 0.08, 0.94),
            );
            draw_rectangle_lines(
                kartu.x,
                kartu.y,
                kartu.w,
                kartu.h,
                2.0,
                Color::new(0.55, 0.75, 0.9, 1.0),
            );
            draw_text(
                &potong(&pr.nama, 24),
                kartu.x + 12.0,
                kartu.y + 26.0,
                18.0,
                Color::new(0.95, 0.98, 1.0, 1.0),
            );
            let info = format!("Peran: {} • Koin: {}", pr.peran, pr.koin);
            draw_text(
                &info,
                kartu.x + 12.0,
                kartu.y + 50.0,
                14.0,
                Color::new(0.8, 0.88, 0.8, 1.0),
            );
            if !pr.badge.is_empty() {
                draw_text(
                    &format!("Badge: {}", potong(&pr.badge, 30)),
                    kartu.x + 12.0,
                    kartu.y + 74.0,
                    14.0,
                    Color::new(1.0, 0.9, 0.6, 1.0),
                );
            }
        }
    }
}

// ----- Penyimpanan opsi (native: file simpanan; wasm: glue JS) -----

#[cfg(not(target_arch = "wasm32"))]
fn muat_mv() -> (i32, i32, i32) {
    (
        crate::nilai_simpanan_native("mv0"),
        crate::nilai_simpanan_native("mv1"),
        crate::nilai_simpanan_native("mv2"),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn simpan_mv(a: i32, b: i32, c: i32) {
    crate::tulis_simpanan_native(&[("mv0", a), ("mv1", b), ("mv2", c)]);
}

#[cfg(target_arch = "wasm32")]
fn muat_mv() -> (i32, i32, i32) {
    // SAFETY: fungsi JS membaca localStorage.
    unsafe {
        let a = ew_muat_mv(0);
        let b = ew_muat_mv(1);
        let c = ew_muat_mv(2);
        (
            if a == -99999 { 0 } else { a },
            if b == -99999 { 0 } else { b },
            if c == -99999 { 0 } else { c },
        )
    }
}

#[cfg(target_arch = "wasm32")]
fn simpan_mv(a: i32, b: i32, c: i32) {
    // SAFETY: fungsi JS menulis localStorage.
    unsafe { ew_simpan_mv(a, b, c) }
}

// ---------------------------------------------------------------------------
// Uji unit protokol (tanpa jaringan).
// ---------------------------------------------------------------------------
#[cfg(test)]
mod uji {
    use super::*;

    #[test]
    fn escape_balik_sama_dengan_server() {
        for asli in ["halo", "a|b", "c\\d", "e\nf", "g\\|h\n"] {
            assert_eq!(unescape(&escape(asli)), asli);
        }
    }

    #[test]
    fn terapkan_sapaan_dan_posisi_tersimpan() {
        let mut mv = Metaverse::baru();
        mv.terapkan("S|7|Siswa%20Uji|1|2|3|1");
        assert_eq!(mv.id_saya, 7);
        assert!(mv.ada_posisi_server);
        assert_eq!(mv.posisi_server, Some((1.0, 2.0, 3.0)));
        mv.terapkan("D|0|0|Plaza\\pPusat");
        assert_eq!(mv.nama_distrik, "Plaza|Pusat");
        assert_eq!(mv.ruang, 0);
    }

    #[test]
    fn terapkan_gerak_remote_menyimpan_posisi_lama() {
        let mut mv = Metaverse::baru();
        mv.terapkan("S|1|A|0|0|0|0");
        mv.terapkan("J|2|B|1|0|1|0|0");
        assert_eq!(mv.pemain.len(), 1);
        mv.terapkan("R|2|5|0|6|1.5|1");
        let p = &mv.pemain[&2];
        assert_eq!(p.x_lama, 1.0, "posisi lama untuk interpolasi");
        assert_eq!(p.x, 5.0);
        assert_eq!(p.anim, 1);
        mv.terapkan("L|2");
        assert!(mv.pemain.is_empty());
    }

    #[test]
    fn terapkan_chat_dan_sistem() {
        let mut mv = Metaverse::baru();
        mv.terapkan("C|global|Budi|9|Halo\\psemua");
        assert_eq!(mv.chat_baris[0].teks, "Halo|semua");
        mv.terapkan("T|Kamu dimute.");
        assert_eq!(mv.sistem[0], "Kamu dimute.");
        mv.terapkan("O|2|Andi|Budi");
        assert_eq!(mv.online, vec!["Andi", "Budi"]);
    }

    #[test]
    fn koreksi_posisi_diambil_sekali() {
        let mut mv = Metaverse::baru();
        mv.terapkan("W|1|2|3");
        assert_eq!(mv.ambil_koreksi(), Some((1.0, 2.0, 3.0)));
        assert_eq!(mv.ambil_koreksi(), None);
    }

    #[test]
    fn hadiah_hanya_dari_sukses_server_dan_sekali() {
        let mut mv = Metaverse::baru();
        mv.terapkan("N|cooldown|Maksimal 1× per hari.");
        assert_eq!(mv.ambil_hadiah(), None);
        mv.terapkan("N|sukses|Hadiah tercatat.|25");
        assert_eq!(mv.ambil_hadiah(), Some(25));
        assert_eq!(mv.ambil_hadiah(), None);
        mv.terapkan("N|sukses|Hadiah tidak valid.|100");
        assert_eq!(mv.ambil_hadiah(), None);
    }

    #[test]
    fn chat_tombol_sentuh_min_44px_dan_tidak_tumpang_tindih() {
        // Samsung landscape 800x360 + portrait 360x640 + desktop.
        for (lebar, tinggi, sentuh) in
            [(800.0, 360.0, true), (360.0, 640.0, true), (1280.0, 720.0, false)]
        {
            let hud = rect_hud_chat(lebar, tinggi, sentuh);
            if sentuh {
                for r in [
                    hud.tombol,
                    hud.saluan,
                    hud.tutup,
                    hud.kotak,
                    hud.kirim,
                    hud.gabung,
                ] {
                    assert!(
                        r.h >= SENTUH_MIN_CHAT - 0.01,
                        "tombol chat {r:?} di {lebar}x{tinggi} lebih kecil dari 44px"
                    );
                }
                for r in hud.frasa {
                    assert!(r.h >= SENTUH_MIN_CHAT - 0.01, "frasa {r:?} terlalu kecil");
                }
                for r in &hud.online {
                    assert!(r.h >= SENTUH_MIN_CHAT - 0.01, "online {r:?} terlalu kecil");
                }
            }
            // Panel di dalam layar.
            assert!(hud.panel.x >= 0.0 && hud.panel.y >= 0.0);
            assert!(hud.panel.x + hud.panel.w <= lebar + 0.01);
            assert!(hud.panel.y + hud.panel.h <= tinggi + 0.01);
            // Tombol CHAT di atas zona joystick (hanya mode sentuh;
            // joystick di tinggi-68 jari ~48, atasnya ~tinggi-116).
            if sentuh {
                assert!(
                    hud.tombol.y + hud.tombol.h <= tinggi - 100.0 + 0.01,
                    "tombol CHAT menumpuk joystick di {lebar}x{tinggi}: {:?}",
                    hud.tombol
                );
            }
            // Kirim di dalam panel, kotak dan kirim tidak tumpang tindih.
            assert!(hud.kotak.x + hud.kotak.w <= hud.kirim.x + 0.01);
            assert!(hud.kirim.x + hud.kirim.w <= hud.panel.x + hud.panel.w + 0.01);
        }
    }

    #[test]
    fn chat_salu_global_distrik_bisik_berurutan() {
        let mut mv = Metaverse::baru();
        assert_eq!(mv.nama_salu(), "global");
        mv.chat_salu_next();
        assert_eq!(mv.nama_salu(), "distrik");
        mv.chat_salu_next();
        assert_eq!(mv.nama_salu(), "bisik");
        mv.chat_salu_next();
        assert_eq!(mv.nama_salu(), "global");
    }
}
