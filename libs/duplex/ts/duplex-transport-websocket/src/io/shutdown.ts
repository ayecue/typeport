import { isNativeSocket, type WebSocketLike } from './socket.js';

const NORMAL_CLOSURE = 1000;

export function closeSocket(socket: WebSocketLike, abort: boolean): void {
  if (socket.readyState === 3) return;
  if (isNativeSocket(socket)) {
    // Terminating a connecting ws emits an EventEmitter error on the next tick.
    const ignoreError = () => {};

    const detach = () => {
      socket.removeEventListener('error', ignoreError);
      socket.removeEventListener('close', detach);
    };

    socket.addEventListener('error', ignoreError);
    socket.addEventListener('close', detach);
    if (abort || socket.readyState === 0) return socket.terminate();
    socket.resume();
  }

  if (socket.readyState >= 2) return;
  socket.close(NORMAL_CLOSURE);
}
