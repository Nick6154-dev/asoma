// Introduces a phone or tablet to a PC that shows its QR code.
//
// Both send one encrypted message through here. The key travels in the part of
// the link after `#`, which browsers never send, so this program cannot read
// the messages. The video goes straight from one device to the other.

import { DurableObject } from 'cloudflare:workers';

const ROOM = /^\/room\/([\w-]{22})\/(pc|device)$/;
const MAX_MESSAGE_BYTES = 64 * 1024;
const MAX_DEVICE_MESSAGES = 4;

// The page knows these numbers too: see page.js and relay.js.
const REPLACED = 4409;
const NO_PC = 4404;

export default {
  fetch(request, env) {
    const match = ROOM.exec(new URL(request.url).pathname);
    if (!match) return new Response(null, { status: 404 });
    if (request.headers.get('Upgrade') !== 'websocket') return new Response(null, { status: 426 });
    return env.ROOMS.getByName(match[1]).fetch(request);
  },
};

/** One PC and one device. It stores nothing. */
export class Room extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    // Answered without waking the object, so an open window costs nothing.
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair('ping', 'pong'));
  }

  fetch(request) {
    const [, , role] = ROOM.exec(new URL(request.url).pathname);
    const [client, server] = Object.values(new WebSocketPair());
    for (const previous of this.ctx.getWebSockets(role)) previous.close(REPLACED, 'replaced');
    this.ctx.acceptWebSocket(server, [role]);
    server.serializeAttachment(0);
    if (role === 'device' && !this.ctx.getWebSockets('pc').length) server.close(NO_PC, 'no pc');
    return new Response(null, { status: 101, webSocket: client });
  }

  webSocketMessage(socket, message) {
    if (typeof message === 'string') return socket.close(1003, 'binary only');
    if (message.byteLength > MAX_MESSAGE_BYTES) return socket.close(1009, 'too large');
    const [role] = this.ctx.getTags(socket);
    if (role === 'device') {
      const count = socket.deserializeAttachment() + 1;
      if (count > MAX_DEVICE_MESSAGES) return socket.close(1008, 'too many messages');
      socket.serializeAttachment(count);
    }
    for (const other of this.ctx.getWebSockets(role === 'pc' ? 'device' : 'pc')) other.send(message);
  }
}
