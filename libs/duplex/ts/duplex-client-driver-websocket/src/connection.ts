import {
  isNativeSocket,
  type NativeWebSocket,
  type WebSocketFactory,
  type WebSocketLike
} from '@typeport/duplex-transport-websocket';

type SocketConstructor = new (url: string) => WebSocketLike;
type NativeConstructor = new (url: string, options: { maxPayload: number }) => NativeWebSocket;

export class Connection implements WebSocketFactory {
  readonly native: boolean;
  readonly createSocket: () => WebSocketLike;

  constructor(Socket: SocketConstructor, url: string, maxPayload: number) {
    if (typeof Socket !== 'function') throw new TypeError('Expected a WebSocket constructor');
    if (Connection.#isNative(Socket)) {
      this.native = true;
      this.createSocket = () => new Socket(url, { maxPayload });
    } else {
      this.native = false;
      this.createSocket = () => new Socket(url);
    }
  }

  static #isNative(Socket: SocketConstructor): Socket is SocketConstructor & NativeConstructor {
    return isNativeSocket(Socket.prototype);
  }
}
