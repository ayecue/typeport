import { Transport, type TransportOptions } from '@typeport/duplex-transport';
import {
  TransportSettings,
  WebSocketDriver,
  WebSocketLimits,
  type WebSocketConnectionOptions,
  type WebSocketLike
} from '@typeport/duplex-transport-websocket';

import { webSocketClientAttachment } from './attachment.js';
import { Connection } from './connection.js';
import type { WebSocketClientOptions } from './options.js';

export class WebSocketConnector {
  static connect(options: WebSocketClientOptions): ReturnType<typeof Transport.prepare> {
    if (arguments.length > 1) throw new TypeError('Expected the transport options in options.transport');

    const transport = TransportSettings.read(options);
    const { url, WebSocket: Socket = globalThis.WebSocket } = options;
    const limits = new WebSocketLimits(options);
    const destination = new URL(url);

    if (
      (destination.protocol !== 'ws:' && destination.protocol !== 'wss:') ||
      destination.username ||
      destination.password ||
      destination.href.includes('#')
    )
      throw new TypeError('Expected a ws: or wss: URL without credentials or fragment');

    const connection = new Connection(Socket, destination.href, limits.maxPayload);

    return WebSocketConnector.#prepare(new WebSocketDriver(connection, [webSocketClientAttachment], limits), transport);
  }

  static adopt(socket: WebSocketLike, options: WebSocketConnectionOptions = {}): ReturnType<typeof Transport.prepare> {
    if (arguments.length > 2) throw new TypeError('Expected the transport options in options.transport');

    const transport = TransportSettings.read(options);

    return WebSocketConnector.#prepare(new WebSocketDriver(socket, [webSocketClientAttachment], options), transport);
  }

  static #prepare(driver: WebSocketDriver, transport: TransportOptions): ReturnType<typeof Transport.prepare> {
    try {
      return Transport.prepare(driver, transport);
    } catch (error) {
      driver.dispose();
      throw error;
    }
  }
}
