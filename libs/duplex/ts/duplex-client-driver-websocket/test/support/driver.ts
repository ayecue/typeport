import { vi } from 'vitest';
import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';
import { WebSocketDriver } from '@typeport/duplex-transport-websocket';

import { webSocketClientAttachment } from '../../src/index.js';

export class FakeSocket {
  readonly #events = new EventTarget();
  readonly addEventListener: WebSocket['addEventListener'] = this.#events.addEventListener.bind(this.#events);
  readonly removeEventListener: WebSocket['removeEventListener'] = this.#events.removeEventListener.bind(this.#events);
  readonly dispatchEvent = this.#events.dispatchEvent.bind(this.#events);
  readyState = 0;
  bufferedAmount = 0;
  binaryType = '';
  sent: Uint8Array[] = [];
  close = vi.fn<() => void>();

  send(batch: Uint8Array): void {
    this.bufferedAmount += batch.byteLength;
    this.sent.push(batch.slice());
  }

  open(): void {
    this.readyState = 1;
    this.dispatchEvent(new Event('open'));
  }
}

export function createDriver(maxPendingBytes = 10) {
  const socket = new FakeSocket();
  const driver = new WebSocketDriver(socket, [webSocketClientAttachment], { maxPendingBytes });

  return { driver, socket };
}

export function createDriverFixture(maxPendingBytes = 10) {
  const { driver, socket } = createDriver(maxPendingBytes);
  const receiver = {
    receive: vi.fn<Receiver['receive']>(),
    handleDisconnect: vi.fn<Receiver['handleDisconnect']>(),
    resumeWrites: vi.fn<() => void>()
  };
  const close = driver.open(receiver);

  return { driver, socket, receiver, close };
}

export class ResponderDriver extends Driver {
  readonly transport = 'memory';
  readonly sent: Uint8Array[] = [];
  #receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.#receiver = receiver;

    return () => {
      this.#receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.sent.push(batch);

    return Submission.UNTRACKED;
  }

  deliver(batch: Uint8Array): void {
    this.#receiver?.receive(batch);
  }
}
