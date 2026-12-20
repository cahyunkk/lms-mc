// Bukti visual v0.13.0: daun pintu terlihat di bidang fasad.
//
// Harness ini TIDAK menavigasi: pemain tetap di spawn plaza (0,0,8)
// dan kamera hanya diputar di tempat dalam mode orang pertama, jadi
// hasilnya deterministik walau ada NPC/peti di sekitar.
//
// Konvensi yaw engine: maju = (-sin yaw, -cos yaw).
//   yaw    0 = utara (-z)      yaw  -90 = timur (+x)
//   yaw   90 = barat (-x)      yaw  180 = selatan (+z)
// Q menurunkan yaw, E menaikkan yaw, laju 1,9 rad/dtk.
//
// Bangunan sekitar spawn yang diharapkan masuk frame:
//   utara   : Arena Tantangan (x -6..6, z -18)
//   timur   : Galeri Bisnis  (x 8..15,  z 1..9,  pintu di fasad z=9)
//   barat   : Kios Modal     (x -15..-9, z 0..8, pintu di fasad z=8)
//   selatan : sungai + jembatan
//
// Pakai: node tools/ew-bukti-pintu.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { shot, keyDown, keyUp, tap, load, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8921,
  devtoolsPort: 9341,
  windowSize: '1280,720',
});

const YAW = 1.9; // rad/dtk (engine: sudut_target ±= 1.9 * dt)
// rad/dtk → derajat/ms: kalikan 180/π, JANGAN bagi 57,3.
// Rumus lama YAW/57.3/1000 salah 3283x → tahan Q/E ±45 menit dan
// timeout CI membunuh proses (run 50606339217 & 50608373699).
const DERAJAT_PER_MS = (YAW * 180) / Math.PI / 1000;

async function tahan(code, keyName, ms) {
  // Batas 15 dtk/putaran; putaran sah terpanjang 180° ≈ 1,65 dtk.
  ms = Math.min(15000, Math.max(80, Math.round(ms)));
  await keyDown(code, keyName);
  await sleep(ms);
  await keyUp(code, keyName);
  await sleep(900);
}

let yaw = 0; // yaw absolut saat ini (derajat)

/** Putar ke `tujuan` derajat lewat jalur terpendek. */
async function putarKe(tujuan) {
    let selisih = ((tujuan - yaw + 540) % 360) - 180;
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

// Orang pertama: kamera menempel di mata sehingga fasad tidak
// terhalang badan avatar atau objek di belakang pemain.
await tap('KeyC', 'c');
await sleep(1500);

const sapuan = [
    [-90, 'timur-galeri-bisnis'],
    [-45, 'timurlaut'],
    [0, 'utara-arena-tantangan'],
    [45, 'baratlaut'],
    [90, 'barat-kios-modal'],
    [135, 'baratdaya'],
    [180, 'selatan-sungai'],
    [-135, 'tenggara'],
];

let nomor = 1;
for (const [derajat, nama] of sapuan) {
    await putarKe(derajat);
    await shot(`pintu-${String(nomor).padStart(2, '0')}-${nama}.png`);
    nomor += 1;
}

console.log('SELESAI SAPUAN 360');
await close();
process.exit(0);
