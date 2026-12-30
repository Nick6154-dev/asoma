'use strict';

/**
 * Encrypts the messages that go through the public page. Used by both sides:
 * the PC creates the link and the device reads it from the QR code.
 *
 * Whoever carries the messages can neither read them nor replace them.
 */
const Secret = {
  LINK: /^#([\w-]{22})\.([\w-]{43})$/,

  /** Returns a new room and key, as they appear after `#`. */
  create() {
    return { room: toText(random(16)), key: toText(random(32)) };
  },

  /** `kind` says who wrote it, so a message cannot be returned to its author. */
  async seal(key, kind, text) {
    const iv = random(12);
    const sealed = await crypto.subtle.encrypt(parameters(iv, kind), await load(key), new TextEncoder().encode(text));
    const message = new Uint8Array(iv.length + sealed.byteLength);
    message.set(iv);
    message.set(new Uint8Array(sealed), iv.length);
    return message;
  },

  /** Fails if the message was altered or has another key or kind. */
  async open(key, kind, message) {
    const bytes = new Uint8Array(message);
    const text = await crypto.subtle.decrypt(parameters(bytes.slice(0, 12), kind), await load(key), bytes.slice(12));
    return new TextDecoder().decode(text);
  },
};

const random = (length) => crypto.getRandomValues(new Uint8Array(length));
const parameters = (iv, kind) => ({ name: 'AES-GCM', iv, additionalData: new TextEncoder().encode(kind) });
const load = (key) => crypto.subtle.importKey('raw', toBytes(key), 'AES-GCM', false, ['encrypt', 'decrypt']);
const toText = (bytes) => btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
const toBytes = (text) => Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (char) => char.charCodeAt(0));
