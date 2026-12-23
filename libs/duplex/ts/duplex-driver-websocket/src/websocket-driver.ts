import { Capabilities, Driver, type Receiver } from '@typeport/duplex-core';

export interface WebSocketOptions {
  readonly url: string;

  readonly maxPendingBytes?: number;
  readonly WebSocket?: typeof WebSocket;
}

const MEBIBYTE = 1024 * 1024;
const NORMAL_CLOSURE = 1000;

export class WebSocketDriver extends Driver {
  readonly transport = 'websocket';
  readonly capabilities = Capabilities.CLIENT | Capabilities.PERSISTENT;
  readonly #url: string;
  readonly #maxPendingBytes: number;
  readonly #WebSocket: typeof WebSocket;
  #socket: WebSocket | undefined;
  #pendingBatches: Uint8Array[] = [];
  #pendingBytes = 0;
  #receiver: Receiver | undefined;

  constructor({ url, maxPendingBytes, WebSocket: SocketConstructor }: WebSocketOptions) {
    super();
    this.#url = url;
    this.#maxPendingBytes = maxPendingBytes ?? 16 * MEBIBYTE;
    this.#WebSocket = SocketConstructor ?? globalThis.WebSocket;
  }

  open(receiver: Receiver): () => void {
    this.#stop();

    const socket = new this.#WebSocket(this.#url);

    socket.binaryType = 'arraybuffer';
    this.#socket = socket;
    this.#receiver = receiver;
    socket.onopen = () => {
      this.#pendingBytes = 0;
      for (const batch of this.#pendingBatches.splice(0)) this.send(batch);
    };

    socket.onmessage = ({ data }: MessageEvent) => {
      if (!(data instanceof ArrayBuffer)) return;
      receiver.receive(new Uint8Array(data));
    };

    socket.onclose = () => this.#disconnect(socket);
    socket.onerror = () => this.#disconnect(socket);

    return () => {
      if (this.#socket !== socket) return;
      this.#stop();
    };
  }

  override getQueuedBytes(): number {
    return this.#pendingBytes + (this.#socket?.bufferedAmount ?? 0);
  }

  send(batch: Uint8Array): void {
    const socket = this.#socket;

    if (socket === undefined) return;
    if (socket.readyState !== socket.CONNECTING && socket.readyState !== socket.OPEN) return;
    if (this.getQueuedBytes() + batch.byteLength > this.#maxPendingBytes) {
      this.#disconnect(socket);

      return;
    }

    if (socket.readyState === socket.CONNECTING) {
      this.#pendingBytes += batch.byteLength;
      this.#pendingBatches.push(batch);

      return;
    }

    socket.send(batch as Uint8Array<ArrayBuffer>);
  }

  #disconnect(socket: WebSocket): void {
    if (this.#socket !== socket) return;

    const receiver = this.#receiver;

    this.#stop();
    receiver?.handleDisconnect();
  }

  #stop(): void {
    const socket = this.#socket;

    this.#socket = undefined;
    this.#receiver = undefined;
    this.#pendingBatches = [];
    this.#pendingBytes = 0;
    if (socket === undefined) return;
    socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
    if (socket.readyState !== socket.CONNECTING && socket.readyState !== socket.OPEN) return;
    socket.close(NORMAL_CLOSURE);
  }
}
