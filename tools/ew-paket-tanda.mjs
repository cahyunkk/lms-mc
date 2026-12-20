// Paket uji: papan tanda berteks "Plaza" dekat spawn (desktop).
// Pemain tetap di TITIK_SPAWN (11.5, 12.4); hanya rotasi yaw +
// maju buta pendek — deterministik seperti ew-bukti-pintu.
//
// Konvensi yaw engine: maju = (-sin yaw, -cos yaw).
//   yaw 0 = utara (-z); yaw 90 = barat (-x).
// Papan penunjuk (2, 17): arah dari spawn → atan2(-dx, -dz).
//
// Pakai: node tools/ew-paket-tanda.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { shot, keyDown, keyUp, tap, load, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8931,
  devtoolsPort: 9351,
  windowSize: '1280,720',
});

const YAW = 1.9; // rad/dtk (engine: sudut_target ±= 1.9 * dt)
// rad/dtk → derajat/ms: kalikan 180/π (lihat catatan di ew-bukti-pintu).
const DERAJAT_PER_MS = (YAW * 180) / Math.PI / 1000;
let yaw = 0; // derajat

async function tahan(code, keyName, ms) {
  // Batas15 dtk per putaran (putaran sah terpanjang 180° ≈1,65 dtk).
  ms = Math.min(15000, Math.max(80, Math.round(ms)));
  await keyDown(code, keyName);
  await sleep(ms);
  await keyUp(code, keyName);
  await sleep(900);
}

async function putarKe(tujuan) {
  const selisih = ((tujuan - yaw + 540) % 360) - 180;
  yaw += selisih;
  if (Math.abs(selisih) < 1) return;
  await tahan(
    selisih > 0 ? 'KeyE' : 'KeyQ',
    selisih > 0 ? 'e' : 'q',
    Math.abs(selisih) / DERAJAT_PER_MS,
  );
}

await load(base, 1280, 720);
await sleep(2500);
// Orang pertama supaya teks papan tak terhalang badan avatar.
await tap('KeyC', 'c');
await sleep(1500);

// Papan penunjuk "Plaza" di (2, 17) dari spawn (11.5, 12.4).
const dx = 2 - 11.5;
const dz = 17 - 12.4;
const derajat = (Math.atan2(-dx, -dz) * 180) / Math.PI;
await putarKe(derajat);
await shot('tanda-01-plaza-lebar.png');

// Maju ±7 blok (jalan ±4,3 b/s) → berhenti ±3 blok dari papan.
await keyDown('KeyW', 'w');
await sleep(1700);
await keyUp('KeyW', 'w');
await sleep(1200);
await shot('tanda-02-plaza-dekat.png');

// Sudut miring kiri: memperlihatkan dua muka papan + tiang.
await tahan('KeyQ', 'q', 400);
await shot('tanda-03-plaza-sudut.png');

console.log('SELESAI TANDA yaw', derajat.toFixed(1));
await close();
process.exit(0);
