import { ErrorCode } from '@typeport/duplex-core';
import type { Receiver } from '@typeport/duplex-transport';

import { isNativeSocket, type NativeWebSocket, type WebSocketLike } from './socket.js';

// ws can finish decoding messages from the current socket read after pause().
const MAX_PAUSED_MESSAGES = 1024;

export class MessageReader {
  readonly #maxPayload: number;
  readonly #disconnect: (reason: ErrorCode) => void;
  readonly #messages: Uint8Array[] = [];
  #socket: NativeWebSocket | undefined;
  #bytes = 0;
  #paused = false;
  #end: (() => void) | undefined;
  #receiver: Receiver | undefined;

  constructor(maxPayload: number, disconnect: (reason: ErrorCode) => void) {
    this.#maxPayload = maxPayload;
    this.#disconnect = disconnect;
  }

  get paused(): boolean {
    return this.#paused;
  }

  start(receiver: Receiver, socket: WebSocketLike): void {
    this.#receiver = receiver;
    this.#socket = isNativeSocket(socket) ? socket : undefined;
    // Browser sockets cannot pause. Deliver each message so channel limits still apply.
    if (!this.#socket) this.#paused = false;
    socket.addEventListener('message', this.receive);
    if (this.#paused || !this.#receiver) return;
    this.#socket?.resume();
  }

  readonly receive = ({ data }: { data: unknown }): void => {
    if (!this.#receiver || !(data instanceof ArrayBuffer)) return;
    if (data.byteLength > this.#maxPayload) return this.#disconnect(ErrorCode.Overload);

    const batch = new Uint8Array(data);

    if (!this.#paused && this.#messages.length === 0) return this.#receiver.receive(batch);
    if (this.#bytes + batch.length > this.#maxPayload || this.#messages.length === MAX_PAUSED_MESSAGES)
      return this.#disconnect(ErrorCode.Overload);
    this.#bytes += batch.length;
    this.#messages.push(batch);
  };

  pause(): void {
    if (this.#receiver && !this.#socket) return;
    this.#paused = true;
    this.#socket?.pause();
  }

  finish(end: () => void): void {
    if (!this.#paused && this.#messages.length === 0) return end();
    this.#end = end;
  }

  resume(): void {
    if (!this.#paused) return;
    this.#paused = false;

    const errors: unknown[] = [];

    // Nothing else would deliver the remaining messages or the end after an error, so throw the first one last.
    while (!this.#paused && this.#messages.length > 0) {
      const batch = this.#messages.shift()!;

      this.#bytes -= batch.length;
      try {
        this.#receiver?.receive(batch);
      } catch (error) {
        errors.push(error);
      }
    }

    try {
      if (!this.#paused) this.#continue();
    } catch (error) {
      errors.push(error);
    }

    if (errors.length > 0) throw errors[0];
  }

  #continue(): void {
    if (this.#end) return this.#end();
    if (!this.#receiver) return;
    this.#socket?.resume();
  }

  dispose(): void {
    this.#receiver = undefined;
    this.#socket = undefined;
    this.#end = undefined;
    this.#messages.length = 0;
    this.#bytes = 0;
    this.#paused = false;
  }
}
