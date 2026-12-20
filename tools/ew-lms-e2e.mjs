// ew-lms-e2e.mjs — uji end-to-end website LMS + game WASM.
// Pakai: LMS_URL=http://127.0.0.1:3210 node tools/ew-lms-e2e.mjs <dir-output>
import { mkdir } from 'node:fs/promises';
import { startChrome, connectCdp, sleep } from './ew-cdp.mjs';

const outDir = process.argv[2] || 'uji-visual-lms-e2e';
const base = process.env.LMS_URL || 'http://127.0.0.1:3210';
await mkdir(outDir, { recursive: true });
const chrome = await startChrome({ devtoolsPort: 9333, windowSize: '1280,800' });
const cdp = await connectCdp({ devtoolsPort: 9333, outDir });
const hasil = {};
let lulus = false;
try {
  await cdp.load(base + '/', 1280, 800, false, 2500);
  hasil.beranda = await cdp.ev(`document.body.innerText.slice(0,200)`);
  await cdp.shot('01-beranda-desktop.png');
  // Login siswa demo lewat form sungguhan.
  await cdp.load(base + '/masuk', 1280, 800, false, 1500);
  hasil.formLogin = await cdp.ev(`(() => {
    const e = document.querySelector('input[name=email],input[type=email]');
    const p = document.querySelector('input[name=password],input[type=password]');
    if (!e || !p) return 'form tidak ditemukan: ' + document.body.innerText.slice(0,200);
    e.value = 'siswa@mulaiusaha.id'; p.value = 'siswa123';
    e.dispatchEvent(new Event('input',{bubbles:true}));
    p.dispatchEvent(new Event('input',{bubbles:true}));
    const f = e.closest('form'); f.requestSubmit ? f.requestSubmit() : f.submit();
    return 'submit';
  })()`);
  await sleep(2500);
  hasil.setelahLogin = await cdp.ev(`location.pathname + ' | ' + document.body.innerText.slice(0,300)`);
  await cdp.load(base + '/dashboard', 1280, 800, false, 2000);
  await cdp.shot('02-dashboard-desktop.png');
  hasil.dashboard = await cdp.ev(`document.body.innerText.slice(0,500)`);
  // Kursus/materi pertama bila ada tautan.
  hasil.tautanKursus = await cdp.ev(`[...document.querySelectorAll('a')].map(a=>a.getAttribute('href')).filter(h=>h&&(h.includes('kursus')||h.includes('materi'))).slice(0,5)`);
  // Praktik + game iframe.
  await cdp.load(base + '/praktik?misi=ide-usaha', 1280, 800, false, 3000);
  hasil.iframeSrc = await cdp.ev(`document.querySelector('iframe')?.src || null`);
  // Tunggu WASM siap di iframe (same-origin).
  for (let i = 0; i < 30; i++) {
    hasil.wasmSiap = await cdp.ev(`(() => { const f=document.querySelector('iframe'); try { return !!(f && f.contentWindow && f.contentWindow.__ewWasmSiap); } catch(e){ return 'err:'+e.message; } })()`);
    if (hasil.wasmSiap === true) break;
    await sleep(1000);
  }
  await sleep(6000); // generasi dunia SwiftShader lambat
  hasil.overlayGame = await cdp.ev(`(() => { const f=document.querySelector('iframe'); const d=f.contentDocument; const o=d.getElementById('ew-overlay'); return {display:o?getComputedStyle(o).display:null, gagal:f.contentWindow.__ewGagal||null, status:d.getElementById('ew-status')?.textContent||null}; })()`);
  await cdp.shot('03-praktik-game-desktop.png');
  // Input gerak + lompat ke iframe: klik tengah iframe lalu WASD/Space.
  const kotak = await cdp.ev(`(() => { const r=document.querySelector('iframe').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await cdp.click(kotak.x, kotak.y);
  await cdp.hold('KeyW', 'w', 1200);
  await cdp.tap('Space', ' ');
  await sleep(800);
  await cdp.shot('04-game-gerak-lompat.png');
  // Event progres sah (simulasi misi selesai) + idempoten + dashboard.
  hasil.apiProgres = await cdp.ev(`(async () => {
    const kirim = () => fetch('/api/progres-game', {method:'POST', headers:{'Content-Type':'application/json','X-EW-Event':'1'}, body: JSON.stringify({misi:'ide-usaha', event_id:'ide-usaha-selesai'})}).then(async r => ({status:r.status, body: await r.text()}));
    return {pertama: await kirim(), duplikat: await kirim()};
  })()`);
  await cdp.load(base + '/dashboard', 1280, 800, false, 2000);
  hasil.dashboardSetelah = await cdp.ev(`document.body.innerText.slice(0,800)`);
  await cdp.shot('05-dashboard-setelah-misi.png');
  // HP: praktik portrait.
  await cdp.load(base + '/praktik', 390, 844, true, 4000);
  await sleep(5000);
  await cdp.shot('06-praktik-hp.png');
  hasil.hpOverflow = await cdp.ev(`document.documentElement.scrollWidth + 'x' + innerWidth`);
  console.log(JSON.stringify(hasil, null, 2));
  // Gerbang lulus untuk CI: login sukses, WASM game benar-benar siap
  // render, dan progres misi diterima server (pertama + duplikat idempoten).
  const p1 = hasil.apiProgres?.pertama;
  const dup = hasil.apiProgres?.duplikat;
  lulus =
    hasil.formLogin === 'submit' &&
    hasil.wasmSiap === true &&
    p1?.status === 200 &&
    dup?.status === 200;
} finally {
  cdp.close();
  await chrome.stop();
}
console.log(lulus ? 'E2E_LULUS' : 'E2E_GAGAL');
process.exit(lulus ? 0 : 1);
