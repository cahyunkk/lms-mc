// ew-unifikasi-e2e.mjs — bukti unifikasi LMS + Entrepreneur World:
// SATU akun login di shell aplikasi -> misi game di iframe -> koin/
// lencana berubah di dasbor (server yang sama) -> mode offline
// (antrean sementara) -> flush saat server hidup lagi -> avatar
// diganti lewat API website ikut terpakai game.
//
// Pakai: node tools/ew-unifikasi-e2e.mjs <dir-output>
// Env  : LMS_URL (default http://127.0.0.1:3211), SHELL_PORT (3212).
// Server LMS dijalankan script ini sendiri (PORT 3211, LMS_SEED_DEMO=1)
// supaya bisa dimatikan/dihidupkan untuk membuktikan sinkron offline.
import { spawn } from 'node:child_process';
import {
  copyFileSync,
  createReadStream,
  existsSync,
  mkdirSync,
  openSync,
  statSync,
} from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize, resolve } from 'node:path';
import { startChrome, connectCdp, sleep } from './ew-cdp.mjs';

const outDir = process.argv[2] || 'uji-unifikasi';
const lmsPort = Number(process.env.LMS_PORT || 3211);
const lmsUrl = process.env.LMS_URL || `http://127.0.0.1:${lmsPort}`;
const shellPort = Number(process.env.SHELL_PORT || 3212);
const shellUrl = `http://127.0.0.1:${shellPort}`;
const A = {
  email: 'siswa@mulaiusaha.id',
  sandi: 'siswa123',
  avatarBaru: 'merah-tidak-ada-tidak-ada',
};

mkdirSync(outDir, { recursive: true });
// Glue game di www/game sudah ada di repo; wasm diambil dari hasil
// build (static/game) — salin supaya shell menyajikan game terbaru.
if (existsSync('static/game/game.wasm') && !existsSync('app-android/www/game/game.wasm')) {
  copyFileSync('static/game/game.wasm', 'app-android/www/game/game.wasm');
}

// ---- server statis untuk shell aplikasi (www + /game) ----
const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.png': 'image/png',
  '.json': 'application/json',
};
const statis = createServer((req, res) => {
  try {
    let path = decodeURIComponent(new URL(req.url, shellUrl).pathname);
    if (path === '/') path = '/index.html';
    // wasm selalu dari hasil build terbaru.
    const akar = resolve('static/game');
    let file = path.startsWith('/game/')
      ? join(akar, normalize(path.slice(6)))
      : join(resolve('app-android/www'), normalize(path));
    if (resolve(file).indexOf(akar) !== 0 && resolve(file).indexOf(resolve('app-android/www')) !== 0) {
      res.writeHead(403).end('ditolak');
      return;
    }
    if (!existsSync(file) || !statSync(file).isFile()) {
      // fallback glue ter-track di www/game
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

// ---- server LMS (dikendalikan script untuk uji offline) ----
let lms = null;
function hidupkanLms() {
  // FD dibuka sinkron: spawn stdio butuh fd yang sudah terbuka
  // (WriteStream async belum punya fd saat spawn dipanggil).
  const fd = openSync('lms-unifikasi.log', 'a');
  const anak = spawn('./target/debug/lms-server', [], {
    env: { ...process.env, PORT: String(lmsPort), LMS_SEED_DEMO: '1' },
    stdio: ['ignore', fd, fd],
  });
  return anak;
}
async function tungguSehat(timeoutMs = 60000) {
  const mulai = Date.now();
  while (Date.now() - mulai < timeoutMs) {
    try {
      const r = await fetch(`${lmsUrl}/healthz`);
      if (r.ok) return true;
    } catch (e) { /* belum siap */ }
    await sleep(500);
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
  console.error('GAGAL: server LMS tidak sehat dalam 60 dtk');
  process.exit(1);
}

// ---- chrome + CDP ----
process.on('uncaughtException', (e) => {
  console.error('UNIFIKASI_UNCAUGHT:', e && e.stack ? e.stack : String(e));
  process.exit(97);
});
process.on('unhandledRejection', (e) => {
  console.error('UNIFIKASI_REJECTED:', e && e.stack ? e.stack : String(e));
  process.exit(98);
});
const chrome = await startChrome({ devtoolsPort: 9335, windowSize: '1024,720' });
const cdp = await connectCdp({ devtoolsPort: 9335, outDir });
const hasil = {};
const jejakGerak = [];
let lulus = false;

const ev = (e) => cdp.ev(e);
const teks = (id) => ev(`(document.getElementById('${id}')||{}).textContent || ''`);

async function tungguWasm(bingkai = 'bingkai-game') {
  for (let i = 0; i < 40; i++) {
    const s = await ev(`(() => { const f=document.getElementById('${bingkai}'); try { return !!(f && f.contentWindow && f.contentWindow.__ewWasmSiap); } catch(e){ return false; } })()`);
    if (s === true) return true;
    await sleep(1000);
  }
  return false;
}

// Buka misi tertentu lewat tombol pil di dasbor (jalur UI sungguhan).
async function bukaMisi(indeks) {
  await ev(`(() => { const b=document.querySelectorAll('#pil-misi button')[${indeks}]; if(b) b.click(); return !!b; })()`);
}

// Tunggu WASM + generasi dunia.
async function siapkanDunia() {
  const wasm = await tungguWasm();
  await sleep(6500); // SwiftShader lambat: meshing chunk
  return wasm;
}

// Fokuskan canvas lewat DOM, lalu gerakkan pemain dengan strafe relatif
// ke kamera awal (D=timur, A=barat). Jangan klik dunia: pada pointer lock
// klik kiri juga adalah interaksi dan bisa membuka dialog NPC sebelum misi.
async function selesaikanMisi(arah) {
  // Telemetri dibaca dari jendela iframe yang sama dengan game. __ewHud
  // disediakan Rust (posisi/masukan/panel), sedangkan sisanya state glue.
  const baca = () => ev(`(() => {
    const f=document.getElementById('bingkai-game');
    try {
      const w=f.contentWindow;
      const simpan={};
      for (let i=0;i<w.localStorage.length;i++) {
        const k=w.localStorage.key(i);
        if (k && (k.startsWith('ew-misi-') || k.startsWith('ew-antre-'))) {
          simpan[k]=w.localStorage.getItem(k);
        }
      }
      return {
        hasil:w.__ewHasil || null,
        hud:w.__ewHud || null,
        status:w.__ewStatus || '',
        gagal:w.__ewGagal || null,
        siap:!!w.__ewWasmSiap,
        mulai:!!w.__ewMulai,
        fokus:w.document.hasFocus(),
        pointer:w.document.pointerLockElement ? w.document.pointerLockElement.id : null,
        aktif:w.document.activeElement ? w.document.activeElement.id : null,
        src:f.src,
        simpan
      };
    } catch(e) { return {error:String(e)}; }
  })()`);
  const catat = async (label) => {
    const d = await baca();
    jejakGerak.push({arah, label, ...d});
    console.log('PROGRES: gerak ' + arah + ' ' + label + ' -> ' + JSON.stringify(d));
    return d;
  };
  await ev(`(() => {
    const f=document.getElementById('bingkai-game');
    try {
      const w=f.contentWindow;
      if (w.document.pointerLockElement) w.document.exitPointerLock();
      const canvas=w.document.getElementById('glcanvas');
      if (canvas) canvas.focus();
      w.focus();
      return {aktif:w.document.activeElement ? w.document.activeElement.id : null};
    } catch(e) { return {error:String(e)}; }
  })()`);
  await sleep(300);
  await catat('fokus-canvas');
  const target = arah === 'timur' ? [7, 5] : [-7, 4];
  const gerak = arah === 'timur' ? ['KeyD', 'd'] : ['KeyA', 'a'];
  const dekat = (d) => {
    const p = d && d.hud && d.hud.pemain;
    return Array.isArray(p) && p.length === 2 &&
      Math.hypot(p[0] - target[0], p[1] - target[1]) <= 2.35;
  };
  let punyaHud = false;
  for (let i = 0; i < 12; i++) {
    const sebelum = await catat('posisi ' + i);
    if (sebelum.hasil) return sebelum.hasil;
    if (sebelum.hud && Array.isArray(sebelum.hud.pemain)) punyaHud = true;
    if (dekat(sebelum)) {
      // F hanya setelah target misi benar-benar dalam jangkauan; bila
      // ternyata dialog NPC terbuka, tutup dulu agar input tidak terblokir.
      await cdp.tap('KeyF', 'f');
      await sleep(500);
      const d = await catat('F ' + i);
      if (d.hasil) return d.hasil;
      if (d.hud && d.hud.panel === 2) {
        await cdp.tap('Escape', 'Escape');
        await sleep(300);
      }
    } else {
      await cdp.hold(gerak[0], gerak[1], 500);
      await sleep(250);
      const sesudah = await catat('gerak ' + i);
      if (sesudah.hasil) return sesudah.hasil;
      if (sesudah.hud && Array.isArray(sesudah.hud.pemain)) punyaHud = true;
      if (!punyaHud) {
        // Kompatibilitas dengan artefak wasm lama yang belum punya HUD.
        await cdp.tap('KeyF', 'f');
        await sleep(500);
        const d = await catat('fallback-F ' + i);
        if (d.hasil) return d.hasil;
      }
    }
  }
  return (await catat('akhir')).hasil || null;
}

try {
  // 1) Shell login — akun yang sama dengan website.
  await cdp.load(`${shellUrl}/?server=${encodeURIComponent(lmsUrl)}`, 1024, 720, false, 1500);
  await cdp.shot('01-shell-masuk.png');
  hasil.formLogin = await ev(`(() => {
    document.getElementById('email').value = ${JSON.stringify(A.email)};
    document.getElementById('kata-sandi').value = ${JSON.stringify(A.sandi)};
    document.getElementById('server').value = ${JSON.stringify(lmsUrl)};
    document.getElementById('tombol-masuk').click();
    return 'klik-masuk';
  })()`);
  for (let i = 0; i < 40; i++) {
    const siap = await ev(`(() => {
      const d = document.getElementById('tampilan-dasbor');
      const n = (document.getElementById('nama-akun').textContent || '').trim();
      const g = (document.getElementById('galat').textContent || '').trim();
      return {dasbor: !!d && !d.classList.contains('tersembunyi'), nama: n, galat: g};
    })()`);
    if (siap?.dasbor && siap.nama && siap.nama !== '—') break;
    if (siap?.galat) { console.log('DIAG login galat:', siap.galat); break; }
    await sleep(500);
  }
  hasil.namaAkun = (await teks('nama-akun')).trim();
  hasil.galatLogin = (await teks('galat')).trim();
  hasil.serverField = await ev(`document.getElementById('server').value`);
  hasil.statusAwal = (await teks('status-sinkron')).trim();
  console.log('PROGRES: login ->', JSON.stringify({nama: hasil.namaAkun, galat: hasil.galatLogin, server: hasil.serverField, status: hasil.statusAwal}));
  hasil.koinAwal = (await teks('koin')).trim();
  await cdp.shot('02-shell-dasbor.png');

  // 2) Misi 1 (ide-usaha) — spawn dekat NPC timur; putar timur + jalan + F.
  hasil.wasmMisi1 = await (async () => { await bukaMisi(0); return siapkanDunia(); })();
  console.log('PROGRES: wasm misi1 ->', hasil.wasmMisi1, 'src=', await ev(`document.getElementById('bingkai-game').src`));
  await cdp.shot('03-game-misi1.png');
  hasil.misi1 = await selesaikanMisi('timur');
  console.log('PROGRES: misi1 ->', JSON.stringify(hasil.misi1));
  await sleep(1500);
  await cdp.shot('04-game-misi1-selesai.png');

  // 3) Dasbor menampilkan koin/lencana dari server (bukan lokal).
  await ev(`document.getElementById('tombol-dasbor').click()`);
  await sleep(2500);
  hasil.koinMisi1 = (await teks('koin')).trim();
  hasil.badgeMisi1 = (await teks('jumlah-badge')).trim();
  hasil.misiSelesai1 = (await teks('daftar-misi')).trim();
  hasil.selesai1 = await ev(`window.__ewSelesai || null`);
  await cdp.shot('05-dasbor-koin25.png');

  // 4) OFFLINE: matikan server -> dasbor gagal anggun + main misi 2
  //    (progres ditahan di antrean lokal, bukan hilang, bukan dobel).
  matikanLms();
  await sleep(800);
  await ev(`document.getElementById('tombol-muat').click()`);
  await sleep(2500);
  hasil.offlineGalat = (await teks('galat')).trim().slice(0, 160);
  console.log('PROGRES: offline galat ->', JSON.stringify(hasil.offlineGalat));
  await cdp.shot('06-offline-dasbor.png');
  hasil.wasmMisi2 = await (async () => { await bukaMisi(1); return siapkanDunia(); })();
  hasil.misi2Konteks = await ev(`(() => {
    const f=document.getElementById('bingkai-game');
    return {
      src:f.src,
      pil:Array.from(document.querySelectorAll('#pil-misi button')).map(b=>({teks:b.textContent,disabled:b.disabled})),
      galat:(document.getElementById('galat')||{}).textContent || ''
    };
  })()`);
  console.log('PROGRES: konteks misi2 ->', JSON.stringify(hasil.misi2Konteks));
  hasil.misi2Offline = await selesaikanMisi('barat');
  console.log('PROGRES: misi2 offline ->', JSON.stringify(hasil.misi2Offline));
  await sleep(1500);
  hasil.antreOffline = await ev(`(() => {
    let n = 0, kunci = [];
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && k.indexOf('ew-antre') >= 0) {
        try { const a = JSON.parse(localStorage.getItem(k) || '[]'); if (Array.isArray(a)) { n += a.length; kunci.push(k + ':' + a.length); } } catch (e) {}
      }
    }
    return {jumlah: n, kunci: kunci};
  })()`);
  await cdp.shot('07-misi2-offline.png');

  // 5) Server hidup lagi -> flush antrean dari instance game yang masih
  //    hidup (ewKirimAntre global di jendela iframe), tanpa reload wasm
  //    (reload berulang memicu kehabisan memori renderer SwiftShader).
  lms = hidupkanLms();
  if (!(await tungguSehat())) throw new Error('server LMS tidak bangkit');
  hasil.flushPanggilan = await ev(`(() => {
    const f = document.getElementById('bingkai-game');
    if (!f || !f.contentWindow) return 'tanpa-iframe';
    if (typeof f.contentWindow.ewKirimAntre !== 'function') return 'fungsi-tidak-ada';
    f.contentWindow.ewKirimAntre();
    return 'dipanggil';
  })()`);
  console.log('PROGRES: flush ->', hasil.flushPanggilan);
  await sleep(6000); // antrean terkirim + jadwal ulang 15 dtk tidak perlu
  await ev(`document.getElementById('tombol-muat').click()`);
  await sleep(3500);
  hasil.koinSetelahFlush = (await teks('koin')).trim();
  console.log('PROGRES: koin setelah flush ->', hasil.koinSetelahFlush);
  hasil.misiSetelahFlush = (await teks('daftar-misi')).trim();
  hasil.badgeSetelahFlush = (await teks('jumlah-badge')).trim();
  hasil.selesaiSetelahFlush = await ev(`window.__ewSelesai || null`);
  await cdp.shot('08-dasbor-koin55.png');

  // 6) Avatar: ganti lewat API yang dipakai website -> dasbor + game ikut.
  hasil.gantiAvatar = await ev(`(async () => {
    const id = localStorage.getItem('ew-pengguna-terakhir');
    const t = localStorage.getItem('ew-token:u' + id);
    const r = await fetch(${JSON.stringify(lmsUrl)} + '/api/avatar', {
      method: 'POST',
      headers: {'Content-Type': 'application/json', 'X-EW-Event': '1', 'Authorization': 'Bearer ' + t},
      body: JSON.stringify({avatar: ${JSON.stringify(A.avatarBaru)}})
    });
    return {status: r.status, body: (await r.text()).slice(0, 200)};
  })()`);
  await ev(`document.getElementById('tombol-muat').click()`);
  await sleep(2500);
  hasil.avatarShell = await ev(`window.__ewAvatar || null`);
  // Buka game lagi: cukup baca src (berisi avatar terbaru) lalu
  // bebaskan iframe segera — tanpa menunggu wasm (hemat memori).
  await ev(`document.getElementById('tombol-main').click()`);
  await sleep(800);
  hasil.iframeAvatar = await ev(`document.getElementById('bingkai-game').src || ''`);
  await ev(`(() => { const f=document.getElementById('bingkai-game'); if (f) f.src='about:blank'; return 'dibebaskan'; })()`);
  await cdp.shot('09-avatar-baru.png');

  console.log('PROGRES: avatar ->', JSON.stringify({ganti: hasil.gantiAvatar, shell: hasil.avatarShell, iframe: (hasil.iframeAvatar||'').slice(0,160)}));
  hasil.jejakGerak = jejakGerak;
  console.log(JSON.stringify(hasil, null, 2));

  // Gerbang lulus CI.
  // Koin game absolut: modal awal lokal 120 + hadiah 25 = 145 setelah
  // ringkasan; 175 setelah misi 2 (+30). Gerbang memakai batas bawah.
  const koin1 = Number((hasil.koinMisi1 || '').replace(/\D/g, '')) >= 25;
  const flush = Number((hasil.koinSetelahFlush || '').replace(/\D/g, '')) >= 55;
  const misi2Tersimpan = (hasil.misiSetelahFlush || '').includes('modal-awal');
  const avatarOk =
    hasil.gantiAvatar?.status === 200 &&
    hasil.avatarShell === A.avatarBaru &&
    (hasil.iframeAvatar || '').includes('avatar=merah');
  lulus =
    hasil.namaAkun.length > 0 &&
    hasil.wasmMisi1 === true &&
    hasil.misi1?.misi === 'ide-usaha' &&
    koin1 &&
    hasil.offlineGalat.length > 0 &&
    hasil.wasmMisi2 === true &&
    hasil.misi2Offline?.misi === 'modal-awal' &&
    (hasil.antreOffline?.jumlah || 0) > 0 &&
    flush &&
    misi2Tersimpan &&
    avatarOk;
} catch (e) {
  hasil.jejakGerak = jejakGerak;
  console.error('UNIFIKASI_ERROR:', e && e.stack ? e.stack : String(e));
  console.log('HASIL_SEBAGAI', JSON.stringify(hasil));
} finally {
  try { cdp.close(); } catch (e) { /* sudah tertutup */ }
  try { await chrome.stop(); } catch (e) { /* sudah berhenti */ }
  matikanLms();
  statis.close();
}
if (lulus) {
  console.log(
    '::notice title=Unifikasi LULUS::login=' + hasil.namaAkun +
    '; misi1=' + (hasil.misi1 && hasil.misi1.misi) + ' http=' + (hasil.misi1 && hasil.misi1.http) +
    '; koin ' + hasil.koinAwal + ' -> ' + hasil.koinMisi1 + ' -> flush ' + hasil.koinSetelahFlush +
    '; misi2offline=' + (hasil.misi2Offline && hasil.misi2Offline.misi) +
    '; antre=' + JSON.stringify(hasil.antreOffline) +
    '; avatar=' + hasil.avatarShell + ' iframe=' + ((hasil.iframeAvatar || '').includes('avatar=merah'))
  );
}
// Ringkasan satu baris TERAKHIR — dump langkah memakai `tail | tac`, jadi
// baris terbaru (termasuk JSON hasil) yang tersimpan sebagai anotasi.
hasil.jejakGerak = jejakGerak;
console.log('HASIL_JSON ' + JSON.stringify(hasil));
console.log(lulus ? 'UNIFIKASI_LULUS' : 'UNIFIKASI_GAGAL');
process.exit(lulus ? 0 : 1);
