import { onTestFinished } from 'vitest';
import type { ChannelOptions } from '@typeport/duplex-channel';
import type { Transport } from '@typeport/duplex-transport';

import type { WorkerEventType, WorkerLike } from '../../src/index.js';
import { createHost } from './attach.js';
import { PageChannel, Shout } from '@typeport/duplex-test-support/fixtures/echo.client';
import { WorkerRouter } from '@typeport/duplex-test-support/fixtures/echo.provider';
import * as offered from '@typeport/duplex-test-support/fixtures/offered-echo.client';

export const NO_CHECKS: ChannelOptions = { healthCheck: false };

export class Echoer extends WorkerRouter {
  override handleShout(request: Shout): string {
    return request.text;
  }
}

export class OfferedEchoer extends offered.WorkerRouter {
  override handleShout(request: offered.Shout): string {
    return request.text;
  }
}

export class FakeWorker implements WorkerLike {
  readonly scope: MessagePort;
  readonly postedMessages: unknown[] = [];
  readonly #port: MessagePort;
  readonly #events = new EventTarget();
  #listeners = 0;
  terminationState = false;

  constructor() {
    const { port1, port2 } = new MessageChannel();

    this.#port = port1;
    this.scope = port2;
    port1.start();
  }

  get listenerCount(): number {
    return this.#listeners;
  }

  postMessage(message: unknown, transfer?: Transferable[]): void {
    this.postedMessages.push(message instanceof Uint8Array ? message.slice() : message);
    this.#port.postMessage(message, transfer ?? []);
  }

  addEventListener(type: WorkerEventType, listener: (event: Event) => void): void {
    this.#listeners += 1;
    (type === 'message' ? this.#port : this.#events).addEventListener(type, listener);
  }

  removeEventListener(type: WorkerEventType, listener: (event: Event) => void): void {
    this.#listeners -= 1;
    (type === 'message' ? this.#port : this.#events).removeEventListener(type, listener);
  }

  terminate(): void {
    this.terminationState = true;
    this.close();
  }

  fail(message: string): void {
    this.#events.dispatchEvent(Object.assign(new Event('error'), { message }));
  }

  close(): void {
    this.#port.close();
    this.scope.close();
  }
}

export function createFakeWorker(): FakeWorker {
  const worker = new FakeWorker();

  onTestFinished(() => worker.close());

  return worker;
}

export function waitForPort(scope: MessagePort): Promise<MessagePort> {
  return new Promise((resolve) => {
    scope.addEventListener('message', ({ ports }) => resolve(ports[0]!), { once: true });
    scope.start();
  });
}

export function createPageChannel(transport: Transport): PageChannel {
  return new PageChannel(transport, NO_CHECKS);
}

export function createEchoHost(worker: FakeWorker) {
  return createHost(worker, { echo: createPageChannel });
}

const ROUTE_LENGTH = 9;
const UNALIASED_KEY = 0;
const LAST_FRAME = 0x80;

export const CLOSE = 10;

export function parseFrames(batch: Uint8Array): { kind: number; payload: Uint8Array }[] {
  let offset = 0;
  const readVaruint = () => {
    const first = batch[offset++]!;

    if (first < 0x80) return first;

    const tail = Math.clz32(~first & 0xff) - 24;
    let tailVal = 0;

    for (let i = 0; i < tail; i++) {
      tailVal += batch[offset++]! * 2 ** (8 * i);
    }

    if (tail >= 7) return tailVal;

    const payloadBits = 7 - tail;
    const low = first & ((1 << payloadBits) - 1);

    return low + tailVal * 2 ** payloadBits;
  };

  offset++;

  const sliceCount = readVaruint();
  const frames = [];

  for (let slice = 0; slice < sliceCount; slice++) {
    const key = readVaruint();

    if (key % 2 === 1 || key === UNALIASED_KEY) offset += ROUTE_LENGTH;

    const end = slice + 1 === sliceCount ? batch.length : readVaruint() + offset;

    while (offset < end) {
      const kind = batch[offset++]!;
      const length = (kind & LAST_FRAME) === 0 ? readVaruint() : end - offset;

      frames.push({ kind: kind & ~LAST_FRAME, payload: batch.subarray(offset, offset + length) });
      offset += length;
    }
  }

  return frames;
}
