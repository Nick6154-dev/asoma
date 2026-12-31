// Shares a screen with the real window, using Chrome or Edge as the iPad.
//
//   node tools/check_sharing.mjs target/release/asoma.exe [folder]
//
// `--cuts` checks bad networks instead: a weak one, a cut and a lost device.
//
// To check the public page, start it with `npx wrangler dev` in `relay` and add
// `--page http://localhost:8787`.
//
// Needs Node 22 or later and nothing else. Screenshots go to the folder, if
// one is given. Safari is NOT tested: only a real iPad can do that. The shared
// picture is drawn by this script, so the real screen is never captured.
//
// Do not run it as administrator: WebView2 then ignores the environment, and
// needs the registry value that `.github/workflows/ci.yml` writes.

import { execFileSync, spawn } from 'node:child_process';
import { createSocket } from 'node:dgram';
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const APP_PORT = 9333;
const SENDER_PORT = 9334;
/** The first start of WebView2 on a new machine can take over 15 seconds. */
const START_LIMIT_MS = 60000;
const BROWSERS = [
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
];

const words = process.argv.slice(2);
const flag = words.indexOf('--page');
const [, page] = flag < 0 ? [] : words.splice(flag, 2);
const cuts = words.includes('--cuts');
const [exe, pictures] = words.filter((word) => word !== '--cuts');
if (!exe) throw new Error('usage: check_sharing.mjs <asoma.exe> [folder]');

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let failures = 0;
function check(name, passed, detail = '') {
  if (!passed) failures += 1;
  console.log(`${passed ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`);
}

async function until(what, probe, limit = 15000) {
  const deadline = Date.now() + limit;
  while (Date.now() < deadline) {
    try {
      const value = await probe();
      if (value) return value;
    } catch { /* Not ready yet. */ }
    await sleep(200);
  }
  throw new Error(`timed out: ${what}`);
}

/** Minimal client of the browser's debugging protocol. */
class Tab {
  static async open(port, matches) {
    const target = await until(`a page on port ${port}`, async () => {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      return targets.find((item) => item.type === 'page' && matches(item.url));
    }, START_LIMIT_MS);
    const tab = new Tab();
    tab.waiting = new Map();
    tab.next = 1;
    tab.socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((done, failed) => {
      tab.socket.onopen = done;
      tab.socket.onerror = failed;
    });
    tab.socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      tab.waiting.get(message.id)?.(message);
      tab.waiting.delete(message.id);
    };
    return tab;
  }

  send(method, params = {}) {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params }));
    return new Promise((done) => this.waiting.set(id, done));
  }

  async run(expression) {
    const { result } = await this.send('Runtime.evaluate', {
      expression, awaitPromise: true, returnByValue: true, userGesture: true,
    });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? 'script failed');
    return result.result.value;
  }

  async picture(name) {
    if (!pictures) return;
    const { result } = await this.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(pictures, `${name}.png`), Buffer.from(result.data, 'base64'));
  }
}

/**
 * Carries the packets of both sides and loses some on the way. Each connection
 * takes two ports: the one the PC talks to and the one the device talks to.
 */
async function badNetwork() {
  let loss = 0;
  const pairs = await Promise.all(Array.from({ length: 30 }, async () => {
    const sides = [createSocket('udp4'), createSocket('udp4')];
    const from = [];
    for (const [index, side] of sides.entries()) {
      side.on('error', () => {});
      side.on('message', (data, sender) => {
        from[index] = sender;
        const other = from[1 - index];
        if (other && Math.random() * 100 >= loss) sides[1 - index].send(data, other.port, other.address);
      });
      await new Promise((done) => side.bind(0, '127.0.0.1', done));
    }
    return sides.map((side) => side.address().port);
  }));
  return { pairs, lose(percent) { loss = percent; } };
}

/** Private memory, in MB, of a process and of everything it started. */
function memory(pid) {
  const script = `
    $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,PrivatePageCount
    $ids = @(${pid}); do { $n = $ids.Count
      $ids = @($ids + ($all | Where-Object { $ids -contains $_.ParentProcessId }).ProcessId | Where-Object { $_ } | Select-Object -Unique)
    } while ($ids.Count -gt $n)
    $own = ($all | Where-Object ProcessId -eq ${pid}).PrivatePageCount
    $sum = ($all | Where-Object { $ids -contains $_.ProcessId } | Measure-Object PrivatePageCount -Sum).Sum
    "$own $sum $($ids.Count)"`;
  const [own, sum, count] = execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' })
    .trim().split(' ').map(Number);
  return `program ${(own / 2 ** 20).toFixed(1)} MB, with WebView2 ${(sum / 2 ** 20).toFixed(0)} MB in ${count} processes`;
}

function kill({ pid }) {
  // Fails if a child ends first, which is just as good.
  try { execFileSync('taskkill', ['/pid', String(pid), '/t', '/f'], { stdio: 'ignore' }); } catch { /* Gone. */ }
}

const folder = mkdtempSync(join(tmpdir(), 'asoma-sharing-'));
const program = join(folder, 'asoma.exe');
copyFileSync(resolve(exe), program);
// Portable mode: the settings of the user are not touched.
writeFileSync(join(folder, 'config.toml'), `[log]\nlevel = "debug"\n[web]\npage = "${page ?? ''}"\n`);

const started = [];
try {
  const opened = Date.now();
  const app = spawn(program, [], {
    env: {
      ...process.env,
      WEBVIEW2_USER_DATA_FOLDER: join(folder, 'webview'),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${APP_PORT} --allow-loopback-in-peer-connection`,
    },
  });
  started.push(app);
  const viewer = await Tab.open(APP_PORT, (url) => url.includes('tauri.localhost'));
  const ready = `ready after ${((Date.now() - opened) / 1000).toFixed(1)} s`;
  const status = await until('the code', () => viewer.run(`window.__TAURI__.core.invoke('status')`));
  check('the window shows a QR code', await viewer.run(`document.querySelector('#qr path').getAttribute('d').length > 500`), ready);
  await sleep(1500);
  console.log(`      idle window: ${memory(app.pid)}`);
  await viewer.run(`document.getElementById('language').click()`);
  check('the language changes', (await viewer.run(`document.querySelector('h1').textContent`)) !== '' && (await viewer.run(`document.documentElement.lang`)) !== 'unknown');
  await viewer.run(`document.getElementById('language').click()`);

  // A small screen may not have room for all of it.
  const firstSize = await viewer.run(`innerWidth + 'x' + innerHeight`);
  const { address } = status.link;
  const url = page
    ? await until('the public page', () => viewer.run('relayQr && relay.url'))
    : `https://${address}/#${status.code}`;
  check('the warning is explained only when it appears', (await viewer.run(`document.getElementById('trust').hidden`)) === Boolean(page));
  await viewer.picture(page ? 'idle-public' : 'idle');
  await viewer.run(`document.getElementById('open-help').click()`);
  check('the help opens', await viewer.run(`document.getElementById('help').offsetHeight > 0 && !document.getElementById('glass').offsetHeight`));
  await viewer.picture('help');
  await viewer.run(`document.getElementById('close-help').click()`);
  const location = await new Promise((done, failed) => {
    http.get(`http://${address}/`, (response) => done(response.headers.location)).on('error', failed);
  });
  check('plain HTTP leads to HTTPS', location === `https://${address}/`, location);

  const browser = BROWSERS.find(existsSync);
  started.push(spawn(browser, [
    '--headless=new', `--remote-debugging-port=${SENDER_PORT}`, `--user-data-dir=${join(folder, 'sender')}`,
    '--ignore-certificate-errors', '--allow-loopback-in-peer-connection', '--no-first-run', '--window-size=430,932',
    url,
  ], { stdio: 'ignore' }));
  const sender = await Tab.open(SENDER_PORT, (open) => open === url);
  const state = () => sender.run(`document.body.dataset.state`);
  const tap = () => sender.run(`document.getElementById('action').click()`);
  await until('the page', async () => (await state()) === 'ready');
  await sender.picture('device-ready');
  // Replaces the capture with a drawing the size of an iPhone screen.
  await sender.run(`navigator.mediaDevices.getDisplayMedia = async () => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 1206, height: 2622 });
    window.canvas = canvas;
    const pen = canvas.getContext('2d');
    const draw = (time) => {
      pen.fillStyle = '#cfdde8';
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.strokeStyle = '#e5344b';
      pen.lineWidth = 40;
      pen.strokeRect(20, 20, canvas.width - 40, canvas.height - 40);
      pen.fillStyle = '#0067ff';
      pen.fillRect((canvas.width - 400) * (0.5 + 0.4 * Math.sin(time / 500)), 400, 400, 400);
      requestAnimationFrame(draw);
    };
    draw(0);
    return canvas.captureStream(60);
  }; 0`);
  const live = () => viewer.run(`document.body.dataset.state === 'live' && document.getElementById('video').videoWidth > 0`);
  const frames = () => viewer.run(`document.getElementById('video').getVideoPlaybackQuality().totalVideoFrames`);

  if (!cuts) {
    if (!page) check('a wrong code is refused', (await sender.run(
      `fetch('/offer', { method: 'POST', headers: { 'x-code': 'WRONG2' }, body: 'v=0' }).then((r) => r.status)`)) === 403);
    if (page) {
      // Someone who knows the room, but not the key.
      await sender.run(`(async () => {
        const socket = new WebSocket(new URL('/room/' + link[1] + '/device', location.href.replace('http', 'ws')));
        await new Promise((done) => { socket.onopen = done; });
        socket.send(await Secret.seal(Secret.create().key, 'offer', 'v=0'));
        await new Promise((done) => setTimeout(done, 500));
        socket.close();
      })()`);
      // A connection that broke without notice still looks open.
      await viewer.run(`window.broken = relay.socket; broken.send = () => {}; relay.check()`);
      await until('another connection', () => viewer.run(`relay.socket !== broken && relayQr !== null`));
      check('a dead connection to the page is replaced', true);
      check('a message with another key is ignored', await viewer.run(`document.body.dataset.state === 'idle'`));
    }
    if (!page) check('a large offer is refused', (await sender.run(
      `fetch('/offer', { method: 'POST', headers: { 'x-code': '${status.code}' }, body: 'v=0' + 'x'.repeat(70000) }).then((r) => r.status)`)) === 413);

    await tap();
    await until('the picture', live);
    check('the picture arrives', (await state()) === 'sharing');
    const before = await frames();
    await sleep(5000);
    const shown = (await frames()) - before;
    await sender.picture('device-sharing');
    check('the picture keeps moving', shown > 25, `${shown} frames in 5 s`);
    // The whole picture is visible and the window has its shape.
    const fits = (portrait) => viewer.run(`(() => {
      const video = document.getElementById('video');
      const box = video.getBoundingClientRect();
      const picture = video.videoWidth / video.videoHeight;
      return box.left >= 0 && box.top >= 0 && box.right <= innerWidth + 1 && box.bottom <= innerHeight + 1
        && (picture < 1) === ${portrait} && Math.abs(innerWidth / innerHeight / picture - 1) < 0.03;
    })()`);
    const size = () => viewer.run(`innerWidth + 'x' + innerHeight + ' for ' + document.getElementById('video').videoWidth + 'x' + document.getElementById('video').videoHeight`);
    check('an upright phone fits in the window', await fits(true), await size());
    await viewer.picture('upright');
    // Safari sends an upright picture when the phone is on its side.
    const turned = () => viewer.run(`(() => {
      const video = document.getElementById('video');
      const box = video.getBoundingClientRect();
      return box.left >= -1 && box.top >= -1 && box.right <= innerWidth + 1 && box.bottom <= innerHeight + 1
        && Math.abs(innerWidth / innerHeight / (video.videoHeight / video.videoWidth) - 1) < 0.03;
    })()`);
    await viewer.run(`document.getElementById('rotate').click()`);
    await until('the turned picture', turned).catch(() => {});
    check('the picture can be turned by hand', await turned(), await size());
    await sleep(500);
    await viewer.picture('turned');
    await viewer.run(`for (let i = 0; i < 3; i += 1) document.getElementById('rotate').click()`);
    await until('the upright picture', () => fits(true)).catch(() => {});
    check('four turns leave it as it was', await fits(true), await size());
    await sender.run(`canvas.width = 2622; canvas.height = 1206; 0`);
    await until('the rotation', () => fits(false)).catch(() => {});
    check('turning the phone turns the window', await fits(false), await size());
    await sleep(500);
    const report = await viewer.run(`session.peer.getStats().then((all) => {
      const stats = [...all.values()];
      const video = stats.find((s) => s.type === 'inbound-rtp');
      const pair = stats.find((s) => s.type === 'candidate-pair' && s.nominated);
      return [all.get(video.codecId).mimeType, video.decoderImplementation, video.frameWidth + 'x' + video.frameHeight,
        'delay ' + (1000 * video.jitterBufferDelay / video.jitterBufferEmittedCount).toFixed(0) + ' ms in buffer',
        pair.currentRoundTripTime * 1000 + ' ms round trip'].join(', ');
    })`);
    console.log(`      ${report}`);
    console.log(`      live window: ${memory(app.pid)}`);
    await viewer.picture('live');

    await tap();
    await until('the end of the picture', () => viewer.run(`document.body.dataset.state === 'idle'`));
    check('stopping on the iPad closes the picture', (await state()) === 'stopped');
    check('the window recovers its size', await until('the first size', () => viewer.run(`innerWidth + 'x' + innerHeight === '${firstSize}'`)).catch(() => false), `${firstSize}, now ${await viewer.run(`innerWidth + 'x' + innerHeight`)}`);

    await tap();
    await until('the picture again', live);
    await viewer.run(`document.getElementById('stop').click()`);
    await until('the iPad to notice', async () => (await state()) === 'stopped');
    check('stopping on the PC reaches the iPad', true);

    await viewer.run(`document.getElementById('renew').click()`);
    await tap();
    await until('the old code to be refused', async () => (await state()) === (page ? 'busy' : 'code'), 25000);
    check('an old code stops working', true);

    // The device scans the new code.
    await sender.run(`location.hash = ${JSON.stringify(await viewer.run(page ? "new URL(relay.url).hash" : "'#' + document.getElementById('code').textContent"))}; 0`);
    await until('the new code', async () => (await state()) === 'ready');
  } else {
    const network = await badNetwork();
    // Both sides only learn the addresses in the middle.
    await sender.run(`(() => {
      const pairs = ${JSON.stringify(network.pairs)};
      const only = (sdp, port) => sdp.replace(/a=candidate.*\\r\\n/, 'MIDDLE').replace(/a=candidate.*\\r\\n/g, '')
        .replace('MIDDLE', 'a=candidate:1 1 udp 2113937151 127.0.0.1 ' + port + ' typ host\\r\\n');
      const through = (send) => async (offer) => {
        const [forPc, forDevice] = pairs.shift();
        return only(await send(only(offer, forPc)), forDevice);
      };
      sendToPc = through(sendToPc);
      sendThroughRelay = through(sendThroughRelay);
    })()`);
    await tap();
    await until('the picture', live);
    const log = () => readFileSync(join(folder, 'asoma.log'), 'utf8');
    check('the log says when it starts', log().includes('sharing started'));
    await sleep(3000);

    network.lose(20);
    await until('the weak connection', () => viewer.run(`document.body.classList.contains('weak')`), 20000);
    await until('the log', () => /weak connection: [1-9]/.test(log()));
    check('a weak connection is explained', true, /weak connection: (.*)/.exec(log())[1]);
    await viewer.picture('weak');
    network.lose(0);
    await until('a good connection', () => log().includes('good again'), 30000);
    check('it notices when the network improves', true);

    // What only the device can know.
    await sender.run(`dispatchEvent(new Event('offline')); 0`);
    await until('the lack of network', () => log().includes('the device was without a network'));
    await sender.run(`for (const end = Date.now() + 6000; Date.now() < end;); 0`);
    await until('the pause', () => /iOS paused the page for [5-9] s/.test(log()));
    check('the device tells what happened to it', true);
    check('the PC stays awake', await viewer.run(`session.lock?.released === false`));

    // Nothing arrives for a while, as if the device were out of reach.
    const time = await sender.run(`document.getElementById('time').textContent`);
    const cut = Date.now();
    network.lose(100);
    await until('the warning', () => viewer.run(`document.body.classList.contains('waiting')`));
    await until('the page to notice', async () => (await state()) === 'recovering', 30000);
    await sender.picture('device-recovering');
    const noticed = Date.now();
    network.lose(0);
    await until('the picture to return', async () => (await state()) === 'sharing' && viewer.run(
      `document.body.dataset.state === 'live' && !document.body.classList.contains('waiting') && session.live`), 30000);
    check('the picture returns by itself after a cut', true, `noticed after ${((noticed - cut) / 1000).toFixed(1)} s, back ${((Date.now() - noticed) / 1000).toFixed(1)} s later`);
    const returned = await frames();
    await sleep(2000);
    check('it moves again', (await frames()) > returned);
    check('the time goes on', (await sender.run(`document.getElementById('time').textContent`)) > time);
    check('the log explains the cut', /no signal from the device/.test(log()) && /signal is back after/.test(log()));

    // Closing Safari gives no notice. Here, the whole browser is killed.
    const killed = Date.now();
    kill(started.pop());
    await until('the first warning', () => viewer.run(`document.body.classList.contains('waiting')`));
    const warned = Date.now();
    await viewer.picture('waiting');
    await until('the end', () => viewer.run(`document.body.dataset.state === 'idle' && notice.startsWith('lost')`), 40000);
    check('losing the device is noticed', Date.now() - killed < 32000, `warning after ${((warned - killed) / 1000).toFixed(1)} s, end after ${((Date.now() - killed) / 1000).toFixed(1)} s`);
    await sleep(700);
    await viewer.picture('lost');

    check('the log says why it ended', /end of sharing after .*vanished|end of sharing after .*weak/.test(log()));
  }

  viewer.send('Page.close');
  await sleep(4000);
  check('closing the window leaves the program in the tray', app.exitCode === null);
  console.log(`      in the tray: ${memory(app.pid)}`);
} catch (error) {
  check('completed', false, error.message);
} finally {
  // Only the processes started above, with their children.
  started.forEach(kill);
  if ((failures || cuts) && existsSync(join(folder, 'asoma.log'))) {
    console.log(readFileSync(join(folder, 'asoma.log'), 'utf8').slice(-3000));
  }
  await sleep(1000);
  rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
}
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
