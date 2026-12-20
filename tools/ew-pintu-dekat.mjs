// Bukti visual v0.13.0: pintu terlihat dari luar pada jarak dekat.
// Memakai TITIK_SPAWN sementara (11.5, 0, 12.6) di depan fasad
// Galeri Bisnis (fasad z=9, bukaan pintu x=11..12, tinggi 3).
//
// Mode orang pertama dipilih supaya panel pintu memenuhi frame tanpa
// terhalang badan avatar. NPC plaza berjalan menjauh; harness memberi
// jeda sebelum menembak supaya kerumunan tidak menutup pintu.
//
// Pakai: node tools/ew-pintu-dekat.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, shot, tap, drag, load, base, close } = await launch({
    staticDir,
    outDir,
    httpPort: 8923,
    devtoolsPort: 9343,
    windowSize: '1280,720',
});

/** Drag mouse kanan: dy positif mengangkat pandangan. */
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
    await sleep(700);
}

await load(base, 1280, 720);
await sleep(2600);

// Orang pertama: pintu 3,6 blok di depan mata.
await tap('KeyC', 'c');
await sleep(1500);

// Beri waktu NPC melangkah pergi dari garis pandang.
await sleep(4000);
await shot('dekat-01-orang-pertama.png');

// Angkat pandangan supaya daun 3 blok + ambang pintu utuh terlihat.
await lihat(0, 120);
await shot('dekat-02-pandangan-naik.png');

// Geser pandangan ke kiri sedikit: sudut miring memperlihatkan panel.
await lihat(-200, 0);
await shot('dekat-03-sudut-miring.png');

// Turunkan kembali + tengok kanan untuk kusen sisi lain.
await lihat(360, -70);
await shot('dekat-04-sisi-lain.png');

console.log('SELESAI BUKTI DEKAT');
await close();
process.exit(0);
