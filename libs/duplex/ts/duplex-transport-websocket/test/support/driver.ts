import { Role } from '@typeport/duplex-core';
import { vi } from 'vitest';
import type { Receiver } from '@typeport/duplex-transport';

import { WebSocketAttachment, WebSocketDriver } from '../../src/index.js';

export class BrowserSocket {
  readyState = 1;
  bufferedAmount = 0;
  binaryType = '';
  readonly #events = new EventTarget();
  readonly addEventListener: WebSocket['addEventListener'] = this.#events.addEventListener.bind(this.#events);
  readonly removeEventListener: WebSocket['removeEventListener'] = this.#events.removeEventListener.bind(this.#events);
  readonly send = vi.fn<(_batch: Uint8Array, finish?: (error?: Error) => void) => void>();

  open(): void {
    this.readyState = 1;
    this.#events.dispatchEvent(new Event('open'));
  }

  deliver(data: unknown): void {
    this.#events.dispatchEvent(new MessageEvent('message', { data }));
  }

  close(): void {
    this.readyState = 3;
    this.#events.dispatchEvent(new CloseEvent('close', { wasClean: true }));
  }
}

export class Socket extends BrowserSocket {
  readonly pause = vi.fn<() => void>();
  readonly resume = vi.fn<() => void>();
  readonly terminate = vi.fn(() => this.close());
}

export const client = new WebSocketAttachment(Role.Client);
export const provider = new WebSocketAttachment(Role.Provider);

export function createReceiver() {
  return {
    receive: vi.fn<Receiver['receive']>(),
    completeWrite: vi.fn<(sequence: number) => void>(),
    handleDisconnect: vi.fn<Receiver['handleDisconnect']>(),
    handleEndOfStream: vi.fn<() => void>()
  };
}

export function prepareDriver<T extends BrowserSocket = Socket>(socket: T = new Socket() as unknown as T) {
  const driver = new WebSocketDriver(socket, [client, provider], { maxPendingBytes: 16, maxPayload: 16 });

  return { socket, driver, receiver: createReceiver() };
}
