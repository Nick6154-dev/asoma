'use strict';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const STATUS_INTERVAL_MS = 3000;
const WATCH_INTERVAL_MS = 1000;
const QUIET_AFTER_MS = 2500;
const GATHERING_LIMIT_MS = 3000;
/** Smaller changes of shape come from the encoder, not from a rotation. */
const SAME_SHAPE = 0.05;
const FIT_CHECK_MS = 400;
/** A device that is there answers every 2 or 3 seconds, even if nothing moves. */
const WAITING_AFTER_MS = 4000;
/** The page on the device tries to connect again by itself in the meantime. */
const LOST_AFTER_MS = 25000;
/** Time for the picture to appear after the device asks to share. */
const CONNECTION_LIMIT_MS = 20000;

const element = (id) => document.getElementById(id);
const video = element('video');
let language = localStorage.getItem('language') ?? (navigator.languages.some((tag) => tag.startsWith('es')) ? 'es' : 'en');
let status = null;
let notice = null;
let session = null;
let fullscreen = false;
let quietTimer = 0;
let shape = 0;
/** Degrees to the left that the person has turned the picture. */
let turn = 0;
let fitting = false;
let relay = null;
let relayQr = null;

/* Idle window */

function render() {
  const text = TEXT[language];
  document.documentElement.lang = language;
  for (const node of document.querySelectorAll('[data-text]')) node.textContent = text[node.dataset.text];
  element('fullscreen').lastElementChild.textContent = fullscreen ? text.windowed : text.fullscreen;
  for (const id of ['rotate', 'fullscreen', 'stop']) element(id).title = element(id).textContent.trim();
  [element('title').textContent, element('lead').textContent] = text[notice ?? 'idle'];
  document.body.classList.toggle('troubled', notice !== null && notice !== 'ended');
  if (!status) return;

  const { link, code, cable } = status;
  const qr = link && (relayQr ?? link.qr);
  element('qr').toggleAttribute('hidden', !qr);
  element('no-network').hidden = Boolean(qr);
  // Only the page of this PC has a warning.
  element('trust').hidden = Boolean(relayQr);
  element('manual').hidden = !link;
  if (qr) {
    element('qr').setAttribute('viewBox', `0 0 ${qr.size} ${qr.size}`);
    element('qr').setAttribute('aria-label', text.qr);
    element('qr').firstElementChild.setAttribute('d', qr.path);
    element('address').textContent = link.address;
    element('code').textContent = code;
  }
  element('cable').hidden = !cable.length;
  element('cable').textContent = cable.length ? text.cable(cable[0].name) : '';
}

async function refresh() {
  if (document.hidden || session) return;
  const latest = await invoke('status');
  if (JSON.stringify(latest) === JSON.stringify(status)) return;
  status = latest;
  if (status.page && !relay) relay = new Relay(status.page, updateRelayQr, receive);
  render();
}

async function updateRelayQr() {
  const { url } = relay ?? {};
  const qr = url ? await invoke('qr', { text: url }) : null;
  if ((relay?.url ?? null) !== (url ?? null)) return;
  relayQr = qr;
  render();
}

function showHelp(visible) {
  document.body.classList.toggle('help', visible);
  element('help').hidden = !visible;
}

function closeHelp() {
  showHelp(false);
  element('open-help').focus();
}

function setState(state) {
  if (document.body.dataset.state === state) return;
  const change = () => { document.body.dataset.state = state; };
  if (document.startViewTransition) document.startViewTransition(change);
  else change();
}

/* Live picture */

async function receiveFromPage() {
  const sdp = await invoke('take_offer');
  if (!sdp) return;
  const accepted = await receive(sdp, (answer) => invoke('answer', { sdp: answer }));
  if (!accepted) await invoke('refuse');
}

/** Resolves to `false` if the device cannot be answered. */
async function receive(sdp, answer) {
  const previous = session;
  // After a cut, the same device comes back: the window stays as it is.
  const resumed = Boolean(previous?.waiting);
  if (resumed) release(previous);
  else end(null);
  showHelp(false);

  const peer = new RTCPeerConnection();
  const mine = {
    peer, resumed, control: null, watchTimer: 0, signs: -1, seen: performance.now(), live: false,
    waiting: resumed, silentSince: previous?.silentSince, health: resumed ? previous.health : new Health(note),
  };
  session = mine;
  mine.watchTimer = setInterval(() => watch(mine), WATCH_INTERVAL_MS);
  if (!resumed) setState('connecting');
  const endMine = (reason) => { if (session === mine) end(reason); };

  peer.addEventListener('track', ({ track, receiver }) => {
    // Show each frame as soon as it arrives instead of smoothing.
    receiver.jitterBufferTarget = 0;
    video.srcObject = new MediaStream([track]);
  });
  peer.addEventListener('datachannel', ({ channel }) => {
    mine.control = channel;
    channel.addEventListener('message', ({ data }) => {
      if (data === 'bye') endMine('ended');
      else mine.health.hear(data);
    });
  });
  peer.addEventListener('connectionstatechange', () => {
    // Once there is a picture, `watch` decides: the device may come back.
    if (peer.connectionState === 'failed' && !mine.live && !resumed) endMine('failed');
    if (peer.connectionState === 'closed' && !mine.waiting) endMine('ended');
  });

  try {
    await peer.setRemoteDescription({ type: 'offer', sdp });
    await peer.setLocalDescription();
    await gathered(peer);
    if (session !== mine) return false;
    await answer(revealAddress(peer.localDescription.sdp));
    return true;
  } catch (error) {
    console.error(error);
    // After a cut there are more attempts, and `watch` knows when to give up.
    if (!resumed) endMine('failed');
    return false;
  }
}

/**
 * WebView2 writes a random `.local` name instead of the address of this PC,
 * and many Wi-Fi networks cannot resolve it.
 */
function revealAddress(sdp) {
  const own = status?.link?.address.split(':')[0];
  return own ? sdp.replace(/^(a=candidate:(?:\S+ ){4})\S+\.local /gm, `$1${own} `) : sdp;
}

/** The answer is sent once, so it has to include every address. */
function gathered(peer) {
  if (peer.iceGatheringState === 'complete') return Promise.resolve();
  return new Promise((resolve) => {
    setTimeout(resolve, GATHERING_LIMIT_MS);
    peer.addEventListener('icegatheringstatechange', () => {
      if (peer.iceGatheringState === 'complete') resolve();
    });
  });
}

function end(reason) {
  notice = reason;
  if (session) {
    if (session.control?.readyState === 'open') session.control.send('bye');
    session.health.close(reason);
    release(session);
    session = null;
    document.body.classList.remove('waiting', 'weak');
    video.srcObject = null;
    setTurn(0);
    if (fullscreen) setFullscreen(false);
    setState('idle');
    if (shape) invoke('fit_window', { picture: null });
    shape = 0;
    refresh();
  }
  render();
}

function release({ peer, watchTimer, lock }) {
  clearInterval(watchTimer);
  lock?.release();
  // Closing at once would drop the last message.
  setTimeout(() => peer.close(), 200);
}

function note(text, warning = false) {
  invoke('note', { text, warning });
}

/**
 * Notices when the device disappears. Closing Safari sends no goodbye, and the
 * browser itself takes up to half a minute to give up.
 */
async function watch(mine) {
  const reports = [...(await mine.peer.getStats()).values()];
  if (session !== mine) return;
  const now = performance.now();
  // Counts data and also the answers to connection checks, so a still picture
  // is not taken for a lost device.
  const signs = reports
    .filter(({ type }) => type === 'candidate-pair')
    .reduce((sum, pair) => sum + pair.bytesReceived + pair.responsesReceived + pair.requestsReceived, 0);
  // It goes down when WebRTC forgets a path that no longer works.
  if (signs > mine.signs) mine.seen = now;
  mine.signs = signs;

  const silence = now - mine.seen;
  if (!mine.live) {
    if (mine.resumed && now - mine.silentSince > LOST_AFTER_MS + CONNECTION_LIMIT_MS) end(mine.health.cause());
    else if (!mine.resumed && silence > CONNECTION_LIMIT_MS) end('failed');
    return;
  }
  if (silence > LOST_AFTER_MS) {
    end(mine.health.cause());
  } else if (silence > WAITING_AFTER_MS && !mine.waiting) {
    Object.assign(mine, { waiting: true, silentSince: mine.seen });
    document.body.classList.add('waiting');
    // The device comes back through the page, so its connection must work.
    relay?.check();
    const { link } = await invoke('status');
    if (session === mine) mine.health.silent(!link);
  } else if (silence < WAITING_AFTER_MS) {
    if (mine.waiting) recovered(mine);
    mine.health.add(reports);
    document.body.classList.toggle('weak', Boolean(mine.health.weak));
  }
}

function recovered(mine) {
  mine.waiting = false;
  document.body.classList.remove('waiting');
  mine.health.back((performance.now() - mine.silentSince) / 1000);
}

/** Keeps the screen on, and so the PC awake, while there is a picture. */
async function keepAwake() {
  if (document.hidden || !session?.live) return;
  const lock = await navigator.wakeLock.request('screen').catch(() => null);
  if (!lock) return;
  if (session?.live) session.lock = lock;
  else lock.release();
}

async function setFullscreen(enabled) {
  await invoke('set_fullscreen', { enabled });
  fullscreen = enabled;
  render();
}

function setTurn(degrees) {
  turn = degrees % 360;
  video.style.rotate = `${-turn}deg`;
  video.classList.toggle('sideways', turn % 180 !== 0);
}

/** Safari sends an upright picture even if the device is on its side, and does not say so. */
function rotate() {
  setTurn(turn + 90);
  fitWindow();
}

/** Width divided by height of the picture as it is shown, or 0 without one. */
function pictureShape() {
  const { videoWidth: width, videoHeight: height } = video;
  if (!session || !width || !height) return 0;
  return turn % 180 ? height / width : width / height;
}

/** Gives the window the shape of the device, also after a rotation. */
async function fitWindow() {
  if (fitting || !pictureShape() || isClose(pictureShape(), shape)) return;
  // One at a time: two changes at once could end in the wrong order.
  fitting = true;
  // Windows applies the size later and, rarely, not at all: check it once.
  for (let attempts = 2; attempts > 0 && pictureShape(); attempts -= 1) {
    shape = pictureShape();
    await invoke('fit_window', { picture: [shape, 1] });
    await new Promise((done) => setTimeout(done, FIT_CHECK_MS));
    if (!isClose(pictureShape(), shape)) attempts = 3;
    else if (isClose(innerWidth / innerHeight, shape)) break;
  }
  fitting = false;
}

const isClose = (one, other) => Math.abs(one / other - 1) < SAME_SHAPE;

function wake() {
  document.body.classList.remove('quiet');
  clearTimeout(quietTimer);
  quietTimer = setTimeout(() => document.body.classList.add('quiet'), QUIET_AFTER_MS);
}

/* Start */

video.addEventListener('playing', () => {
  if (!session) return;
  if (!session.live) {
    session.live = true;
    if (session.waiting) recovered(session);
    else note(`sharing started, ${video.videoWidth}x${video.videoHeight}`);
    keepAwake();
  }
  fitWindow();
  setState('live');
  wake();
});
video.addEventListener('resize', fitWindow);
video.addEventListener('dblclick', () => setFullscreen(!fullscreen));
element('rotate').addEventListener('click', rotate);
element('fullscreen').addEventListener('click', () => setFullscreen(!fullscreen));
element('stop').addEventListener('click', () => end(null));
element('renew').addEventListener('click', async () => {
  relay?.renew();
  await invoke('renew_code');
  refresh();
});
element('open-help').addEventListener('click', () => {
  showHelp(true);
  element('close-help').focus();
});
element('open-log').addEventListener('click', () => invoke('open_log'));
element('close-help').addEventListener('click', closeHelp);
element('language').addEventListener('click', () => {
  language = language === 'es' ? 'en' : 'es';
  localStorage.setItem('language', language);
  render();
});
addEventListener('pointermove', wake);
addEventListener('keydown', ({ key }) => {
  wake();
  if (key === 'Escape' && document.body.classList.contains('help')) closeHelp();
  if (!session) return;
  if (key === 'r' || key === 'R') rotate();
  if (key === 'F11') setFullscreen(!fullscreen);
  if (key === 'Escape' && fullscreen) setFullscreen(false);
});
addEventListener('contextmenu', (event) => event.preventDefault());
document.addEventListener('visibilitychange', () => {
  refresh();
  keepAwake();
});
addEventListener('online', () => relay?.check());

render();
refresh();
setInterval(refresh, STATUS_INTERVAL_MS);
// Listen first: an offer that arrives in between is found by the second call.
listen('offer', receiveFromPage).then(receiveFromPage);
