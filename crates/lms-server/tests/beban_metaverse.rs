//! Uji beban dunia bersama: 21 klien WebSocket NYATA (RFC6455
//! hand-rolled) melawan binary `lms-server` yang di-spawn dari test
//! ini (`CARGO_BIN_EXE_lms-server`) dengan DB sementara.
//!
//! Ambang yang diverifikasi (target milestone ≥20 pemain/instance):
//! 1. 21 klien menukar token LMS → tiket WS sekali pakai → `S` sapa
//!    + `O` daftar online penuh (token tidak pernah di URL).
//! 2. 20 klien di ruang 0 semuanya saling terima `R` (broadcast gerak).
//! 3. Klien ke-21 masuk `ruang` instance baru (`D|…|1|…`).
//! 4. Chat global diterima SEMUA klien lintas ruang.
//! 5. Teleport ditolak dengan koreksi `W`.
//! 6. Misi kelompok Plaza Pusat memberi `N|sukses` + baris DB; tekan
//!    ulang dalam cooldown harian → `N|cooldown`, koin TIDAK bertambah.
//! 7. Putusnya satu klien memicu `L` ke klien lain.
//! 8. Tiket WS bekas (sudah dipakai) ditolak handshake (401).
//! Waktu broadcast ikut dicetak sebagai catatan latensi.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const JUMLAH: usize = 20;

fn epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ambil_frame(buf: &[u8]) -> Option<(u8, Vec<u8>, usize)> {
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
    if isi > 8 * 1024 * 1024 {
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

/// Klien WebSocket sederhana (blocking, satu thread per klien).
struct Klien {
    stream: TcpStream,
    buf: Vec<u8>,
    nama: String,
    /// Tiket WS sekali pakai yang dipakai klien ini (untuk uji bekas).
    tiket: String,
}

/// Tukar token sesi → tiket WS sekali pakai (POST /api/ws-tiket).
/// Token tidak pernah masuk URL handshake (audit: token di query WS).
fn minta_tiket(port: u16, token: &str) -> String {
    let alamat = ("127.0.0.1", port)
        .to_socket_addrs()
        .expect("alamat tiket")
        .next()
        .expect("resolved tiket");
    let mut stream =
        TcpStream::connect_timeout(&alamat, Duration::from_secs(5)).expect("connect tiket");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let minta = format!(
        "POST /api/ws-tiket HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Authorization: Bearer {token}\r\nContent-Length: 0\r\n\
         Connection: close\r\n\r\n"
    );
    stream
        .write_all(minta.as_bytes())
        .expect("tulis minta tiket");
    let mut balasan = String::new();
    stream
        .read_to_string(&mut balasan)
        .expect("baca balasan tiket");
    assert!(
        balasan.contains(" 200 "),
        "minta tiket ditolak: {}",
        balasan.lines().next().unwrap_or("?")
    );
    let pola = "\"tiket\":\"";
    let i = balasan.find(pola).expect("balasan memuat kunci tiket") + pola.len();
    let sisa = &balasan[i..];
    let akhir = sisa.find('"').expect("nilai tiket tertutup");
    assert!(!sisa[..akhir].is_empty(), "tiket kosong");
    sisa[..akhir].to_owned()
}

/// Coba handshake `/ws?tiket=…` tanpa ekspektasi sukses; kembalikan
/// baris status HTTP pertama (mis. `HTTP/1.1 401 Unauthorized`).
fn coba_ws_tiket(port: u16, tiket: &str) -> String {
    let alamat = ("127.0.0.1", port)
        .to_socket_addrs()
        .expect("alamat uji")
        .next()
        .expect("resolved uji");
    let mut stream =
        TcpStream::connect_timeout(&alamat, Duration::from_secs(5)).expect("connect uji");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let minta = format!(
        "GET /ws?tiket={tiket} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Upgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(minta.as_bytes()).expect("tulis uji");
    let mut header = Vec::new();
    loop {
        let mut b = [0u8; 1];
        match stream.read(&mut b) {
            Ok(0) => break,
            Ok(_) => header.push(b[0]),
            Err(e) => panic!("timeout uji handshake: {e}"),
        }
        if header.len() > 8192 || header.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&header)
        .lines()
        .next()
        .unwrap_or("?")
        .to_owned()
}

impl Klien {
    fn sambung(port: u16, token: &str, nama: &str) -> Klien {
        // Tiket sekali pakai dulu, baru handshake dengan `?tiket=`.
        let tiket = minta_tiket(port, token);
        let alamat = ("127.0.0.1", port)
            .to_socket_addrs()
            .expect("alamat")
            .next()
            .expect("resolved");
        let mut stream =
            TcpStream::connect_timeout(&alamat, Duration::from_secs(5)).expect("connect ws");
        stream
            .set_read_timeout(Some(Duration::from_millis(120)))
            .ok();
        stream.set_nodelay(true).ok();
        let minta = format!(
            "GET /ws?tiket={tiket} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
             Upgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(minta.as_bytes()).expect("tulis handshake");
        let mut k = Klien {
            stream,
            buf: Vec::new(),
            nama: nama.to_owned(),
            tiket,
        };
        let mut header = Vec::new();
        loop {
            let mut b = [0u8; 1];
            match k.stream.read(&mut b) {
                Ok(0) => panic!("[{nama}] server menutup saat handshake"),
                Ok(_) => header.push(b[0]),
                Err(e) => panic!("[{nama}] timeout handshake: {e}"),
            }
            if header.len() > 8192 {
                panic!("[{nama}] header handshake terlalu besar");
            }
            if header.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let h = String::from_utf8_lossy(&header);
        assert!(h.contains(" 101 "), "[{nama}] handshake ditolak: {h}");
        k
    }

    fn kirim(&mut self, teks: &str) {
        let payload = teks.as_bytes();
        let mask = [0x11u8, 0x22, 0x33, 0x44];
        let mut v = vec![0x81u8];
        let n = payload.len();
        if n < 126 {
            v.push(0x80 | n as u8);
        } else {
            v.push(0x80 | 126);
            v.extend_from_slice(&(n as u16).to_be_bytes());
        }
        v.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            v.push(b ^ mask[i % 4]);
        }
        self.stream.write_all(&v).expect("tulis frame");
    }

    fn frame_berikut(&mut self) -> Option<(u8, Vec<u8>)> {
        loop {
            if let Some((op, payload, pakai)) = ambil_frame(&self.buf) {
                self.buf.drain(..pakai);
                return Some((op, payload));
            }
            let mut temp = [0u8; 4096];
            match self.stream.read(&mut temp) {
                Ok(0) => return None,
                Ok(n) => self.buf.extend_from_slice(&temp[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return None
                }
                Err(_) => return None,
            }
        }
    }

    /// Kumpulkan pesan teks selama durasi (blocking dengan timeout).
    fn kumpulkan(&mut self, durasi: Duration) -> Vec<String> {
        let batas = Instant::now() + durasi;
        let mut hasil = Vec::new();
        while Instant::now() < batas {
            match self.frame_berikut() {
                Some((0x1, p)) => hasil.push(String::from_utf8_lossy(&p).into_owned()),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
        hasil
    }

    /// Tunggu satu pesan yang memenuhi predikat dalam batas waktu.
    fn tunggu(&mut self, durasi: Duration, pred: impl Fn(&str) -> bool) -> Option<String> {
        let batas = Instant::now() + durasi;
        while Instant::now() < batas {
            match self.frame_berikut() {
                Some((0x1, p)) => {
                    let teks = String::from_utf8_lossy(&p).into_owned();
                    if pred(&teks) {
                        return Some(teks);
                    }
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
        None
    }
}

/// Penjaga proses server: matikan walau test panic.
struct JagaServer(Child);

impl Drop for JagaServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn jalankan_server(port: u16, db: &std::path::Path) -> Child {
    // stdout+stderr ke file AGGREGAT agar kegagalan boot terbaca dari CI log.
    // Stdio tidak punya try_clone publik — buka dua handle: satu truncate,
    // satu append (urutan create penting supaya tidak saling menghapus).
    let berkas_log = db.with_extension("log");
    let ke_log = |potong: bool| {
        use std::io::Write as _;
        let hasil = if potong {
            std::fs::File::create(&berkas_log)
        } else {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&berkas_log)
        };
        hasil.map(Stdio::from).unwrap_or_else(|_| Stdio::null())
    };
    Command::new(env!("CARGO_BIN_EXE_lms-server"))
        .env("PORT", port.to_string())
        .env("LMS_BIND", "127.0.0.1")
        .env("LMS_DB", db)
        .env("LMS_DATA_DIR", db.with_extension("data"))
        .env("LMS_ENV", "development")
        .env("LMS_LOG_GERAK", "1") // baca t_ms dari log untuk assert span
        .stdout(ke_log(true))
        .stderr(ke_log(false))
        .spawn()
        .expect("menjalankan binary lms-server")
}

fn tunggu_sehat(port: u16) {
    for _ in 0..150 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n");
            let mut b = [0u8; 128];
            if let Ok(n) = s.read(&mut b) {
                if String::from_utf8_lossy(&b[..n]).contains("200") {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("server LMS tidak sehat dalam 15 detik");
}

#[test]
fn beban_20_klien_dunia_bersama() {
    // Port bebas + DB sementara.
    let port = TcpListener::bind(("127.0.0.1", 0))
        .expect("port")
        .local_addr()
        .expect("addr")
        .port();
    let mut db: PathBuf = std::env::temp_dir();
    db.push(format!("ew-beban-metaverse-{}.db", epoch()));
    let _server = JagaServer(jalankan_server(port, &db));
    tunggu_sehat(port);

    // Siapkan 21 akun + token langsung di DB (server memegang WAL;
    // koneksi kedua aman).
    {
        let conn = rusqlite::Connection::open(&db).expect("buka db uji");
        let sekarang = epoch();
        for i in 0..(JUMLAH + 1) {
            let id = 10_000 + i as i64;
            conn.execute(
                "INSERT OR IGNORE INTO pengguna
                 (id,nama,email,kata_sandi_hash,role,status,bio,kota,
                  avatar_pakaian,avatar_aksesori,avatar_topi)
                 VALUES(?1,?2,?3,'x','siswa','aktif','','',0,0,0)",
                rusqlite::params![id, format!("Beban{i}"), format!("beban{i}@uji.id")],
            )
            .expect("insert pengguna uji");
            conn.execute(
                "INSERT OR IGNORE INTO sesi
                 (token,pengguna_id,csrf,dibuat_epoch,kedaluwarsa_epoch)
                 VALUES(?1,?2,'uji',?3,?4)",
                rusqlite::params![format!("token-beban-{i}"), id, sekarang, sekarang + 86_400],
            )
            .expect("insert sesi uji");
        }
    }

    // 1) Sambungkan semua klien + tunggu sapaan `S`.
    let mut klien: Vec<Klien> = Vec::new();
    for i in 0..(JUMLAH + 1) {
        let nama = format!("k{i}");
        let mut k = Klien::sambung(port, &format!("token-beban-{i}"), &nama);
        let sapa = k
            .tunggu(Duration::from_secs(5), |m| m.starts_with("S|"))
            .unwrap_or_else(|| panic!("[{nama}] tidak menerima S"));
        assert!(sapa.contains(&format!("Beban{i}")), "sapaan: {sapa}");
        klien.push(k);
    }
    println!("catatan: {JUMLAH}+1 klien terhubung & tersapa");

    // Daftar online penuh di klien pertama.
    let o = klien[0]
        .tunggu(Duration::from_secs(5), |m| {
            m.starts_with("O|") && m.split('|').nth(1) == Some((JUMLAH + 1).to_string().as_str())
        })
        .expect("O online penuh");
    let jumlah_online: usize = o
        .split('|')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert_eq!(jumlah_online, JUMLAH + 1, "daftar online harus penuh: {o}");

    // 2) Semua klien kecuali ke-21 bergerak di ruang 0; setiap klien
    //    harus menerima broadcast R dari sekitar (ambang konservatif).
    //    CATATAN: x dijaga < 2.0 — pusat "Galeri & Kios" ada di (4,5),
    //    jadi x ≥ 2.1 membuat pemain pindah distrik (lingkar menyusut).
    for i in 0..JUMLAH {
        klien[i].kirim(&format!("G|{}|0|5|0|1", 0.1 + i as f32 * 0.05));
    }
    let mulai = Instant::now();
    let mut jumlah_r_min = usize::MAX;
    let mut jumlah_r_total = 0usize;
    let mut r_per_klien = Vec::new();
    let mut w_per_klien = Vec::new();
    let mut r_waktu = Vec::new();
    for i in 0..JUMLAH {
        // Kolektor berstempel waktu: kapan R pertama/terakhir sampai.
        let batas = Instant::now() + Duration::from_millis(1500);
        let mut r = 0usize;
        let mut w = 0usize;
        let mut pertama: Option<std::time::Duration> = None;
        let mut terakhir = std::time::Duration::ZERO;
        let mut total_frame = 0usize;
        while Instant::now() < batas {
            match klien[i].frame_berikut() {
                Some((0x1, p)) => {
                    total_frame += 1;
                    let t = mulai.elapsed();
                    if p.starts_with(b"R|") {
                        r += 1;
                        if pertama.is_none() {
                            pertama = Some(t);
                        }
                        terakhir = t;
                    } else if p.starts_with(b"W|") {
                        w += 1;
                    }
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
        r_per_klien.push(r);
        w_per_klien.push(w);
        r_waktu.push((pertama, terakhir, total_frame));
        jumlah_r_min = jumlah_r_min.min(r);
        jumlah_r_total += r;
    }
    // Jejak server: kapan tiap G diproses (span pemrosesan = durasi
    // broadcast sesungguhnya; kumpul berturut 20×1.5s bukan ukurannya).
    let mut t_ms_semua: Vec<u64> = Vec::new();
    if let Ok(log) = std::fs::read_to_string(db.with_extension("log")) {
        for baris in log.lines().filter(|b| b.starts_with("gerak:")) {
            println!("catatan: server {baris}");
            if let Some(t) = baris.split("t_ms=").nth(1) {
                if let Ok(n) = t.trim().parse::<u64>() {
                    t_ms_semua.push(n);
                }
            }
        }
    }
    println!(
        "catatan: broadcast gerak: R per klien={r_per_klien:?} W={w_per_klien:?} \
         min={jumlah_r_min} total={jumlah_r_total}; G diproses={}",
        t_ms_semua.len()
    );
    for (i, (p, t, n)) in r_waktu.iter().enumerate() {
        println!("catatan: klien{i} terima {n} frame; R pertama={p:?} terakhir={t:?}");
    }
    assert!(
        jumlah_r_min >= JUMLAH - 5,
        "minimal R per klien {jumlah_r_min} (harap ≥ {})",
        JUMLAH - 5
    );
    assert_eq!(t_ms_semua.len(), JUMLAH, "semua G harus diproses server");
    let span_ms = t_ms_semua
        .iter()
        .copied()
        .max()
        .unwrap_or(0)
        .saturating_sub(t_ms_semua.iter().copied().min().unwrap_or(0));
    assert!(span_ms < 10_000, "pemrosesan G terlalu lama: {span_ms} ms");

    // 3) Klien ke-21 masuk instance/ruang baru karena ruang 0 penuh.
    let d = klien[JUMLAH]
        .tunggu(Duration::from_secs(5), |m| m.starts_with("D|"))
        .expect("D distrik klien ke-21");
    let ruang: u32 = d
        .split('|')
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(99);
    assert_eq!(ruang, 1, "instance ke-21 harus ruang 1: {d}");

    // 4) Chat global diterima semua klien (lintas ruang).
    klien[0].kirim("K|global||Halo dari uji beban");
    let mut chat_ok = 0;
    for i in 0..=JUMLAH {
        let ada = klien[i]
            .tunggu(Duration::from_secs(5), |m| {
                m.starts_with("C|global|") && m.contains("Halo dari uji beban")
            })
            .is_some();
        assert!(ada, "klien {i} tidak menerima chat global");
        chat_ok += 1;
    }
    println!(
        "catatan: chat global diterima {chat_ok}/{} klien",
        JUMLAH + 1
    );

    // 5) Teleport y=500 (di luar batas dunia y≤90) ditolak dengan `W`.
    //    CATATAN: lompatan x jauh TIDAK pasti ditolak bila jeda sejak G
    //    terakhir besar (kecepatan = jarak/dt bisa < 16/s) — pakai batas
    //    posisi yang pasti melanggar.
    klien[3].kirim("G|0|500|5|0|1");
    let w = klien[3]
        .tunggu(Duration::from_secs(4), |m| m.starts_with("W|"))
        .expect("koreksi W untuk teleport");
    println!("catatan: teleport ditolak -> {w}");

    // 6) Misi kelompok di Plaza Pusat: dua klien menekan gabung.
    //    Kredit = maks 1×/hari/akun (cap anti-farming per-menit lama).
    klien[1].kirim("A|gabung");
    klien[2].kirim("A|gabung");
    let n1 = klien[1]
        .tunggu(Duration::from_secs(6), |m| {
            m.starts_with("N|") && m.contains("sukses")
        })
        .expect("N sukses untuk klien 1");
    let n2 = klien[2]
        .tunggu(Duration::from_secs(6), |m| {
            m.starts_with("N|") && m.contains("sukses")
        })
        .expect("N sukses untuk klien 2");
    println!("catatan: kelompok -> {n1} / {n2}");
    let (koin1, koin2, baris) = {
        let conn = rusqlite::Connection::open(&db).expect("buka db uji");
        let jumlah: i64 = conn
            .query_row("SELECT COUNT(*) FROM kelompok_event", [], |r| r.get(0))
            .expect("hitung kelompok_event");
        assert!(jumlah >= 2, "baris kelompok_event {jumlah} < 2");
        let koin = |id: i64| -> i64 {
            conn.query_row(
                "SELECT koin FROM ringkasan_ekonomi WHERE pengguna_id=?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap_or(-1)
        };
        let k1 = koin(10_001); // klien index 1
        let k2 = koin(10_002); // klien index 2
        assert_eq!((k1, k2), (25, 25), "kedua akun menerima +25");
        println!("catatan: kelompok_event = {jumlah} baris, koin {k1}/{k2}");
        (k1, k2, jumlah)
    };

    // 6b) Tekan GABUNG BERULANG dalam cooldown harian: TIDAK menambah
    //     koin/baris — hanya `N|cooldown` yang jelas (audit farming).
    klien[1].kirim("A|gabung");
    klien[2].kirim("A|gabung");
    let c1 = klien[1]
        .tunggu(Duration::from_secs(6), |m| m.starts_with("N|cooldown"))
        .expect("N cooldown untuk klien 1");
    let c2 = klien[2]
        .tunggu(Duration::from_secs(6), |m| m.starts_with("N|cooldown"))
        .expect("N cooldown untuk klien 2");
    assert!(
        c1.contains("1× per hari") && c2.contains("1× per hari"),
        "pesan cooldown jelas: {c1} / {c2}"
    );
    {
        let conn = rusqlite::Connection::open(&db).expect("buka db uji");
        let jumlah: i64 = conn
            .query_row("SELECT COUNT(*) FROM kelompok_event", [], |r| r.get(0))
            .expect("hitung kelompok_event ulang");
        let koin = |id: i64| -> i64 {
            conn.query_row(
                "SELECT koin FROM ringkasan_ekonomi WHERE pengguna_id=?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap_or(-1)
        };
        assert_eq!(jumlah, baris, "tekan ulang tidak menambah baris event");
        assert_eq!(
            (koin(10_001), koin(10_002)),
            (koin1, koin2),
            "tekan ulang dalam cooldown TIDAK menambah koin"
        );
        println!("catatan: cooldown kelompok terverifikasi (koin tetap {koin1}/{koin2})");
    }

    // 7) Putusnya klien di ruang 0 (indeks 19) memicu L ke klien lain
    //    di lingkar minat yang sama.
    drop(klien.remove(JUMLAH - 1));
    let l = klien[0]
        .tunggu(Duration::from_secs(5), |m| m.starts_with("L|"))
        .expect("L saat klien ruang-0 putus");
    println!("catatan: siaran keluar {l}");

    // 8) Tiket WS BEKAS: sudah dipakai saat sambung tadi → handshake
    //    ulang dengan tiket yang sama DITOLAK (401), bukan 101.
    let bekas = klien[0].tiket.clone();
    let status = coba_ws_tiket(port, &bekas);
    assert!(
        status.contains("401"),
        "tiket bekas harus ditolak 401, dapat: {status}"
    );
    println!("catatan: tiket bekas ditolak -> {status}");

    let _ = std::fs::remove_file(&db);
    println!("catatan: uji beban metaverse LULUS (21 klien)");
}
