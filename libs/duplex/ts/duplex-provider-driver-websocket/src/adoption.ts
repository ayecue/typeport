import type { WebSocket } from 'ws';
import type { Transport } from '@typeport/duplex-transport';

import type { WebSocketProviderOptions } from './options.js';
import { Connection } from './server/connection.js';

export class WebSocketProvider {
  /** The accepting host must enforce origin, path and maxPayload during upgrade and reassembly. */
  static adopt(socket: WebSocket, options: WebSocketProviderOptions): ReturnType<typeof Transport.prepare> {
    if (arguments.length > 2) throw new TypeError('Expected the transport options in options.transport');

    return Connection.prepare(socket, options);
  }
}
