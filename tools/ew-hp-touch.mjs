// Uji sentuh ala Pixel 6 (412x915 dp @ dpr 2.625, portrait & landscape).
// Fokus: joystick, tombol layar (PETA/AVATAR/USAHA/INTERAKSI/LOMPAT),
// dan menu — semuanya lewat event sentuh, bukan keyboard.
//
// Koordinat tombol diambil dari posisi nyata canvas (lihat
// uji-visual-opsi-b/touch/touch-01-portrait.png), bukan tebakan.
//
// Pakai: node tools/ew-hp-touch.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, ev, shot, load, fpsMeasure, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8916,
  devtoolsPort: 9342,
  windowSize: '1000,1000',
});

const W = 412, H = 915;

async function touch(x, y, jeda = 900) {
  await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y, id: 1 }] });
  await sleep(160);
  await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await sleep(jeda);
}
async function dragHold(x0, y0, x1, y1, holdMs) {
  await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: x0, y: y0, id: 1 }] });
  const langkah = 10;
  for (let i = 1; i <= langkah; i++) {
    await send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: x0 + ((x1 - x0) * i) / langkah, y: y0 + ((y1 - y0) * i) / langkah, id: 1 }],
    });
    await sleep(40);
  }
  await sleep(holdMs);
  await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await sleep(600);
}
async function duaJari(x0, y0, x1, y1) {
  await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: x0, y: y0, id: 1 }] });
  await sleep(90);
  await send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x: x0, y: y0, id: 1 }, { x: x1, y: y1, id: 2 }],
  });
  for (let i = 1; i <= 6; i++) {
    await send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [
        { x: x0 - i * 5, y: y0 + i * 8, id: 1 },
        { x: x1, y: y1, id: 2 },
      ],
    });
    await sleep(60);
  }
  await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await sleep(700);
}
const status = () => ev('String(window.__ewStatus || "-")');

// Tombol X tiap panel: Rect::new(x + w - 52.0, y + 8.0, 42.0, 36.0),
// dengan x/y dari layout_* di main.rs. Dipakai untuk menutup panel
// lewat sentuhan (bukan tombol keyboard).
function tutupPanel(lb, tg, jenis) {
  const uk = { usaha: [600, 580], avatar: [780, 660], peta: [860, 680], menu: [640, 700] }[jenis];
  const w = Math.min(lb - 16, uk[0]);
  const h = Math.min(tg - 16, uk[1]);
  const x = (lb - w) / 2;
  const y = (tg - h) / 2;
  return [Math.round(x + w - 52 + 21), Math.round(y + 8 + 18)];
}

// Layout tombol dihitung dengan rumus yang sama seperti
// crates/game/src/main.rs (mode_sentuh, skala_tombol = 1, joystick kiri),
// lalu koordinat titik tengahnya dipakai untuk tap.
function layout(lb, tg) {
  const kolomW = Math.min(Math.max(lb * 0.34, 148), 218);
  const kolomX = lb - kolomW - 12;
  const interaksi = { x: kolomX, y: tg - 12 - 54, w: kolomW, h: 54 };
  const usaha = { x: kolomX, y: interaksi.y - 6 - 42, w: kolomW, h: 42 };
  const avatar = { x: kolomX, y: usaha.y - 6 - 42, w: kolomW, h: 42 };
  const suara = { x: kolomX, y: avatar.y - 6 - 38, w: 71, h: 38 };
  const menu = { x: kolomX, y: suara.y - 6 - 42, w: 71, h: 42 };
  const peta = { x: kolomX, y: menu.y - 6 - 42, w: kolomW, h: 42 };
  const lompat = { x: Math.min(Math.max(105 - 66, 12), lb - 144), y: tg - 218, w: 132, h: 50 };
  const tengah = r => [Math.round(r.x + r.w / 2), Math.round(r.y + r.h / 2)];
  return {
    joystick: [105, Math.round(tg - 105)],
    peta: tengah(peta),
    avatar: tengah(avatar),
    usaha: tengah(usaha),
    interaksi: tengah(interaksi),
    lompat: tengah(lompat),
  };
}
const P = layout(W, H);
const L = layout(H, W);
console.log('LAYOUT_PORTRAIT', JSON.stringify(P));
console.log('LAYOUT_LANDSCAPE', JSON.stringify(L));

// --- Portrait ---
await load(base, Math.round(W * 2.625), Math.round(H * 2.625), true, 11000);
await send('Emulation.setDeviceMetricsOverride', {
  width: W, height: H, deviceScaleFactor: 2.625, mobile: true,
  screenOrientation: { type: 'portraitPrimary', angle: 0 },
});
await sleep(1200);
console.log('VIEWPORT', await ev('innerWidth + "x" + innerHeight + " dpr=" + devicePixelRatio'));
console.log('FPS hp touch', await fpsMeasure());
await shot('touch-01-portrait.png');

await dragHold(P.joystick[0], P.joystick[1], P.joystick[0] - 60, P.joystick[1] - 5, 1600);
await shot('touch-02-joystick-kiri.png');

await dragHold(P.joystick[0], P.joystick[1], P.joystick[0], P.joystick[1] - 70, 2200);
await shot('touch-03-maju.png');

// PETA: panel peta terbuka, lalu ditutup lewat tombol X panel.
await touch(P.peta[0], P.peta[1], 1400);
await shot('touch-04-peta.png');
console.log('status peta:', await status());
const xPeta = tutupPanel(W, H, 'peta');
await touch(xPeta[0], xPeta[1], 1200);

// AVATAR: panel ganti warna/aksesori.
await touch(P.avatar[0], P.avatar[1], 1400);
await shot('touch-05-avatar.png');
console.log('status avatar:', await status());
const xAvatar = tutupPanel(W, H, 'avatar');
await touch(xAvatar[0], xAvatar[1], 1200);

// USAHA: panel bisnis.
await touch(P.usaha[0], P.usaha[1], 1400);
await shot('touch-06-usaha.png');
console.log('status usaha:', await status());
const xUsaha = tutupPanel(W, H, 'usaha');
await touch(xUsaha[0], xUsaha[1], 1200);

// INTERAKSI lewat tombol layar (setara F).
await touch(P.interaksi[0], P.interaksi[1], 1200);
await shot('touch-07-interaksi.png');
console.log('status interaksi:', await status());

// LOMPAT + joystick maju sekaligus (dua jari).
await duaJari(P.joystick[0], P.joystick[1], P.lompat[0], P.lompat[1]);
await shot('touch-08-lompat-jalan.png');

// --- Landscape ---
await send('Emulation.setDeviceMetricsOverride', {
  width: H, height: W, deviceScaleFactor: 2.625, mobile: true,
  screenOrientation: { type: 'landscapePrimary', angle: 90 },
});
await sleep(1500);
console.log('VIEWPORT_LANDSCAPE', await ev('innerWidth + "x" + innerHeight'));
await shot('touch-09-landscape.png');
await dragHold(L.joystick[0], L.joystick[1], L.joystick[0], L.joystick[1] - 60, 2000);
await shot('touch-10-landscape-jalan.png');

await close();
console.log('SELESAI TOUCH');
process.exit(0);
