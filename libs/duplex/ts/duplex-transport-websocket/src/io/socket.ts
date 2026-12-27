interface SocketEventMap {
  open: unknown;
  message: { readonly data: unknown };
  error: { readonly error?: unknown };
  close: { readonly wasClean: boolean };
}

export interface WebSocketLike {
  readonly readyState: number;
  readonly bufferedAmount: number;
  binaryType: string;
  send(batch: Uint8Array<ArrayBuffer>): void;
  close(code?: number): void;
  addEventListener<K extends keyof SocketEventMap>(type: K, callback: (event: SocketEventMap[K]) => void): void;
  removeEventListener<K extends keyof SocketEventMap>(type: K, callback: (event: SocketEventMap[K]) => void): void;
}

export interface WebSocketFactory {
  readonly native: boolean;
  createSocket(): WebSocketLike;
}

/** The ws API provides a callback after local transmission, unlike the browser API. */
export interface NativeWebSocket extends WebSocketLike {
  send(batch: Uint8Array<ArrayBuffer>, complete?: (error?: Error) => void): void;
  pause(): void;
  resume(): void;
  terminate(): void;
}

export function isNativeSocket(socket: WebSocketLike | undefined): socket is NativeWebSocket {
  return (
    socket !== undefined &&
    'terminate' in socket &&
    typeof socket.terminate === 'function' &&
    'pause' in socket &&
    typeof socket.pause === 'function' &&
    'resume' in socket &&
    typeof socket.resume === 'function'
  );
}
