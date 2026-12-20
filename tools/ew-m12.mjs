// Harness uji Milestone 12: pintu/interior, NPC pejalan, peta besar
// zoom/legenda, fast travel distrik luar, HP. Via CDP tanpa dependensi.
// Pakai: node tools/ew-m12.mjs <dir-static-game> <dir-output>
// Browser: CHROME_PATH (opsional) > Chrome/Edge Windows > chromium Linux.
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, ev, shot, keyDown, keyUp, hold, tap, click, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8912,
  devtoolsPort: 9338,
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

// --- Plaza ramai NPC pejalan + minimap ---
await load(base, 1280, 720);
console.log('FPS desktop plaza M12', await fpsMeasure());
await sleep(2500);
await shot('desktop-plaza-ramai-npc.png');

// --- Peta besar + zoom/pusat ---
await tap('KeyN', 'n');
await shot('desktop-peta-besar.png');
await click(280, 103); // PUSAT SAYA
await click(588, 103); // zoom +
await shot('desktop-peta-zoom.png');
await tap('Escape', 'Escape');

// --- Pintu + interior Galeri (spawn misi ide usaha di (4,5)) ---
await load(base + '?misi=ide-usaha', 1280, 720);
async function sprint(code, keyName, ms) {
  await keyDown('ShiftLeft', 'Shift'); await hold(code, keyName, ms); await keyUp('ShiftLeft', 'Shift'); await sleep(350);
}
await sprint('KeyS', 's', 5200); // ke selatan jalan depan galeri
await sprint('KeyD', 'd', 6200); // ke timur sejajar pintu galeri
await shot('desktop-pintu-luar-galeri.png');
await sprint('KeyW', 'w', 5200); // masuk lewat pintu 2 blok
await shot('desktop-interior-galeri.png');
await hold('KeyE', 'e', 2200); // putar kamera lihat interior
await shot('desktop-interior-galeri-2.png');
await sprint('KeyS', 's', 5200); // keluar lagi (tidak nyangkut di pintu)
await shot('desktop-keluar-pintu.png');

// --- Pasar ramai + distrik luar via fast travel ---
await fastTravel(2, 'desktop-pasar-ramai-npc.png');
await sleep(2000);
await shot('desktop-pasar-pejalan.png');
await fastTravel(19, 'desktop-distrik-kampus.png');
await fastTravel(26, 'desktop-distrik-satelit-arteri.png');
await fastTravel(23, 'desktop-distrik-pelabuhan.png');
await fastTravel(21, 'desktop-distrik-taman-danau.png');
await fastTravel(18, 'desktop-distrik-desa-tenun.png');
await fastTravel(15, 'desktop-alam-gunung-utara.png');

// --- HP: peta portrait + minimap landscape + joystick ---
await load(base, 390, 844, true);
console.log('FPS hp hub M12', await fpsMeasure());
await shot('hp-hub.png');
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
console.log('SELESAI M12');
await close();
process.exit(0);
