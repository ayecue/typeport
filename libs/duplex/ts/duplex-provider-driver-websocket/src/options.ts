import type { IncomingMessage } from 'node:http';

import type { Transport } from '@typeport/duplex-transport';
import { WebSocketLimits, type WebSocketConnectionOptions } from '@typeport/duplex-transport-websocket';

export interface ConnectionScope {
  dispose(): void;
}

export interface WebSocketProviderOptions extends WebSocketConnectionOptions {
  readonly maxPayload: number;
  readonly maxPendingBytes: number;
}

export function resolveLimits({ maxPayload, maxPendingBytes }: WebSocketProviderOptions): WebSocketLimits {
  if (maxPayload === undefined || maxPendingBytes === undefined) throw new TypeError('WebSocket limits are required');

  return new WebSocketLimits({ maxPayload, maxPendingBytes });
}

export interface WebSocketListenerOptions extends WebSocketProviderOptions {
  readonly path: string;
  /** Requests without Origin are allowed. Use '*' to allow any origin. */
  readonly origin: string;
  readonly maxConnections: number;
  readonly configure: (transport: Transport, request: IncomingMessage) => ConnectionScope;
  /** Without a callback, errors go to `handleError` with the `WebSocketListener` as their context. */
  readonly onError?: (error: unknown) => void;
}
