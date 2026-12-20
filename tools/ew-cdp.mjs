// ew-cdp.mjs — util bersama harness CDP (Windows + Linux, tanpa dependensi).
//
// Sebelumnya setiap tools/ew-*.mjs men-spawn path Chromium Linux hardcoded
// (`$HOME/.cache/ms-playwright/.../chrome-headless-shell`), sehingga tidak
// jalan di Windows. Modul ini men-detect Chrome/Edge di Windows, tetap
// mendukung chrome-headless-shell Linux sebagai fallback, memakai
// user-data-dir sementara (tidak bentrok dengan Chrome yang sedang buka),
// dan membunuh seluruh pohon proses saat selesai.
//
// Override manual: set CHROME_PATH ke binary Chrome/Chromium/Edge.

import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { extname, join, normalize, sep } from 'node:path';
import { homedir, platform, tmpdir } from 'node:os';
import { mkdtemp } from 'node:fs/promises';
import { rm } from 'node:fs/promises';

export const sleep = ms => new Promise(r => setTimeout(r, ms));

const IS_WIN = platform() === 'win32';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.mjs': 'text/javascript',
  '.wasm': 'application/wasm',
  '.css': 'text/css',
  '.json': 'application/json',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
};

/** Cari binary browser: CHROME_PATH > Chrome/Edge Windows > chromium Linux. */
export function findBrowser() {
  const override = process.env.CHROME_PATH || process.env.EW_CHROME;
  if (override) {
    if (!existsSync(override)) throw new Error(`CHROME_PATH tidak ada: ${override}`);
    return override;
  }

  const candidates = [];
  if (IS_WIN) {
    const pf = process.env.PROGRAMFILES || 'C:\\Program Files';
    const pf86 = process.env['PROGRAMFILES(X86)'] || 'C:\\Program Files (x86)';
    const local = process.env.LOCALAPPDATA || '';
    candidates.push(
      join(pf, 'Google', 'Chrome', 'Application', 'chrome.exe'),
      join(pf86, 'Google', 'Chrome', 'Application', 'chrome.exe'),
      join(local, 'Google', 'Chrome', 'Application', 'chrome.exe'),
      join(pf86, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
      join(pf, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
    );
  } else {
    const home = process.env.HOME || homedir();
    candidates.push(
      join(home, '.cache/ms-playwright/chromium_headless_shell-1260/chrome-headless-shell-linux64/chrome-headless-shell'),
      '/usr/bin/google-chrome',
      '/usr/bin/chromium',
      '/usr/bin/chromium-browser',
    );
  }
  for (const c of candidates) if (existsSync(c)) return c;
  throw new Error(
    'Browser headless tidak ditemukan. Set CHROME_PATH ke chrome.exe/chromium.\nDicoba:\n  ' +
      candidates.join('\n  '),
  );
}

// chrome-headless-shell tidak butuh --headless; Chrome baru butuh --headless=new.
function headlessArgs(binary) {
  return IS_WIN || !binary.includes('chrome-headless-shell') ? ['--headless=new'] : [];
}

/** Server statis kecil untuk static/game. */
export async function startStaticServer({ staticDir, port }) {
  const server = createServer(async (req, res) => {
    let path = decodeURIComponent(req.url.split('?')[0]);
    if (path === '/') path = '/index.html';
    // Cegah path traversal dan normalisasi separator Windows.
    const abs = normalize(join(staticDir, path.split('/').join(sep)));
    if (!abs.startsWith(normalize(staticDir))) {
      res.writeHead(403);
      res.end('forbidden');
      return;
    }
    try {
      const data = await readFile(abs);
      res.writeHead(200, { 'content-type': MIME[extname(path)] || 'application/octet-stream' });
      res.end(data);
    } catch {
      res.writeHead(404);
      res.end('nf');
    }
  });
  await new Promise(r => server.listen(port, '127.0.0.1', r));
  return server;
}

function killTree(child) {
  if (!child || child.killed || child.exitCode !== null) return;
  if (IS_WIN) {
    spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
  } else {
    child.kill('SIGKILL');
  }
}

/** Spawn Chrome headless dengan profil sementara. */
export async function startChrome({ devtoolsPort, windowSize = '1280,720', extraArgs = [] }) {
  const binary = findBrowser();
  const profile = await mkdtemp(join(tmpdir(), 'ew-cdp-'));
  const args = [
    ...headlessArgs(binary),
    '--disable-gpu-sandbox',
    '--no-sandbox',
    '--no-first-run',
    '--no-default-browser-check',
    `--user-data-dir=${profile}`,
    // SwiftShader: WebGL tanpa GPU nyata (headless). Windows butuh --use-angle.
    '--use-gl=angle',
    '--use-angle=swiftshader',
    '--enable-unsafe-swiftshader',
    `--remote-debugging-port=${devtoolsPort}`,
    `--window-size=${windowSize}`,
    'about:blank',
    ...extraArgs,
  ];
  const child = spawn(binary, args, { stdio: 'ignore', windowsHide: true });

  let targets;
  for (let i = 0; i < 100; i++) {
    try {
      targets = await (await fetch(`http://127.0.0.1:${devtoolsPort}/json/list`)).json();
      if (targets.some(t => t.type === 'page')) break;
    } catch {
      /* belum siap */
    }
    await sleep(200);
  }
  if (!targets) {
    killTree(child);
    throw new Error(`Chrome tidak membuka devtools :${devtoolsPort} (${binary})`);
  }

  return {
    binary,
    profile,
    async stop() {
      killTree(child);
      await sleep(300);
      await rm(profile, { recursive: true, force: true }).catch(() => {});
    },
  };
}

/** Sesi CDP siap pakai: send/ev/shot/click/input/load/FPS. */
export async function connectCdp({ devtoolsPort, outDir }) {
  const targets = await (await fetch(`http://127.0.0.1:${devtoolsPort}/json/list`)).json();
  const page = targets.find(t => t.type === 'page');
  if (!page) throw new Error('Tidak ada tab CDP');

  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r, j) => {
    ws.addEventListener('open', r, { once: true });
    ws.addEventListener('error', j, { once: true });
  });

  let id = 0;
  const pending = new Map();
  ws.addEventListener('message', e => {
    const m = JSON.parse(e.data);
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m.result);
      pending.delete(m.id);
    }
  });
  const send = (method, params = {}) =>
    new Promise(r => {
      const i = ++id;
      pending.set(i, r);
      ws.send(JSON.stringify({ id: i, method, params }));
    });

  await send('Page.enable');
  await send('Runtime.enable');

  const ev = async expr =>
    (await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true }))?.result?.value;

  async function shot(name) {
    const r = await send('Page.captureScreenshot', { format: 'png' });
    await writeFile(join(outDir, name), Buffer.from(r.data, 'base64'));
    console.log('shot', name);
  }

  const keyDown = (code, keyName) =>
    send('Input.dispatchKeyEvent', {
      type: 'keyDown',
      code,
      key: keyName,
      windowsVirtualKeyCode: keyName.length === 1 ? keyName.toUpperCase().charCodeAt(0) : 0,
    });
  const keyUp = (code, keyName) => send('Input.dispatchKeyEvent', { type: 'keyUp', code, key: keyName });

  async function hold(code, keyName, ms) {
    await keyDown(code, keyName);
    await sleep(ms);
    await keyUp(code, keyName);
    await sleep(350);
  }
  async function tap(code, keyName) {
    await hold(code, keyName, 150);
  }
  async function click(x, y) {
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await sleep(120);
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left' });
    await sleep(500);
  }
  async function drag(x0, y0, x1, y1, steps = 10) {
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: x0, y: y0, button: 'left', clickCount: 1 });
    for (let i = 1; i <= steps; i++)
      await send('Input.dispatchMouseEvent', {
        type: 'mouseMoved',
        x: x0 + ((x1 - x0) * i) / steps,
        y: y0 + ((y1 - y0) * i) / steps,
        button: 'left',
      });
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: x1, y: y1, button: 'left' });
    await sleep(300);
  }
  async function load(url, w, h, mobile = false, settleMs = 9000) {
    await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile });
    await send('Emulation.setTouchEmulationEnabled', { enabled: mobile, maxTouchPoints: 5 });
    const t0 = Date.now();
    await send('Page.navigate', { url });
    await sleep(settleMs);
    console.log('muat+generasi:', Date.now() - t0, 'ms');
  }
  async function fpsMeasure(ms = 3000) {
    return await ev(
      `new Promise(res=>{let n=0;const t0=performance.now();const f=()=>{n++;if(performance.now()-t0<${ms})requestAnimationFrame(f);else res(Math.round(n/((performance.now()-t0)/1000)*10)/10)};requestAnimationFrame(f)})`,
    );
  }
  function close() {
    ws.close();
  }

  return { send, ev, shot, keyDown, keyUp, hold, tap, click, drag, load, fpsMeasure, close };
}

/**
 * Satu panggilan untuk seluruh harness: static server + Chrome + CDP.
 * close() membersihkan semuanya termasuk profil sementara.
 */
export async function launch({ staticDir, outDir, httpPort, devtoolsPort, windowSize, settleMs }) {
  if (!staticDir || !outDir) throw new Error('Pakai: node tools/ew-*.mjs <dir-static-game> <dir-output>');
  await mkdir(outDir, { recursive: true });
  const server = await startStaticServer({ staticDir, port: httpPort });
  const browser = await startChrome({ devtoolsPort, windowSize });
  const cdp = await connectCdp({ devtoolsPort, outDir });
  const base = `http://127.0.0.1:${httpPort}/index.html`;
  if (settleMs) {
    const loadOriginal = cdp.load;
    cdp.load = (url, w, h, mobile = false) => loadOriginal(url, w, h, mobile, settleMs);
  }
  return {
    ...cdp,
    base,
    server,
    browser,
    async close() {
      cdp.close?.();
      await browser.stop();
      await new Promise(r => server.close(r));
    },
  };
}
