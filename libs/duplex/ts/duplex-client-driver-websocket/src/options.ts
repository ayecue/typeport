import type { WebSocketConnectionOptions, WebSocketLike } from '@typeport/duplex-transport-websocket';

export interface WebSocketClientOptions extends WebSocketConnectionOptions {
  readonly url: string;
  readonly WebSocket?: new (url: string) => WebSocketLike;
}
