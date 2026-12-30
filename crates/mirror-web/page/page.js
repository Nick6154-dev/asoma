'use strict';

const GATHERING_LIMIT_MS = 3000;
const CONNECTION_LIMIT_MS = 15000;
const ANSWER_LIMIT_MS = 20000;
const MAX_BITRATE = 12_000_000;
/** A short cut often repairs itself. */
const CUT_AFTER_MS = 3000;
const RETRY_MS = 2000;
const RECOVERY_LIMIT_MS = 60000;
const RECOVERY_ATTEMPT_MS = 10000;
const REPORT_EVERY = 5;
/** The page checks the time every second. A larger jump means iOS paused it. */
const PAUSE_MS = 5000;
/** Sent by the relay when no PC is waiting. */
const NO_PC = 4404;

/** Something the person can solve; `state` explains how. */
class Problem extends Error {
  constructor(state) {
    super(state);
    this.state = state;
  }
}

const language = navigator.language.startsWith('es') ? 'es' : 'en';
const text = TEXT[language];
const element = (id) => document.getElementById(id);
let current = null;
let link = null;

function show(state) {
  const [title, detail, action] = text[state];
  element('title').textContent = title;
  element('detail').textContent = detail;
  element('action').textContent = action;
  element('action').hidden = !action;
  element('action').disabled = state === 'connecting';
  if (state === 'code') askForCode();
  document.body.dataset.state = state;
}

/** Shows for how long the screen has been on the PC. */
function showTime(start) {
  const seconds = Math.floor((Date.now() - start) / 1000);
  const parts = [Math.floor(seconds / 60) % 60, seconds % 60].map((part) => String(part).padStart(2, '0'));
  if (seconds >= 3600) parts.unshift(Math.floor(seconds / 3600));
  element('time').textContent = parts.join(':');
}

function askForCode() {
  element('code').value = '';
  // Only while it is visible: a hidden required field blocks the button.
  element('code').required = true;
  element('code-field').hidden = false;
}

function stop(state) {
  if (!current) return;
  const { peer, stream, control, timer, cutTimer, lock } = current;
  current = null;
  clearInterval(timer);
  clearTimeout(cutTimer);
  lock?.release();
  if (control?.readyState === 'open') control.send('bye');
  stream.getTracks().forEach((track) => track.stop());
  // Closing at once would drop the message.
  setTimeout(() => peer?.close(), 200);
  show(state);
}

async function share() {
  let stream;
  try {
    // Must be the first call after the tap: Safari requires it.
    stream = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { ideal: 60 } } });
  } catch {
    show('denied');
    return;
  }
  show('connecting');

  const session = { stream, peer: null, control: null, lock: null, timer: 0, cutTimer: 0, start: 0, recovering: false, paused: 0, offline: false };
  current = session;
  const [track] = stream.getVideoTracks();
  track.contentHint = 'motion';
  track.addEventListener('ended', () => { if (current === session) stop('stopped'); });

  try {
    await connect(session, CONNECTION_LIMIT_MS + ANSWER_LIMIT_MS);
  } catch (error) {
    console.error(error);
    if (current === session) stop(error instanceof Problem ? error.state : 'failed');
    return;
  }
  session.start = Date.now();
  session.timer = setInterval(follow, 1000, session, { last: Date.now(), count: 0 });
  showTime(session.start);
  show('sharing');
  keepAwake();
}

/** Resolves when the picture can travel. Later, a cut starts the recovery. */
async function connect(session, limit) {
  const previous = session.peer;
  const peer = new RTCPeerConnection();
  const control = peer.createDataChannel('control');
  Object.assign(session, { peer, control });
  const isCurrent = () => current === session && session.peer === peer;
  control.addEventListener('message', ({ data }) => { if (data === 'bye' && isCurrent()) stop('stopped'); });
  const connected = new Promise((resolve, reject) => {
    peer.addEventListener('connectionstatechange', () => {
      const state = peer.connectionState;
      if (state === 'connected') resolve();
      if (state === 'failed') reject(new Problem('failed'));
      if (!isCurrent() || !session.start) return;
      clearTimeout(session.cutTimer);
      if (state === 'failed') recover(session);
      if (state === 'disconnected') session.cutTimer = setTimeout(recover, CUT_AFTER_MS, session);
    });
  });

  // It may fail before anybody waits for it.
  connected.catch(() => {});

  const negotiate = async () => {
    const [track] = session.stream.getVideoTracks();
    const transceiver = peer.addTransceiver(track, {
      direction: 'sendonly',
      streams: [session.stream],
      sendEncodings: [{ maxBitrate: MAX_BITRATE }],
    });
    preferHardwareVideo(transceiver);
    await peer.setLocalDescription();
    await gathered(peer);
    const sdp = await (link ? sendThroughRelay : sendToPc)(peer.localDescription.sdp);
    await peer.setRemoteDescription({ type: 'answer', sdp });
    await connected;
  };
  let timer = 0;
  const expired = new Promise((_, reject) => { timer = setTimeout(() => reject(new Problem('failed')), limit); });
  try {
    await Promise.race([negotiate(), expired]);
    if (!isCurrent()) throw new Problem('stopped');
  } catch (error) {
    peer.close();
    throw error;
  } finally {
    clearTimeout(timer);
    previous?.close();
  }
}

/** The screen is still being captured, so a cut only needs another connection. */
async function recover(session) {
  if (current !== session || session.recovering) return;
  session.recovering = true;
  show('recovering');
  const limit = Date.now() + RECOVERY_LIMIT_MS;
  while (current === session && Date.now() < limit) {
    try {
      await connect(session, RECOVERY_ATTEMPT_MS);
      session.recovering = false;
      show('sharing');
      return;
    } catch (error) {
      console.warn(error);
      // The PC shows another code now: only a scan can help.
      if (error instanceof Problem && error.state === 'code') break;
    }
    await new Promise((done) => setTimeout(done, RETRY_MS));
  }
  if (current === session) stop('lost');
}

/** Every second: shows the time, and tells the PC how things look from here. */
async function follow(session, clock) {
  showTime(session.start);
  const now = Date.now();
  if (now - clock.last > PAUSE_MS) session.paused += (now - clock.last) / 1000;
  clock.last = now;
  clock.count += 1;
  if (session.recovering || session.control.readyState !== 'open') return;
  if (clock.count % REPORT_EVERY && !session.paused && !session.offline) return;
  const { paused, offline } = session;
  Object.assign(session, { paused: 0, offline: false });
  const reports = [...(await session.peer.getStats()).values()];
  const video = reports.find(({ type }) => type === 'outbound-rtp');
  if (session.control.readyState !== 'open') return;
  session.control.send(JSON.stringify({ frames: video?.framesPerSecond, limit: video?.qualityLimitationReason, paused, offline }));
}

/** A device that locks itself stops sharing. Only works while Safari is in front. */
function keepAwake() {
  if (current && !document.hidden) navigator.wakeLock?.request('screen').then((lock) => { if (current) current.lock = lock; }, () => {});
}

/** The PC served this page, so it can be asked directly. */
async function sendToPc(offer) {
  const response = await fetch('/offer', {
    method: 'POST',
    headers: { 'content-type': 'application/sdp', 'x-code': element('code').value },
    body: offer,
  });
  if (response.ok) return response.text();
  throw new Problem({ 403: 'code', 503: 'busy' }[response.status] ?? 'failed');
}

/** The page is public: the relay carries the messages, but cannot read them. */
async function sendThroughRelay(offer) {
  const [, room, key] = link;
  const sealed = await Secret.seal(key, 'offer', offer);
  const url = new URL(`/room/${room}/device`, location.href);
  url.protocol = url.protocol.replace('http', 'ws');
  const socket = new WebSocket(url);
  socket.binaryType = 'arraybuffer';
  try {
    const answer = await new Promise((resolve, reject) => {
      setTimeout(() => reject(new Problem('busy')), ANSWER_LIMIT_MS);
      socket.onopen = () => socket.send(sealed);
      socket.onmessage = ({ data }) => resolve(data);
      socket.onclose = ({ code }) => reject(new Problem(code === NO_PC ? 'busy' : 'failed'));
    });
    return await Secret.open(key, 'answer', answer);
  } finally {
    socket.close();
  }
}

/** Apple devices and Windows both have circuits for H.264. */
function preferHardwareVideo(transceiver) {
  const codecs = RTCRtpSender.getCapabilities('video')?.codecs ?? [];
  const isH264 = ({ mimeType }) => mimeType.toLowerCase() === 'video/h264';
  if (!transceiver.setCodecPreferences || !codecs.some(isH264)) return;
  transceiver.setCodecPreferences([...codecs.filter(isH264), ...codecs.filter((codec) => !isH264(codec))]);
}

/** The offer is sent once, so it has to include every address. */
function gathered(peer) {
  if (peer.iceGatheringState === 'complete') return Promise.resolve();
  return new Promise((resolve) => {
    setTimeout(resolve, GATHERING_LIMIT_MS);
    peer.addEventListener('icegatheringstatechange', () => {
      if (peer.iceGatheringState === 'complete') resolve();
    });
  });
}

document.documentElement.lang = language;
element('code-label').textContent = text.label;
element('hint-text').textContent = text.hint;
element('picker-title').textContent = text.picker;
element('picker-entire').textContent = text.entire;
element('form').addEventListener('submit', (event) => {
  event.preventDefault();
  if (current) stop('stopped');
  else share();
});
addEventListener('pagehide', () => stop('stopped'));
addEventListener('offline', () => { if (current) current.offline = true; });
document.addEventListener('visibilitychange', keepAwake);

function start() {
  // Browsers only capture the screen from secure pages.
  if (!isSecureContext) return location.replace(location.href.replace('http:', 'https:'));
  // The part after `#` is the secret of the QR code. Browsers never send it.
  link = Secret.LINK.exec(location.hash);
  // A PC serves this page from its address; the public page has a name.
  const isPublic = !/^[\d.]+$/.test(location.hostname);
  if (!navigator.mediaDevices?.getDisplayMedia) return show('unsupported');
  if (isPublic && !link) return show('scan');
  if (!link) {
    const code = location.hash.slice(1);
    if (code) element('code').value = code;
    else askForCode();
  }
  return show('ready');
}

// Another scan may only change the part after `#`, which does not reload.
addEventListener('hashchange', () => {
  if (current) link = Secret.LINK.exec(location.hash) ?? link;
  else start();
});
start();
