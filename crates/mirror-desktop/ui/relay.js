'use strict';

/**
 * Waits for a device on the public page, which needs no certificate warning.
 *
 * `onChange` runs when the page becomes available or stops being so; the
 * window then shows the code of this PC instead. `onOffer(sdp, answer)` runs
 * when a device wants to share.
 */
class Relay {
  static RETRY_MS = [2000, 5000, 15000, 30000];
  static PING_MS = 30000;
  static PONG_LIMIT_MS = 5000;

  constructor(page, onChange, onOffer) {
    Object.assign(this, { page, onChange, onOffer, attempts: 0, pong: 0, socket: null, url: null });
    this.renew();
  }

  /** Creates another link, so the previous one stops working. */
  renew() {
    this.secret = Secret.create();
    this.connect();
  }

  /** A connection that broke without notice looks open: only an answer proves it works. */
  check() {
    if (this.socket.readyState !== WebSocket.OPEN) {
      if (this.socket.readyState === WebSocket.CLOSED) this.connect();
      return;
    }
    if (this.pong) return;
    this.socket.send('ping');
    this.pong = setTimeout(() => this.connect(), Relay.PONG_LIMIT_MS);
  }

  connect() {
    clearTimeout(this.retry);
    clearTimeout(this.pong);
    this.pong = 0;
    this.setUrl(null);
    this.socket?.close();
    const { room, key } = this.secret;
    const url = new URL(`/room/${room}/pc`, this.page);
    url.protocol = url.protocol.replace('http', 'ws');
    const socket = new WebSocket(url);
    this.socket = socket;
    socket.binaryType = 'arraybuffer';
    let ping = 0;
    socket.onopen = () => {
      this.attempts = 0;
      ping = setInterval(() => this.check(), Relay.PING_MS);
      this.setUrl(new URL(`/#${room}.${key}`, this.page).href);
    };
    socket.onmessage = ({ data }) => {
      clearTimeout(this.pong);
      this.pong = 0;
      if (typeof data !== 'string') this.receive(data, socket, key);
    };
    socket.onclose = () => {
      clearInterval(ping);
      if (this.socket !== socket) return;
      this.setUrl(null);
      const wait = Relay.RETRY_MS[Math.min(this.attempts, Relay.RETRY_MS.length - 1)];
      this.attempts += 1;
      this.retry = setTimeout(() => this.connect(), wait);
    };
  }

  async receive(message, socket, key) {
    try {
      const sdp = await Secret.open(key, 'offer', message);
      this.onOffer(sdp, async (answer) => socket.send(await Secret.seal(key, 'answer', answer)));
    } catch {
      console.warn('ignored a message that is not from the QR code');
    }
  }

  setUrl(url) {
    if (this.url === url) return;
    this.url = url;
    this.onChange();
  }
}
