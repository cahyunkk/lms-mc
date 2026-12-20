// Uji HUD mobile ringkas + joystick sentuh (CDP, tanpa dependensi).
// Pakai: node tools/ew-hud-mobile.mjs <dir-static-game> <dir-output> [label]
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir, label = 'sesudah'] = process.argv.slice(2);
const { send, ev, shot, load, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8921,
  devtoolsPort: 9347,
  windowSize: '1000,600',
});

const hud = () => ev('JSON.stringify(window.__ewHud || null)');
async function touchTap(x, y, jeda = 900) {
  await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y, id: 1 }] });
  await sleep(150);
  await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await sleep(jeda);
}
async function setViewport(w, h, dsf) {
  await send('Emulation.setDeviceMetricsOverride', {
    width: w, height: h, deviceScaleFactor: dsf, mobile: true,
    screenOrientation: { type: 'landscapePrimary', angle: 90 },
  });
  await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
}

// --- 800x360 CSS (HP landscape umum) ---
await load(base, 800, 360, true, 9000);
await setViewport(800, 360, 1);
await sleep(800);
console.log('VIEWPORT', await ev('innerWidth + "x" + innerHeight + " dpr=" + devicePixelRatio'));
console.log('HUD_AWAL', await hud());
await shot(`${label}-800x360.png`);

// Drag joystick ke atas dan tahan: knob harus mengikuti, pemain bergerak.
const sebelum = await hud();
await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: 58, y: 302, id: 1 }] });
for (let i = 1; i <= 8; i++) {
  await send('Input.dispatchTouchEvent', {
    type: 'touchMove',
    touchPoints: [{ x: 58, y: 302 - i * 6, id: 1 }],
  });
  await sleep(60);
}
await sleep(1800);
console.log('HUD_JOYSTICK_TAHAN', await hud(), 'sebelum=', sebelum);
await shot(`${label}-joystick-drag.png`);
// Jari kedua: drag kamera kanan + ketuk LOMPAT sambil joystick ditahan.
await send('Input.dispatchTouchEvent', {
  type: 'touchStart',
  touchPoints: [{ x: 58, y: 254, id: 1 }, { x: 520, y: 170, id: 2 }],
});
for (let i = 1; i <= 6; i++) {
  await send('Input.dispatchTouchEvent', {
    type: 'touchMove',
    touchPoints: [{ x: 58, y: 254, id: 1 }, { x: 520 + i * 14, y: 170, id: 2 }],
  });
  await sleep(60);
}
await send('Input.dispatchTouchEvent', {
  type: 'touchStart',
  touchPoints: [{ x: 58, y: 254, id: 1 }, { x: 604, y: 170, id: 2 }, { x: 684, y: 324, id: 3 }],
});
await sleep(500);
console.log('HUD_MULTITOUCH_LOMPAT', await hud());
await shot(`${label}-multitouch-lompat-kamera.png`);
await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
await sleep(700);

// INTERAKSI lalu MENU (USAHA/AVATAR sekarang di dalam MENU).
await touchTap(756, 324, 1000);
console.log('HUD_SETELAH_INTERAKSI', await hud());
await shot(`${label}-interaksi.png`);
await touchTap(765, 102, 1000);
console.log('HUD_MENU', await hud());
await shot(`${label}-menu.png`);
// Tombol USAHA di menu (indeks 12, layout_menu 800x360 dua kolom).
await touchTap(244, 265, 1000);
console.log('HUD_MENU_USAHA', await hud());
await shot(`${label}-menu-usaha.png`);

// --- Screenshot fisik mirip Samsung: 800x360 CSS @ DPR 2,56 ---
await load(base, 800, 360, true, 9000);
await setViewport(800, 360, 2.56);
await sleep(900);
console.log('VIEWPORT_FISIK', await ev('innerWidth + "x" + innerHeight + " dpr=" + devicePixelRatio'));
await shot(`${label}-fisik-2048.png`);

// --- Viewport logis besar 2048x945 ---
await load(base, 2048, 945, true, 9000);
await setViewport(2048, 945, 1);
await sleep(800);
console.log('VIEWPORT_BESAR', await ev('innerWidth + "x" + innerHeight'));
await shot(`${label}-2048x945.png`);

await close();
console.log('SELESAI HUD MOBILE');
process.exit(0);
