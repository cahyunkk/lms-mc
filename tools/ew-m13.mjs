// Harness uji Milestone 13: spawn aman, kanal/renang/keluar tepi,
// air/daun, hotbar/UI, fast travel, HP. Via CDP tanpa dependensi.
// Pakai: node tools/ew-m13.mjs <dir-static-game> <dir-output>
// Browser: CHROME_PATH (opsional) > Chrome/Edge Windows > chromium Linux.
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, ev, shot, keyDown, keyUp, hold, tap, click, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8913,
  devtoolsPort: 9339,
  windowSize: '1280,720',
});

// Daftar distrik desktop 1280x720: x687 kolom188, y78 baris40.
async function fastTravel(indeks, nama, sudahTerbuka = false) {
  if (!sudahTerbuka) await tap('KeyN', 'n');
  await sleep(400);
  const kol = indeks % 2, bar = Math.floor(indeks / 2);
  await click(687 + kol * 188 + 90, 78 + bar * 40 + 18);
  await sleep(4000);
  await shot(nama);
  console.log('FPS', nama, await fpsMeasure());
}

// --- Spawn aman + hotbar/UI bawaan ---
await load(base, 1280, 720);
console.log('FPS desktop spawn M13', await fpsMeasure());
await sleep(1500);
await shot('desktop-spawn-aman-hotbar.png');

// Ke selatan menuju kanal Galeri/plaza (spawn z=8, kanal z~24).
async function sprint(code, keyName, ms) {
  await keyDown('ShiftLeft', 'Shift'); await hold(code, keyName, ms); await keyUp('ShiftLeft', 'Shift'); await sleep(350);
}
await sprint('KeyS', 's', 3600);
await shot('desktop-kanal-tepi.png');
// Masuk air lalu kamera orang pertama: permukaan/bawah air.
await hold('KeyS', 's', 1800);
await tap('KeyC', 'c');
await sleep(1200);
await shot('desktop-kanal-di-air.png');
// Tahan Space + maju ke utara: renang naik dan keluar tepi 1 blok.
await keyDown('Space', ' ');
await hold('KeyW', 'w', 5200);
await keyUp('Space', ' ');
await sleep(800);
await shot('desktop-keluar-kanal.png');
await tap('KeyC', 'c');

// Peta + fast travel Galeri & Kios (indeks 1) harus mendarat kering.
await fastTravel(1, 'desktop-fast-travel-galeri-kering.png');
await fastTravel(2, 'desktop-pasar-ramai-npc.png');
await fastTravel(23, 'desktop-distrik-pelabuhan.png');
await tap('Escape', 'Escape');
await sleep(600);
await shot('desktop-menu-ui.png');
await tap('Escape', 'Escape');

// HP portrait/landscape + joystick.
await load(base, 390, 844, true);
console.log('FPS hp hub M13', await fpsMeasure());
await shot('hp-hub-hotbar.png');
await tap('KeyN', 'n');
await shot('hp-peta-besar.png');
await tap('Escape', 'Escape');
await load(base, 844, 390, true);
await shot('hp-landscape-minimap.png');
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 300, id: 1 }] });
await sleep(200);
await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 105, y: 250, id: 1 }] });
await sleep(1200);
await shot('hp-joystick.png');
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(500);

console.log('localStorage:', await ev('JSON.stringify(Object.fromEntries(Object.entries(localStorage)))'));
console.log('SELESAI M13');
await close();
process.exit(0);
