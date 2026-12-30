'use strict';

/**
 * Follows the quality of a session. It writes what changes to the log and, if
 * the picture is lost, says what is the most likely reason.
 */
class Health {
  /** One sample per second; quality is measured over the last few. */
  static SAMPLES = 6;
  static WEAK_LOSS = 0.05;
  static WEAK_DELAY_MS = 200;
  /** Fewer packets say nothing about the network: the screen was still. */
  static MIN_PACKETS = 30;
  static CALM_MS = 10000;
  static SUMMARY_MS = 60000;

  /** `note(text, warning)` writes a line to the log. */
  constructor(note) {
    Object.assign(this, { note, samples: [], start: performance.now(), weakAt: -Infinity, summaryAt: performance.now(), device: '', cuts: 0, offline: false });
  }

  /** Takes the statistics of WebRTC. */
  add(reports) {
    const now = performance.now();
    const video = reports.find(({ type }) => type === 'inbound-rtp');
    const pair = reports.find(({ type, nominated, state }) => type === 'candidate-pair' && nominated && state === 'succeeded');
    if (!video || !pair) return;
    // Another connection starts to count from zero.
    if (this.samples.at(-1)?.received > video.packetsReceived) this.samples = [];
    this.samples.push({
      now,
      received: video.packetsReceived,
      lost: Math.max(0, video.packetsLost),
      bytes: video.bytesReceived,
      frames: video.framesDecoded ?? 0,
      freezes: video.freezeCount ?? 0,
      delay: (pair.currentRoundTripTime ?? 0) * 1000,
    });
    if (this.samples.length > Health.SAMPLES) this.samples.shift();

    const wasWeak = this.weak;
    const { loss, delay } = this.measure();
    if (loss > Health.WEAK_LOSS || delay > Health.WEAK_DELAY_MS) this.weakAt = now;
    this.weak = now - this.weakAt < Health.CALM_MS;
    if (this.weak && !wasWeak) this.note(`weak connection: ${this.describe()}`, true);
    if (!this.weak && wasWeak) this.note(`the connection is good again: ${this.describe()}`);
    if (now - this.summaryAt > Health.SUMMARY_MS) {
      this.summaryAt = now;
      this.note(`${this.describe()}${this.device && `; device: ${this.device}`}`);
    }
  }

  measure() {
    const [first, last] = [this.samples[0], this.samples.at(-1)];
    if (!first || first === last) return { loss: 0, delay: 0, rate: 0, frames: 0, freezes: 0 };
    const received = last.received - first.received;
    const lost = Math.max(0, last.lost - first.lost);
    const seconds = (last.now - first.now) / 1000;
    return {
      loss: received + lost < Health.MIN_PACKETS ? 0 : lost / (received + lost),
      delay: last.delay,
      rate: ((last.bytes - first.bytes) * 8) / 1e6 / seconds,
      frames: (last.frames - first.frames) / seconds,
      freezes: last.freezes,
    };
  }

  describe() {
    const { loss, delay, rate, frames, freezes } = this.measure();
    return `${(loss * 100).toFixed(1)}% of packets lost, ${delay.toFixed(0)} ms round trip, ${rate.toFixed(1)} Mbit/s, ${frames.toFixed(0)} frames/s, ${freezes} freezes`;
  }

  /** Takes what the page on the device tells about itself. */
  hear(message) {
    let told;
    try { told = JSON.parse(message); } catch { return; }
    const number = (value) => (Number.isFinite(value) ? Math.round(value) : 0);
    const limits = { none: 'no limit', cpu: 'limited by its processor', bandwidth: 'limited by the network' };
    this.device = `${number(told?.frames)} frames/s, ${limits[told?.limit] ?? 'unknown limit'}`;
    if (told?.offline) this.note('the device was without a network', true);
    if (number(told?.paused)) this.note(`iOS paused the page for ${number(told.paused)} s`, true);
  }

  /** The device has stopped answering. `offline`: this PC has no network. */
  silent(offline) {
    this.cuts += 1;
    this.offline = offline;
    this.wasWeak = this.weak;
    this.note(`no signal from the device; before: ${this.describe()}${offline ? '; this PC has no network' : ''}`, true);
  }

  back(seconds) {
    this.samples = [];
    this.note(`the signal is back after ${seconds.toFixed(0)} s`);
  }

  /** Name of the text that explains a lost connection. */
  cause() {
    if (this.offline) return 'lostOffline';
    return this.wasWeak ? 'lostWeak' : 'lost';
  }

  close(reason) {
    const minutes = (performance.now() - this.start) / 60000;
    const reasons = { ended: 'the device stopped', lost: 'the device vanished', lostWeak: 'the connection was weak', lostOffline: 'this PC lost its network', failed: 'could not connect' };
    this.note(`end of sharing after ${minutes.toFixed(1)} min: ${reasons[reason] ?? 'stopped on this PC'}; ${this.cuts} cuts`, reason?.startsWith('lost') || reason === 'failed');
  }
}
