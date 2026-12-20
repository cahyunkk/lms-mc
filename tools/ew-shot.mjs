// Harness screenshot/FPS headless Entrepreneur World via CDP (tanpa dependensi).
// Pakai: node tools/ew-shot.mjs <dir-static-game> <dir-output> [label]
// Browser: CHROME_PATH (opsional) > Chrome/Edge Windows > chromium Linux.
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir, label = ''] = process.argv.slice(2);
const { send, ev, shot, keyDown, keyUp, hold, tap, click, drag, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8907,
  devtoolsPort: 9333,
  windowSize: '1280,720',
});
async function key(code, keyName, ms) {
  await keyDown(code, keyName);
  await sleep(ms);
  await keyUp(code, keyName);
}
// ew-shot asli mengklik tengah canvas setelah muat agar fokus/pointer-lock aktif.
async function loadFocused(url, w, h, mobile = false) {
  await load(url, w, h, mobile, 4500);
  await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: w / 2, y: h / 2, button: 'left', clickCount: 1 });
  await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: w / 2, y: h / 2, button: 'left' });
  await sleep(600);
}
// Desktop hub
await loadFocused(base, 1280, 720);
console.log('FPS desktop hub', label, await fpsMeasure());
await shot('desktop-hub.png');
// Pasar: jalan ke selatan (lapak pasar) lalu putar kamera menghadap plaza
await key('ShiftLeft', 'Shift', 10);
await send('Input.dispatchKeyEvent', { type: 'keyDown', code: 'ShiftLeft', key: 'Shift' });
await key('KeyS', 's', 2000);
await send('Input.dispatchKeyEvent', { type: 'keyUp', code: 'ShiftLeft', key: 'Shift' });
await drag(640, 360, 150, 300);
await shot('desktop-pasar.png');
// Sungai/bukit: kembali muat, jalan selatan jauh ke jembatan, kamera naik
await loadFocused(base, 1280, 720);
await send('Input.dispatchKeyEvent', { type: 'keyDown', code: 'ShiftLeft', key: 'Shift' });
await key('KeyS', 's', 9000);
await send('Input.dispatchKeyEvent', { type: 'keyUp', code: 'ShiftLeft', key: 'Shift' });
await drag(900, 360, 380, 300);
await send('Input.dispatchKeyEvent', { type: 'keyDown', code: 'ShiftLeft', key: 'Shift' });
await key('KeyW', 'w', 5000);
await send('Input.dispatchKeyEvent', { type: 'keyUp', code: 'ShiftLeft', key: 'Shift' });
await shot('desktop-sungai-bukit.png');
// NPC dekat (spawn misi ide usaha dekat Bu Sari)
await loadFocused(base + '?misi=modal-awal', 1280, 720);
await key('KeyA', 'a', 400);
await shot('desktop-npc-dekat.png');
// Menu
await tap('Escape', 'Escape');
await shot('desktop-menu.png');
// Panel usaha (tombol B) sebagai cek regresi visual
await tap('Escape', 'Escape');
await tap('KeyB', 'b');
await shot('desktop-panel-usaha.png');
// HP hub + menu
await loadFocused(base, 390, 844, true);
console.log('FPS hp hub', label, await fpsMeasure());
await shot('hp-hub.png');
await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: 275, y: 610, button: 'left', clickCount: 1 });
await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 275, y: 610, button: 'left' });
await sleep(600);
await shot('hp-menu.png');
console.log('selesai');
await close();
