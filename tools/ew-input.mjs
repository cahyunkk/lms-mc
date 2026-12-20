// Uji input nyata controller M9 via CDP: pointer lock, diagonal,
// sprint, lompat, interaksi, panel kontrol, multi-touch HP.
// Pakai: node tools/ew-input.mjs <dir-static-game> <dir-output>
// Browser: CHROME_PATH (opsional) > Chrome/Edge Windows > chromium Linux.
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, ev, shot, keyDown, keyUp, hold, tap, click, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8909,
  devtoolsPort: 9335,
  windowSize: '1280,720',
  settleMs: 6500,
});
async function loadRoot(w, h, mobile = false) {
  await load(base.replace(/index\.html$/, ''), w, h, mobile);
}

// --- Desktop ---
await loadRoot(1280, 720);
await shot('input-desktop-awal.png');
// Klik dunia -> pointer lock?
await click(640, 300);
console.log('pointerLock setelah klik dunia:', await ev('!!document.pointerLockElement'));
// Gerak mouse saat terkunci (CDP mouseMoved memberi movementX?)
for (let i = 1; i <= 12; i++) {
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 640 + i * 30, y: 300 - i * 4 });
  await sleep(60);
}
await sleep(500);
await shot('input-desktop-mouse-look.png');
console.log('pointerLock masih:', await ev('!!document.pointerLockElement'));
// Esc melepas lock (browser), bukan membuka menu
await tap('Escape', 'Escape');
console.log('pointerLock setelah Esc:', await ev('!!document.pointerLockElement'));
await shot('input-desktop-setelah-esc.png');
// Esc membuka menu (lock ditolak headless): tutup via LANJUT MAIN
await click(640, 104);
// Diagonal W+D
await keyDown('KeyW', 'w'); await keyDown('KeyD', 'd'); await sleep(1800);
await keyUp('KeyW', 'w'); await keyUp('KeyD', 'd'); await sleep(600);
await shot('input-desktop-diagonal.png');
// Sprint Shift+W
await keyDown('ShiftLeft', 'Shift'); await keyDown('KeyW', 'w'); await sleep(1500);
await shot('input-desktop-sprint.png');
await keyUp('KeyW', 'w'); await keyUp('ShiftLeft', 'Shift'); await sleep(500);
// Lompat tahan Space
await keyDown('Space', ' '); await sleep(420);
await shot('input-desktop-lompat.png');
await keyUp('Space', ' '); await sleep(900);
// Menu P -> KONTROL
await tap('KeyP', 'p');
await shot('input-desktop-menu12.png');
await click(640, 444); // baris KONTROL & SENSITIVITAS
await shot('input-desktop-panel-kontrol.png');
// Naikkan sensitivitas mouse (klik kanan baris 0: y=84+20)
await click(820, 104);
await shot('input-desktop-kontrol-sens-naik.png');
console.log('localStorage:', await ev('JSON.stringify(Object.fromEntries(Object.entries(localStorage)))'));
// Kembali (baris 8) lalu LANJUT (baris 0)
await click(640, 84 + 8 * 48.5 + 20);
await click(640, 104);
await shot('input-desktop-lanjut.png');
// Panel usaha B buka/tutup
await tap('KeyB', 'b');
await shot('input-desktop-panel-usaha.png');
await tap('KeyB', 'b');

// --- HP multi-touch ---
await loadRoot(390, 844, true);
await shot('input-hp-awal.png');
// Jari 1 joystick naik, jari 2 LOMPAT bersamaan
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 739, id: 1 }] });
await sleep(200);
await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 105, y: 685, id: 1 }] });
await sleep(900);
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 685, id: 1 }, { x: 105, y: 651, id: 2 }] });
await sleep(450);
await shot('input-hp-multitouch-lompat.png');
// Interaksi NPC (prompt tampil) via F
await tap('KeyF', 'f');
await shot('input-hp-dialog-npc.png');
await tap('KeyF', 'f');
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(800);
await shot('input-hp-setelah-multitouch.png');
// Kamera drag kanan sambil joystick: jari1 joystick, jari2 geser kanan
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 739, id: 1 }] });
await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 105, y: 690, id: 1 }] });
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 105, y: 690, id: 1 }, { x: 300, y: 380, id: 2 }] });
for (let i = 1; i <= 6; i++) {
  await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: 105, y: 690, id: 1 }, { x: 300 - i * 18, y: 380, id: 2 }] });
  await sleep(90);
}
await sleep(400);
await shot('input-hp-joystick-kamera.png');
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(600);
console.log('canvas:', await ev('(()=>{const c=document.querySelector("#glcanvas");const r=c.getBoundingClientRect();return JSON.stringify({w:c.width,h:c.height,cw:c.clientWidth,ch:c.clientHeight,left:r.left,top:r.top,rw:r.width,rh:r.height,iw:innerWidth,ih:innerHeight})})()'));
// Menu HP: tombol MENU kolom kanan (kolom_x=160, separuh=106; y menu=844-254=590..632)
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 265, y: 611, id: 1 }] });
await sleep(700);
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(700);
await shot('input-hp-menu.png');

console.log('SELESAI');
await close();
process.exit(0);
