// Bukti visual v0.13.0: close-up blok rumput (atas + sisi) dan pejalan
// ambient di sekitar spawn, untuk memverifikasi bug "rumput ngebug" dan
// "NPC terbang".
//
// Pakai: node tools/ew-rumput.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, shot, tap, load, base, close } = await launch({
    staticDir,
    outDir,
    httpPort: 8925,
    devtoolsPort: 9345,
    windowSize: '1280,720',
});

/** Drag mouse kanan: dx/dy memutar pandangan. */
async function lihat(dx, dy) {
    const x0 = 640;
    const y0 = 400;
    await send('Input.dispatchMouseEvent', {
        type: 'mousePressed',
        x: x0,
        y: y0,
        button: 'right',
        buttons: 2,
        clickCount: 1,
    });
    for (let i = 1; i <= 8; i++) {
        await send('Input.dispatchMouseEvent', {
            type: 'mouseMoved',
            x: x0 + (dx * i) / 8,
            y: y0 + (dy * i) / 8,
            button: 'right',
            buttons: 2,
        });
        await sleep(60);
    }
    await send('Input.dispatchMouseEvent', {
        type: 'mouseReleased',
        x: x0 + dx,
        y: y0 + dy,
        button: 'right',
        buttons: 0,
    });
    await sleep(600);
}

await load(base, 1280, 720);
await sleep(2600);

// Orang pertama supaya blok rumput memenuhi frame tanpa badan avatar.
await tap('KeyC', 'c');
await sleep(1500);
await shot('rumput-01-spawn.png');

// Tengok ke bawah: permukaan rumput (tile atas) terlihat jelas.
await lihat(0, 180);
await shot('rumput-02-bawah.png');

// Berjalan ke depan sedikit agar sisi blok (tepi trotoar/undakan) masuk.
await tap('KeyW', 'w');
await sleep(900);
await lihat(0, -40);
await shot('rumput-03-sisi.png');

// Pandangan mendatar lagi untuk melihat pejalan ambient (NPC terbang).
await lihat(0, -120);
await sleep(1200);
await shot('rumput-04-npc.png');
await sleep(1500);
await shot('rumput-05-npc-lagi.png');

console.log('SELESAI RUMBUT+NPc');
await close();
process.exit(0);
