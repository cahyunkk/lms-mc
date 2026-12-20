// Close-up bersudut blok rumput (Taman Kota). Spawn dipasang sementara
// di voxel.rs; harness ini hanya memutar pandangan ke bawah-miring agar
// sisi vertikal blok rumput (transisi hijau->tanah) masuk frame.
//
// Pakai: node tools/ew-rumput-sudut.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { send, shot, tap, load, base, close } = await launch({
    staticDir,
    outDir,
    httpPort: 8927,
    devtoolsPort: 9347,
    windowSize: '1280,720',
});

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
await tap('KeyC', 'c');
await sleep(1200);

// Berjalan menuju tepi undakan (sungai kecil/kanal taman).
await tap('KeyW', 'w');
await sleep(1600);
await lihat(-140, 70);
await shot('sudut-01-undakan.png');
await lihat(-160, 0);
await shot('sudut-02-undakan-lagi.png');

// Mundur + lihat tepi taman yang lebih tinggi (dinding batu).
await tap('KeyS', 's');
await sleep(900);
await lihat(300, -50);
await shot('sudut-03-tepi-taman.png');

console.log('SELESAI SUDUT RUMBUT');
await close();
process.exit(0);
