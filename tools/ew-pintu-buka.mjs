// Bukti visual v0.13.0: pintu bangunan benar-benar bisa dibuka dan
// ditutup dengan F.
//
// Harness ini memakai TITIK_SPAWN sementara di depan fasad Galeri
// Bisnis (bukaan pintu x=11..12, fasad z=9), lalu:
//   01 tertutup  -> prompt "Buka pintu"
//   02 F         -> pintu terbuka (bebas masuk)
//   03 F         -> pintu tertutup lagi (bukti toggle dua arah)
//   04 F, F      -> buka lalu masuk ruangan
//
// Pakai: node tools/ew-pintu-buka.mjs <dir-static-game> <dir-output>
import { launch, sleep } from './ew-cdp.mjs';

const [staticDir, outDir] = process.argv.slice(2);
const { shot, tap, drag, keyDown, keyUp, load, base, close } = await launch({
  staticDir,
  outDir,
  httpPort: 8927,
  devtoolsPort: 9347,
  windowSize: '1280,720',
});

await load(base, 1280, 720);
await sleep(2500);

// Orang pertama: panel pintu memenuhi frame tanpa terhalang avatar.
await tap('KeyC', 'c');
await sleep(1800);
// Angkat pandangan sedikit supaya pintu terbaca bersama fasad & kusen,
// bukan panel gelap yang menutup seluruh layar.
await drag(0, 95);
await sleep(900);
// Angkat pandangan supaya kepala pintu + interior terlihat, bukan
// hanya daun pintu yang menutup seluruh layar.
await drag(0, 130);
await sleep(900);

await shot('pintu-01-tertutup.png');
await tap('KeyF', 'f');
await sleep(1000);
await shot('pintu-02-terbuka.png');
await tap('KeyF', 'f');
await sleep(1000);
await shot('pintu-03-tertutup-lagi.png');
await tap('KeyF', 'f');
await sleep(1000);
await shot('pintu-04-terbuka-siap-masuk.png');
// Jalan masuk lewat pintu yang sudah terbuka.
await keyDown('KeyW', 'w');
await sleep(700);
await keyUp('KeyW', 'w');
await sleep(2200);
await shot('pintu-05-di-dalam-ruangan.png');

console.log('SELESAI BUKTI PINTU');
await close();
process.exit(0);
