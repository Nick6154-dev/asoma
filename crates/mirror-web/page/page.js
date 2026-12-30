'use strict';

const GATHERING_LIMIT_MS = 3000;
const CONNECTION_LIMIT_MS = 15000;
const ANSWER_LIMIT_MS = 20000;
const MAX_BITRATE = 12_000_000;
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
let clock = 0;

function show(state) {
  const [title, detail, action] = text[state];
  element('title').textContent = title;
  element('detail').textContent = detail;
  element('action').textContent = action;
  element('action').hidden = !action;
  element('action').disabled = state === 'connecting';
  if (state === 'code') askForCode();
  document.body.dataset.state = state;
  clearInterval(clock);
  if (state === 'sharing') startClock();
}

/** Shows for how long the screen has been on the PC. */
function startClock() {
  const start = Date.now();
  const tick = () => {
    const seconds = Math.floor((Date.now() - start) / 1000);
    const parts = [Math.floor(seconds / 60) % 60, seconds % 60].map((part) => String(part).padStart(2, '0'));
    if (seconds >= 3600) parts.unshift(Math.floor(seconds / 3600));
    element('time').textContent = parts.join(':');
  };
  tick();
  clock = setInterval(tick, 1000);
}

function askForCode() {
  element('code').value = '';
  // Only while it is visible: a hidden required field blocks the button.
  element('code').required = true;
  element('code-field').hidden = false;
}

function stop(state) {
  if (!current) return;
  const { peer, stream, control, timer } = current;
  current = null;
  clearTimeout(timer);
  if (control?.readyState === 'open') control.send('bye');
  stream.getTracks().forEach((track) => track.stop());
  // Closing at once would drop the message.
  setTimeout(() => peer.close(), 200);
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

  const peer = new RTCPeerConnection();
  const control = peer.createDataChannel('control');
  const session = { peer, stream, control };
  current = session;
  const end = (state) => { if (current === session) stop(state); };

  const [track] = stream.getVideoTracks();
  track.contentHint = 'motion';
  track.addEventListener('ended', () => end('stopped'));
  control.addEventListener('message', ({ data }) => { if (data === 'bye') end('stopped'); });
  peer.addEventListener('connectionstatechange', () => {
    if (peer.connectionState === 'connected') {
      clearTimeout(session.timer);
      show('sharing');
    } else if (peer.connectionState === 'failed') {
      end(document.body.dataset.state === 'sharing' ? 'lost' : 'failed');
    }
  });

  try {
    const transceiver = peer.addTransceiver(track, {
      direction: 'sendonly',
      streams: [stream],
      sendEncodings: [{ maxBitrate: MAX_BITRATE }],
    });
    preferHardwareVideo(transceiver);
    await peer.setLocalDescription();
    await gathered(peer);
    const send = link ? sendThroughRelay : sendToPc;
    const sdp = await send(peer.localDescription.sdp);
    if (current !== session) return;
    session.timer = setTimeout(() => end('failed'), CONNECTION_LIMIT_MS);
    await peer.setRemoteDescription({ type: 'answer', sdp });
  } catch (error) {
    console.error(error);
    end(error instanceof Problem ? error.state : 'failed');
  }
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
addEventListener('hashchange', () => { if (!current) start(); });
start();
