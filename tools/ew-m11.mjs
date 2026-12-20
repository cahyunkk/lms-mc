// Harness uji Milestone 11: skin karakter + importer fixture +
// peta/fast travel distrik jauh + HP, via CDP tanpa dependensi.
// Pakai: node tools/ew-m11.mjs <dir-static-game> <dir-output> <dir-fixture>
// Fixture: skin-fixture.zip (2 PNG orisinal) di dir-fixture.
// Browser: CHROME_PATH (opsional) > Chrome/Edge Windows > chromium Linux.
import { join } from 'node:path';
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir, fixtureDir] = process.argv.slice(2);
const { send, ev, shot, keyDown, keyUp, hold, tap, click, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8911,
  devtoolsPort: 9337,
  windowSize: '1280,720',
  settleMs: 7000,
});
await send('DOM.enable');
await send('Page.setInterceptFileChooserDialog', { enabled: true });

// --- Desktop: karakter belakang/samping/depan via putar kamera Q/E ---
await load(base, 1280, 720);
console.log('FPS desktop hub M11', await fpsMeasure());
await shot('desktop-karakter-belakang.png');
await hold('KeyE', 'e', 2600);
await shot('desktop-karakter-samping.png');
await hold('KeyE', 'e', 2600);
await shot('desktop-karakter-depan.png');
// Jalan + lari + lompat (animasi/controller tidak regresi)
await keyDown('ShiftLeft', 'Shift'); await keyDown('KeyW', 'w'); await sleep(1600);
await shot('desktop-lari.png');
await keyUp('KeyW', 'w'); await keyUp('ShiftLeft', 'Shift'); await sleep(500);
await keyDown('Space', ' '); await sleep(420);
await shot('desktop-lompat.png');
await keyUp('Space', ' '); await sleep(900);
// Kamera orang pertama lalu kembali
await tap('KeyC', 'c');
await shot('desktop-orang-pertama.png');
await tap('KeyC', 'c');

// --- Panel AVATAR/SKIN: ganti skin, arah pratinjau, model ---
await tap('KeyV', 'v');
await shot('desktop-panel-skin.png');
await click(700, 153); // baris 2: Avatar Wanita (slim)
await shot('desktop-panel-skin-wanita.png');
await click(371, 565); // SAMPING
await shot('desktop-panel-skin-samping.png');
await click(443, 565); // BELAKANG
await shot('desktop-panel-skin-belakang.png');
await click(386, 593); // MODEL toggle
await shot('desktop-panel-skin-model.png');
console.log('pilihan skin:', await ev('localStorage.getItem("ew-skin-pilihan-v1:demo-lokal")'));


// Skin commission Fajar: halaman 3-4 daftar skin bawaan.
await click(886, 474); await click(886, 474); // BERIKUT x2 -> halaman 3
await shot('desktop-panel-skin-fajar.png');
await click(700, 107); // Red Coat White Hair
await shot('desktop-panel-skin-red-coat.png');
await tap('KeyV', 'v');
await shot('desktop-karakter-red-coat.png');
await tap('KeyV', 'v');
await click(700, 153); // Purple Lava (halaman tetap 3)
await tap('KeyV', 'v');
await shot('desktop-karakter-purple-lava.png');
await tap('KeyV', 'v');
await click(886, 474); // halaman 4
await click(700, 153); // Axolotl Pink
await shot('desktop-panel-skin-axolotl.png');
await tap('KeyV', 'v');
await shot('desktop-karakter-axolotl.png');
await tap('KeyV', 'v');

// --- Importer fixture zip lewat pemilih berkas sungguhan ---
await click(640, 593); // IMPOR BERKAS (membuat input file)
await sleep(600);
const doc = await send('DOM.getDocument', {});
const inputs = await send('DOM.querySelectorAll', { nodeId: doc.root.nodeId, selector: 'input[type=file]' });
console.log('input file:', inputs.nodeIds.length);
const fixture = join(fixtureDir, 'skin-fixture.zip');
await send('DOM.setFileInputFiles', { files: [fixture], nodeId: inputs.nodeIds[inputs.nodeIds.length - 1] });
await sleep(1800);
await shot('desktop-panel-skin-impor.png');
console.log('pilihan skin impor:', await ev('localStorage.getItem("ew-skin-pilihan-v1:demo-lokal")'));
await tap('KeyV', 'v');
await shot('desktop-karakter-impor.png');

// --- NPC dekat + dialog ---
await load(base + '?misi=modal-awal', 1280, 720);
await hold('KeyA', 'a', 500);
await shot('desktop-npc-dekat.png');
await tap('KeyF', 'f');
await shot('desktop-dialog-npc.png');
await tap('KeyF', 'f');

// --- Peta besar + fast travel distrik jauh ---
await tap('KeyN', 'n');
await shot('desktop-peta-besar.png');
// Daftar distrik desktop: x687 w369 kolom180, y78 baris40+4.
async function fastTravel(indeks, nama, sudahTerbuka = false) {
  if (!sudahTerbuka) await tap('KeyN', 'n');
  await sleep(400);
  const kol = indeks % 2, bar = Math.floor(indeks / 2);
  await click(687 + kol * 188 + 90, 78 + bar * 44 + 20);
  await sleep(3500); // chunk streaming tujuan
  await shot(nama);
}
await fastTravel(2, 'desktop-distrik-pasar-besar.png', true);
await fastTravel(10, 'desktop-distrik-dermaga-mahakam.png');
await fastTravel(4, 'desktop-distrik-gudang-logistik.png');
await fastTravel(5, 'desktop-distrik-sentra-kuliner.png');
await fastTravel(12, 'desktop-distrik-pertanian.png');
await fastTravel(15, 'desktop-distrik-gunung-utara.png');
// Render distance siklus di distrik jauh
await tap('KeyR', 'r'); await sleep(1500);
await shot('desktop-render-jauh.png');
console.log('FPS distrik jauh M11', await fpsMeasure());

// --- HP: hub, panel skin, peta, menu, joystick ---
await load(base, 390, 844, true);
console.log('FPS hp hub M11', await fpsMeasure());
await shot('hp-hub.png');
await tap('KeyV', 'v');
await shot('hp-panel-skin.png');
await tap('KeyV', 'v');
await tap('KeyN', 'n');
await shot('hp-peta-besar.png');
await tap('Escape', 'Escape');
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 739, id: 1 }] });
await sleep(200);
await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 105, y: 685, id: 1 }] });
await sleep(1000);
await shot('hp-joystick.png');
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(600);

console.log('localStorage:', await ev('JSON.stringify(Object.fromEntries(Object.entries(localStorage)))'));
console.log('SELESAI M11');
await close();
process.exit(0);
