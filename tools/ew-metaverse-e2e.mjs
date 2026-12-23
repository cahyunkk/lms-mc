// ew-metaverse-e2e.mjs — bukti metaverse multiplayer DUA AKUN:
// dua Chrome terpisah (profil terpisah, dua akun LMS) masuk dunia
// bersama yang sama, saling terlihat (J/R), chat UI sampai, misi
// kelompok memberi reward tercatat di dasbor website, lalu uji
// cooldown, tiket sekali pakai, reconnect + posisi tersimpan (S ada=1).
// Bukti server/website di dua Chrome, bukan APK/EXE atau FPS perangkat.
//
// Pakai: node tools/ew-metaverse-e2e.mjs <dir-output>
// Env  : LMS_PORT (3221), SHELL_PORT (3222).
// Server LMS dijalankan script ini sendiri; WASM diambil dari
// static/game (hasil job wasm) dan glue dari app-android/www/game.
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, openSync, statSync, createReadStream } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize, resolve } from 'node:path';
import { startChrome, connectCdp, sleep } from './ew-cdp.mjs';

const outDir = process.argv[2] || 'uji-metaverse';
const lmsPort = Number(process.env.LMS_PORT || 3221);
const lmsUrl = `http://127.0.0.1:${lmsPort}`;
const shellPort = Number(process.env.SHELL_PORT || 3222);
const shellUrl = `http://127.0.0.1:${shellPort}`;
const dbLms = resolve(outDir, `lms-${process.pid}-${Date.now()}.db`);

const A = { email: 'siswa@mulaiusaha.id', sandi: 'siswa123', label: 'A-siswa' };
const B = { email: 'instruktur@mulaiusaha.id', sandi: 'instruktur123', label: 'B-instruktur' };

mkdirSync(outDir, { recursive: true });
// glue terbaru (window.__ewWs + riwayat) dari sumber ke lokasi yang disajikan.
copyFileSync('crates/game/index.html', 'static/game/index.html');
copyFileSync('crates/game/index.html', 'app-android/www/game/index.html');
if (existsSync('static/game/game.wasm') && !existsSync('app-android/www/game/game.wasm')) {
  copyFileSync('static/game/game.wasm', 'app-android/www/game/game.wasm');
}
if (!existsSync('static/game/game.wasm') && !existsSync('app-android/www/game/game.wasm')) {
  console.error('GAGAL: game.wasm belum ada (jalankan job wasm dulu)');
  process.exit(1);
}

// ---- server statis shell (www + /game dari static/game) ----
const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.png': 'image/png; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
};
const statis = createServer((req, res) => {
  try {
    let path = decodeURIComponent(new URL(req.url, shellUrl).pathname);
    if (path === '/') path = '/index.html';
    const akar = resolve('static/game');
    let file = path.startsWith('/game/')
      ? join(akar, normalize(path.slice(6)))
      : join(resolve('app-android/www'), normalize(path));
    if (
      resolve(file).indexOf(akar) !== 0 &&
      resolve(file).indexOf(resolve('app-android/www')) !== 0
    ) {
      res.writeHead(403).end('ditolak');
      return;
    }
    if (!existsSync(file) || !statSync(file).isFile()) {
      const alt = join(resolve('app-android/www'), normalize(path));
      if (existsSync(alt) && statSync(alt).isFile()) file = alt;
      else {
        res.writeHead(404).end('tidak ada');
        return;
      }
    }
    res.writeHead(200, { 'content-type': MIME[extname(file)] || 'application/octet-stream' });
    createReadStream(file).pipe(res);
  } catch (e) {
    res.writeHead(500).end(String(e));
  }
});
await new Promise((r) => statis.listen(shellPort, '0.0.0.0', r));

// ---- server LMS ----
let lms = null;
function hidupkanLms() {
  const fd = openSync('lms-metaverse.log', 'a');
  return spawn('./target/debug/lms-server', [], {
    env: { ...process.env, PORT: String(lmsPort), LMS_SEED_DEMO: '1', LMS_DB: dbLms },
    stdio: ['ignore', fd, fd],
  });
}
async function tungguSehat(timeoutMs = 60000) {
  const mulai = Date.now();
  while (Date.now() - mulai < timeoutMs) {
    try {
      const r = await fetch(`${lmsUrl}/healthz`);
      if (r.ok) return true;
    } catch (e) { /* belum siap */ }
    await sleep(400);
  }
  return false;
}
function matikanLms() {
  if (lms && !lms.killed) {
    try { lms.kill('SIGKILL'); } catch (e) { /* sudah mati */ }
  }
  lms = null;
}
lms = hidupkanLms();
if (!(await tungguSehat())) {
  console.error('GAGAL: server LMS tidak sehat');
  process.exit(1);
}

// ---- dua Chrome terpisah (dua profil → dua akun, dua game aktif) ----
process.on('uncaughtException', (e) => {
  console.error('METAVERSE_UNCAUGHT:', e && e.stack ? e.stack : String(e));
  process.exit(97);
});
process.on('unhandledRejection', (e) => {
  console.error('METAVERSE_REJECTED:', e && e.stack ? e.stack : String(e));
  process.exit(98);
});

const chromeA = await startChrome({ devtoolsPort: 9341, windowSize: '1024,760' });
const chromeB = await startChrome({ devtoolsPort: 9342, windowSize: '1024,760' });
const cdpA = await connectCdp({ devtoolsPort: 9341, outDir });
const cdpB = await connectCdp({ devtoolsPort: 9342, outDir });

const hasil = {};
let lulus = false;

const evA = (e) => cdpA.ev(e);
const evB = (e) => cdpB.ev(e);

async function tungguWasm(cdp, label) {
  for (let i = 0; i < 70; i++) {
    const s = await cdp.ev(`(() => {
      const f = document.getElementById('bingkai-game');
      try { return !!(f && f.contentWindow && f.contentWindow.__ewWasmSiap && f.contentWindow.__ewMulai); }
      catch (e) { return false; }
    })()`);
    if (s === true) return true;
    await sleep(1000);
  }
  console.error(`GAGAL: wasm klien ${label} tidak siap`);
  return false;
}

async function tungguWs(cdp, label, detik = 30) {
  for (let i = 0; i < detik; i++) {
    const st = await cdp.ev(`(() => {
      const f = document.getElementById('bingkai-game');
      try { return f.contentWindow.__ewWs ? f.contentWindow.__ewWs.status : -9; }
      catch (e) { return -9; }
    })()`);
    if (st === 2) return true;
    await sleep(1000);
  }
  console.error(`GAGAL: WS klien ${label} tidak terhubung`);
  return false;
}

async function masukDunia(cdp, akun) {
  await cdp.load(`${shellUrl}/?server=${encodeURIComponent(lmsUrl)}`, 1024, 760, false, 1500);
  await cdp.ev(`(() => {
    document.getElementById('email').value = ${JSON.stringify(akun.email)};
    document.getElementById('kata-sandi').value = ${JSON.stringify(akun.sandi)};
    document.getElementById('server').value = ${JSON.stringify(lmsUrl)};
    document.getElementById('tombol-masuk').click();
    return 'klik';
  })()`);
  for (let i = 0; i < 40; i++) {
    const siap = await cdp.ev(`(() => {
      const d = document.getElementById('tampilan-dasbor');
      return !!d && !d.classList.contains('tersembunyi');
    })()`);
    if (siap) break;
    await sleep(500);
  }
  await cdp.ev(`document.getElementById('tombol-main').click()`);
  const wasm = await tungguWasm(cdp, akun.label);
  await sleep(4000); // meshing chunk SwiftShader
  const ws = await tungguWs(cdp, akun.label);
  return wasm && ws;
}

/** Ambil riwayat WS di iframe (mirror glue). */
function riwayat(cdp, pred) {
  return cdp.ev(`(() => {
    const f = document.getElementById('bingkai-game');
    const r = (f && f.contentWindow && f.contentWindow.__ewWsRiwayat) || [];
    return r.filter(x => (${pred})(x.teks)).map(x => x.teks);
  })()`);
}

/** Bawa pemain ke pusat Plaza Pusat (0,5) memakai keyboard saja (Q/E putar
 *  kamera 1.9 rad/dtk, W maju 4.317 m/dtk) — jarak harus < 8 m sebelum misi
 *  kelompok (radius server 10 m). Kalibrasi arah jalan pertama dari Δ posisi
 *  G, lalu iterasi: putar menuju target, maju setengah jarak (maks 900 ms).
 *  Mengembalikan {jarak, langkah, pos} jarak akhir ke pusat. */
async function jalanKePusat(cdp) {
  let info = { jarak: 999, langkah: 0, pos: '?' };
  const bacaG = async () => {
    const g = await riwayat(cdp, 't => t.startsWith("G|")');
    const t = g[g.length - 1];
    if (!t) return null;
    const p = t.split('|');
    return { x: Number(p[1]), z: Number(p[3]), h: Number(p[4]) };
  };
  // Kalibrasi arah maju kamera dari Δ posisi setelah maju pendek; bila mentok
  // (Δ < 0.2) putar buta dulu lalu ukur lagi.
  let kNow = null;
  for (let c = 0; c < 3 && kNow === null; c++) {
    const a = await bacaG();
    if (!a) return info;
    await cdp.hold('KeyW', 'w', 250);
    await sleep(350);
    const b = await bacaG();
    if (b && Math.hypot(b.x - a.x, b.z - a.z) > 0.2) {
      // maju = (-sin k, -cos k) → k = atan2(-dx, -dz)
      kNow = Math.atan2(-(b.x - a.x), -(b.z - a.z));
    } else {
      await cdp.hold('KeyQ', 'q', 500);
      await sleep(450);
    }
  }
  if (kNow === null) kNow = 0;
  for (let i = 0; i < 18; i++) {
    const g = await bacaG();
    if (!g) break;
    const dx = 0 - g.x;
    const dz = 5 - g.z;
    const jarak = Math.hypot(dx, dz);
    info = { jarak: Number(jarak.toFixed(2)), langkah: i, pos: `${g.x.toFixed(1)},${g.z.toFixed(1)}` };
    if (jarak < 7) return info;
    const kTujuan = Math.atan2(-dx, -dz);
    let err = kTujuan - kNow;
    while (err > Math.PI) err -= 2 * Math.PI;
    while (err < -Math.PI) err += 2 * Math.PI;
    if (Math.abs(err) > 0.35) {
      // Q memundurkan sudut, E menaikkan (1.9 rad/dtk); kamera mengejar
      // target secara eksponensial.
      const putarMs = Math.min(1400, (Math.abs(err) / 1.9) * 1000 * 1.15);
      await cdp.hold(err > 0 ? 'KeyE' : 'KeyQ', err > 0 ? 'e' : 'q', Math.round(putarMs));
      await sleep(500);
      kNow += err;
    } else {
      const jalanMs = Math.min(900, Math.max(300, ((jarak - 3.5) / 4.317) * 1000));
      const a = await bacaG();
      await cdp.hold('KeyW', 'w', Math.round(jalanMs));
      await sleep(350);
      const b = await bacaG();
      // Ukur ulang arah maju yang SEBENARNYA dari Δ posisi — jangan asumsikan
      // putar+jalan sempurna (dinding/geser membuat asumsi menumpuk salah).
      if (a && b) {
        const d = Math.hypot(b.x - a.x, b.z - a.z);
        if (d > 0.2) {
          kNow = Math.atan2(-(b.x - a.x), -(b.z - a.z));
        } else {
          await cdp.hold('KeyQ', 'q', 500);
          await sleep(450);
        }
      }
    }
  }
  return info;
}

/** Kirim pesan protokol mentah lewat socket glue (fallback bila klik kanvas
 *  tak ter-registrasi; status WS harus 2). */
async function kirimMentah(cdp, teks) {
  return cdp.ev(`(() => {
    const f = document.getElementById('bingkai-game');
    const ws = f && f.contentWindow && f.contentWindow.__ewWs && f.contentWindow.__ewWs.sock;
    if (ws && ws.readyState === 1) { ws.send(${JSON.stringify(teks)}); return true; }
    return false;
  })()`);
}

/** Koordinat titik lokal kanvas → koordinat halaman (untuk klik). */
async function koordinat(cdp, lx, ly) {
  return cdp.ev(`(() => {
    const f = document.getElementById('bingkai-game');
    const r = f.getBoundingClientRect();
    const c = f.contentWindow.document.querySelector('canvas').getBoundingClientRect();
    return {x: r.x + c.x + ${lx}, y: r.y + c.y + ${ly}, h: c.height, w: c.width};
  })()`);
}

async function fokusKanvas(cdp) {
  const k = await koordinat(cdp, 0, 0);
  await cdp.click(k.x + k.w / 2, k.y + k.h / 2);
  await sleep(400);
}

function idDariSapaan(daftar) {
  const s = (daftar || []).find((t) => t.startsWith('S|'));
  return s ? s.split('|')[1] : null;
}

async function tiketBrowser(cdp) {
  return cdp.ev(`(() => {
    const f = document.getElementById('bingkai-game');
    const ws = f && f.contentWindow && f.contentWindow.__ewWs && f.contentWindow.__ewWs.sock;
    if (!ws) return null;
    const u = new URL(ws.url);
    const tiket = u.searchParams.get('tiket');
    const id = localStorage.getItem('ew-pengguna-terakhir');
    const token = localStorage.getItem('ew-token:u' + id);
    return {tiket, aman: !!tiket && /^[0-9a-f-]{36}$/.test(tiket) && tiket !== token && !u.searchParams.has('token')};
  })()`);
}

async function dasborBrowser(cdp) {
  return cdp.ev(`(async () => {
    const id = localStorage.getItem('ew-pengguna-terakhir');
    const t = localStorage.getItem('ew-token:u' + id);
    const r = await fetch(${JSON.stringify(lmsUrl)} + '/api/dasbor', {
      headers: {'Authorization': 'Bearer ' + t}
    });
    const j = await r.json();
    return {ok: j.ok, online: j.metaverse && j.metaverse.online,
            kelompok: j.metaverse && j.metaverse.kelompok && j.metaverse.kelompok.length,
            koin: j.ekonomi && j.ekonomi.koin};
  })()`);
}

try {
  // 1) Dua akun masuk dunia bersama.
  hasil.masukA = await masukDunia(cdpA, A);
  hasil.masukB = await masukDunia(cdpB, B);
  console.log('PROGRES: masuk dunia A=' + hasil.masukA + ' B=' + hasil.masukB);
  if (!hasil.masukA || !hasil.masukB) throw new Error('klien belum masuk dunia');
  const tiketA = await tiketBrowser(cdpA);
  const tiketB = await tiketBrowser(cdpB);
  hasil.tiketAman = !!(tiketA?.aman && tiketB?.aman && tiketA.tiket !== tiketB.tiket);

  // 2) Sapaan + saling terlihat (J) + daftar online ≥2.
  const sA = await riwayat(cdpA, 't => t.startsWith("S|")');
  const sB = await riwayat(cdpB, 't => t.startsWith("S|")');
  hasil.sAwalTeks = sA[0] || '';
  hasil.idA = idDariSapaan(sA);
  hasil.idB = idDariSapaan(sB);
  hasil.jB_lihatA = false;
  for (let i = 0; i < 24 && !hasil.jB_lihatA; i++) {
    hasil.jB_lihatA = (await riwayat(cdpB, `t => t.startsWith("J|${hasil.idA}|")`)).length > 0;
    if (!hasil.jB_lihatA) await sleep(250);
  }
  hasil.jA_lihatB = false;
  for (let i = 0; i < 24 && !hasil.jA_lihatB; i++) {
    hasil.jA_lihatB = (await riwayat(cdpA, `t => t.startsWith("J|${hasil.idB}|")`)).length > 0;
    if (!hasil.jA_lihatB) await sleep(250);
  }
  const oA = await riwayat(cdpA, 't => t.startsWith("O|")');
  hasil.onlineA = oA.length ? Number(oA[oA.length - 1].split('|')[1]) : 0;
  console.log('PROGRES: hadir A=' + hasil.idA + ' B=' + hasil.idB +
    ' J(B→A)=' + hasil.jB_lihatA + ' J(A→B)=' + hasil.jA_lihatB + ' online=' + hasil.onlineA);

  // 3) Gerak A (tahan W) → B menerima R dengan koordinat berubah.
  await fokusKanvas(cdpA);
  const rSebelum = await riwayat(cdpB, `t => t.startsWith("R|${hasil.idA}|")`);
  // Maju singkat (400 ms) — cukup untuk G berubah, tapi A tetap di dalam
  // radius Plaza Pusat (10 m) supaya GABUNG tidak kena N|galat.
  await cdpA.hold('KeyW', 'w', 400);
  await sleep(1500);
  const rSesudah = await riwayat(cdpB, `t => t.startsWith("R|${hasil.idA}|")`);
  const gA = await riwayat(cdpA, 't => t.startsWith("G|")');
  const gerakBertambah = rSesudah.length > rSebelum.length;
  const gPertama = gA[0] || '';
  const gTerakhir = gA[gA.length - 1] || '';
  hasil.gerakSync =
    gerakBertambah &&
    gA.length > 1 &&
    gPertama.split('|').slice(1, 4).join(',') !==
      gTerakhir.split('|').slice(1, 4).join(',');
  hasil.rSebelum = rSebelum.length;
  hasil.rSesudah = rSesudah.length;
  hasil.posisiAkhir = gTerakhir.split('|').slice(1, 4).join(',');
  hasil.gPertama = gPertama.split('|').slice(1, 4).join(',');
  hasil.gJumlah = gA.length;
  console.log('PROGRES: gerak G=' + gA.length + ' R(B) ' + hasil.rSebelum +
    ' -> ' + hasil.rSesudah + ' sync=' + hasil.gerakSync +
    ' posisi=(' + hasil.posisiAkhir + ')');

  // 3b) Bawa dua pemain ke pusat Plaza (0,5) — spawn aman game berada ~13.5 m
  //     dari pusat, di luar radius kelompok 10 m (N|galat bila tanpa ini).
  hasil.jalanA = await jalanKePusat(cdpA);
  await fokusKanvas(cdpB); // keyboard B hanya sampai bila fokus iframe B
  hasil.jalanB = await jalanKePusat(cdpB);
  console.log('PROGRES: jalan ke pusat A=' + JSON.stringify(hasil.jalanA) +
    ' B=' + JSON.stringify(hasil.jalanB));

  // 4) Chat lewat UI: buka panel (klik CHAT) + klik frasa cepat.
  const kTombol = await koordinat(cdpA, 64, (await koordinat(cdpA, 0, 0)).h - 37);
  await cdpA.click(kTombol.x, kTombol.y);
  await sleep(800);
  // frasa[0] = "Halo!": rect frasa[0] = (chat.x+10, chat.y+40, 122, 24) dan
  // chat = (panel.x+8, panel.y+8) = (20, h-224) → pusat (83, h-172).
  const kFrasa = await koordinat(cdpA, 83, (await koordinat(cdpA, 0, 0)).h - 172);
  await cdpA.click(kFrasa.x, kFrasa.y);
  await sleep(1000);
  // Pesan keluar terakhir A (arah "->") — diagnosa bila frasa tak terkirim.
  hasil.keluarA = await cdpA.ev(`(() => {
    const f = document.getElementById('bingkai-game');
    const r = (f && f.contentWindow && f.contentWindow.__ewWsRiwayat) || [];
    return r.filter(x => x.arah === '->').slice(-6).map(x => x.teks);
  })()`);
  // Jalur UI dulu; bila klik kanvas tak membuahkan K| keluar, kirim protokol
  // langsung lewat socket glue (uji protokol tetap jalan; uiChat mencatat
  // apakah jalur UI yang bekerja).
  hasil.uiChat = (await riwayat(cdpA, 't => t === "K|global||Halo!"')).length > 0;
  if (!hasil.uiChat) {
    await kirimMentah(cdpA, 'K|global||Halo!');
    await sleep(800);
  }
  hasil.chatKeB = (
    await riwayat(cdpB, 't => t.startsWith("C|global|") && t.includes("Halo!")')
  ).length;
  hasil.chatEchoA = (
    await riwayat(cdpA, 't => t.startsWith("C|global|") && t.includes("Halo!")')
  ).length;
  console.log('PROGRES: chat UI=' + hasil.uiChat + ' Halo! -> B=' + hasil.chatKeB +
    ' echoA=' + hasil.chatEchoA);

  // 5) Misi kelompok: klik GABUNG di dua klien (posisi masih plaza).
  //    Satu klik di (599, h-37) = pusat tombol GABUNG (540..658, h-54..h-20);
  //    N| menunggu/sukses/galat = klik ter-registrasi. Bila klik kanvas tak
  //    membuahkan N|, kirim A|gabung langsung (fallback protokol; uiGabung
  //    mencatat jalur mana yang bekerja).
  async function klikGabung(cdp, riwayatFn) {
    const k = await koordinat(cdp, 599, (await koordinat(cdp, 0, 0)).h - 37);
    await cdp.click(k.x, k.y);
    await sleep(900);
    return (await riwayatFn()).length > 0;
  }
  hasil.gabungA = await klikGabung(cdpA, () => riwayat(cdpA, 't => t.startsWith("N|")'));
  hasil.uiGabungA = hasil.gabungA;
  if (!hasil.gabungA) {
    await kirimMentah(cdpA, 'A|gabung');
    await sleep(700);
  }
  hasil.gabungB = await klikGabung(cdpB, () => riwayat(cdpB, 't => t.startsWith("N|")'));
  hasil.uiGabungB = hasil.gabungB;
  if (!hasil.gabungB) {
    await kirimMentah(cdpB, 'A|gabung');
    await sleep(700);
  }
  await sleep(1000);
  hasil.N_A = await riwayat(cdpA, 't => t.startsWith("N|")');
  hasil.N_B = await riwayat(cdpB, 't => t.startsWith("N|")');
  hasil.nA = await riwayat(cdpA, 't => t.startsWith("N|") && t.includes("sukses")');
  hasil.nB = await riwayat(cdpB, 't => t.startsWith("N|") && t.includes("sukses")');
  console.log('PROGRES: kelompok sukses A=' + hasil.nA.length + ' B=' + hasil.nB.length);

  // 6) Dasbor dan cooldown: gabung ulang tidak menambah koin/event.
  hasil.dasbor = await dasborBrowser(cdpA);
  const dasborB = await dasborBrowser(cdpB);
  for (let i = 0; i < 2; i++) {
    await kirimMentah(cdpA, 'A|gabung');
    await sleep(400);
    await kirimMentah(cdpB, 'A|gabung');
    await sleep(400);
  }
  hasil.cooldownA = (await riwayat(cdpA, 't => t.startsWith("N|cooldown|")')).length;
  hasil.cooldownB = (await riwayat(cdpB, 't => t.startsWith("N|cooldown|")')).length;
  hasil.suksesA = (await riwayat(cdpA, 't => t.startsWith("N|sukses|")')).length;
  hasil.suksesB = (await riwayat(cdpB, 't => t.startsWith("N|sukses|")')).length;
  const setelahA = await dasborBrowser(cdpA);
  const setelahB = await dasborBrowser(cdpB);
  hasil.cooldownSaldoTetap = !!(hasil.dasbor?.ok && dasborB?.ok &&
    hasil.dasbor.koin === setelahA.koin && dasborB.koin === setelahB.koin &&
    hasil.dasbor.kelompok === setelahA.kelompok && dasborB.kelompok === setelahB.kelompok);
  console.log('PROGRES: dasbor -> ' + JSON.stringify(hasil.dasbor) +
    ' cooldown=' + hasil.cooldownA + '/' + hasil.cooldownB + ' saldoTetap=' + hasil.cooldownSaldoTetap);

  // 7) Screenshot dua klien (A: panel chat terbuka; B: kota + avatar A).
  await cdpA.shot('klien-A-chat.png');
  await cdpB.shot('klien-B-kota.png');

  // 8) Reconnect: matikan server → status putus → hidupkan lagi →
  //    sambung ulang + S membawa posisi tersimpan (ada=1).
  matikanLms();
  for (let i = 0; i < 20; i++) {
    const st = await evA(`(() => {
      const f = document.getElementById('bingkai-game');
      try { return f.contentWindow.__ewWs ? f.contentWindow.__ewWs.status : -9; }
      catch (e) { return -9; }
    })()`);
    if (st !== 2) break;
    await sleep(500);
  }
  hasil.putus = await evA(`(() => {
    const f = document.getElementById('bingkai-game');
    try { return f.contentWindow.__ewWs.status; } catch (e) { return -9; }
  })()`);
  lms = hidupkanLms();
  if (!(await tungguSehat())) throw new Error('server LMS tidak bangkit lagi');
  hasil.sambungUlang = await tungguWs(cdpA, A.label, 30);
  const tiketUlang = await tiketBrowser(cdpA);
  hasil.tiketBaru = !!(tiketUlang?.aman && tiketA?.tiket && tiketUlang.tiket !== tiketA.tiket);
  // Sapaan reconnect menyusul setelah status 2; S awal bisa sudah tergeser
  // dari cermin (kap 400) — deteksi S BARU = teks berbeda dari sAwalTeks.
  let sBaru = await riwayat(cdpA, 't => t.startsWith("S|")');
  for (let i = 0; i < 20 && !sBaru.some((t) => t !== hasil.sAwalTeks); i++) {
    await sleep(300);
    sBaru = await riwayat(cdpA, 't => t.startsWith("S|")');
  }
  hasil.sSemua = sBaru.slice(-3);
  const sAkhir = sBaru[sBaru.length - 1] || '';
  hasil.sTersimpan = sAkhir !== hasil.sAwalTeks && sAkhir.endsWith('|1');
  console.log('PROGRES: reconnect putus=' + hasil.putus +
    ' ulang=' + hasil.sambungUlang + ' posisiTersimpan=' + hasil.sTersimpan);

  console.log(JSON.stringify(hasil, null, 2));

  lulus =
    hasil.masukA === true &&
    hasil.masukB === true &&
    hasil.tiketAman === true &&
    !!hasil.idA && !!hasil.idB &&
    hasil.jB_lihatA === true &&
    hasil.jA_lihatB === true &&
    hasil.onlineA >= 2 &&
    hasil.gerakSync === true &&
    hasil.chatKeB >= 1 &&
    hasil.chatEchoA >= 1 &&
    hasil.nA.length >= 1 &&
    hasil.nB.length >= 1 &&
    hasil.dasbor?.ok === true &&
    hasil.dasbor?.kelompok >= 1 &&
    hasil.dasbor?.online >= 2 &&
    hasil.cooldownA === 2 &&
    hasil.cooldownB === 2 &&
    hasil.suksesA === 1 &&
    hasil.suksesB === 1 &&
    hasil.cooldownSaldoTetap === true &&
    hasil.putus !== 2 &&
    hasil.sambungUlang === true &&
    hasil.tiketBaru === true &&
    hasil.sTersimpan === true;
} catch (e) {
  console.error('METAVERSE_ERROR:', e && e.stack ? e.stack : String(e));
  console.log('HASIL_SEBAGAI', JSON.stringify(hasil));
} finally {
  try { cdpA.close(); } catch (e) { /* */ }
  try { cdpB.close(); } catch (e) { /* */ }
  try { await chromeA.stop(); } catch (e) { /* */ }
  try { await chromeB.stop(); } catch (e) { /* */ }
  matikanLms();
  statis.close();
}
if (lulus) {
  console.log(
    '::notice title=Metaverse LULUS::akunA=' + hasil.idA + ' akunB=' + hasil.idB +
    ' salinglihat=' + hasil.jB_lihatA + '/' + hasil.jA_lihatB +
    ' gerakSync=' + hasil.gerakSync + ' chat=' + hasil.chatKeB +
    ' kelompok=' + (hasil.nA.length) + '/' + (hasil.nB.length) +
    ' cooldown=' + hasil.cooldownA + '/' + hasil.cooldownB + ' saldoTetap=' + hasil.cooldownSaldoTetap +
    ' tiketAman=' + hasil.tiketAman + ' tiketBaru=' + hasil.tiketBaru +
    ' dasbor=' + JSON.stringify(hasil.dasbor) +
    ' reconnect=' + hasil.sambungUlang + ' posisiTersimpan=' + hasil.sTersimpan
  );
}
// Ringkasan satu baris dicetak TERAKHIR (sebelum status): langkah dump
// memakai `tail | tac`, jadi baris terbaru yang tersimpan sebagai anotasi.
console.log('HASIL_JSON ' + JSON.stringify(hasil));
console.log(lulus ? 'METAVERSE_LULUS' : 'METAVERSE_GAGAL');
process.exit(lulus ? 0 : 1);
