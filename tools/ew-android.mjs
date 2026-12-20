// Uji APK di emulator Android sungguhan (bukan webview desktop):
// AVD dibuat, APK dipasang, game dijalankan, lalu checkpoint diambil
// lewat adb (screenshot + tap koordinat). Tanpa ketergantungan npm.
//
// Pakai: node tools/ew-android.mjs <apk> <dir-output>
import { execFileSync, spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { homedir } from 'node:os';

const [apk, outDir] = process.argv.slice(2);
const SDK = process.env.ANDROID_SDK_ROOT || join(homedir(), 'tools', 'android-sdk');
const ADB = join(SDK, 'platform-tools', process.platform === 'win32' ? 'adb.exe' : 'adb');
const EMU = join(SDK, 'emulator', process.platform === 'win32' ? 'emulator.exe' : 'emulator');
const AVD = 'ew_uji';
const PKG = 'id.mulaiusaha.entrepreneurworld';

const sleep = ms => new Promise(r => setTimeout(r, ms));

function sh(cmd, args, opts = {}) {
  return execFileSync(cmd, args, { encoding: 'utf8', stdio: 'pipe', ...opts }).trim();
}
function adb(...args) {
  return sh(ADB, args);
}
async function shot(name) {
  const buf = execFileSync(ADB, ['exec-out', 'screencap', '-p'], { maxBuffer: 64 * 1024 * 1024 });
  const path = join(outDir, name);
  await writeFile(path, buf);
  console.log('shot', name, buf.length, 'bytes');
}
function tap(x, y) {
  adb('shell', 'input', 'tap', String(x), String(y));
}
function swipe(x0, y0, x1, y1, ms = 300) {
  adb('shell', 'input', 'swipe', String(x0), String(y0), String(x1), String(y1), String(ms));
}
async function waitBoot(timeoutMs = 300000) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    try {
      if (adb('shell', 'getprop', 'sys.boot_completed').trim() === '1') return Date.now() - t0;
    } catch {}
    await sleep(3000);
  }
  throw new Error('emulator tidak selesai boot');
}

await mkdir(outDir, { recursive: true });

console.log('SDK', SDK);
console.log('ADB versi', adb('version').split('\n')[0]);

// 1) Pastikan AVD ada.
let avds = '';
try {
  avds = sh(EMU, ['-list-avds']);
} catch (e) {
  console.log('list-avds gagal', e.message);
}
if (!avds.split(/\r?\n/).includes(AVD)) {
  console.log('membuat AVD', AVD);
  console.log(
    sh(join(SDK, 'cmdline-tools', 'latest', 'bin', process.platform === 'win32' ? 'avdmanager.bat' : 'avdmanager'), [
      'create', 'avd', '-n', AVD, '-k', 'system-images;android-35;google_apis;x86_64',
      '-d', 'pixel_6', '--force',
    ], { input: 'no\n' }),
  );
}

// 2) Nyalakan emulator.
adb('start-server');
const child = spawn(EMU, [
  '-avd', AVD,
  '-no-snapshot',
  '-no-boot-anim',
  '-gpu', 'swiftshader_indirect',
  '-memory', '2048',
  '-port', '5556',
], { stdio: 'ignore', detached: true, windowsHide: true });
child.unref();

const boot = await waitBoot();
console.log('BOOT_MS', boot);
adb('wait-for-device');
console.log('DEVICE', adb('shell', 'getprop', 'ro.product.model'));

// 3) Pasang APK.
console.log(adb('install', '-r', '-g', apk));

// 4) Jalankan dan tunggu wasm siap.
adb('shell', 'am', 'force-stop', PKG);
adb('shell', 'am', 'start', '-n', `${PKG}/.MainActivity`);
await sleep(20000);
console.log('WINDOW', adb('shell', 'dumpsys', 'window', 'windows').split('\n').filter(l => l.includes('mCurrentFocus')).join(' | '));
await shot('android-01-spawn.png');

console.log('SELESAI ANDROID');
