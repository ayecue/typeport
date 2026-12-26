import type { DeliveryStatus, DeliveryStrategy, Offer, Selection } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';
import { vi } from 'vitest';

import { Bundle } from '../../src/index.js';
import { FrameEncoder } from '../../src/frame/encoder.js';
import { PROVIDER_ROUTE } from './egress.js';
import { FirstValue } from './first-value.js';
import { createWriter } from './record-capacity.js';

/** Selects its frames in the order of their offers, then runs user code before the selection ends. */
export class InterruptedSelection implements DeliveryStrategy<number, number> {
  readonly deadline = Infinity;
  readonly results: Selection[] = [];
  readonly #frames: symbol[] = [];
  #commitCount = 0;
  interrupt: (() => void) | undefined;

  get isReady(): boolean {
    return this.#frames.length > 0;
  }

  getStats(): number {
    return this.#commitCount;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  offer(offer: Offer): void {
    offer.store((handle) => this.#frames.push(handle));
  }

  advance(): void {}

  select(include: (handle: symbol) => Selection): void {
    for (const handle of [...this.#frames]) {
      const result = include(handle);

      this.results.push(result);
      if (result !== 'accepted') continue;
      this.#frames.splice(this.#frames.indexOf(handle), 1);
      this.#commitCount++;
    }

    this.interrupt?.();
  }

  flush(): void {}

  invalidate(): undefined {
    return undefined;
  }

  release(): void {
    this.#frames.length = 0;
  }
}

export function encodeDelivery(value: number, size = 100): Uint8Array {
  const writer = new BinaryWriter();

  new FrameEncoder(writer).writeRawFrame(0, new Uint8Array(size).fill(value));

  return writer.copyBytes();
}

const MAX_DELIVERY_BYTES = 1024 * 1024;
const MAX_WRITABLE_CHECKS = 100;

interface InterruptedOutput extends ReturnType<typeof createWriter> {
  failure: Error;
  strategy: InterruptedSelection;
  sibling: FirstValue;
  offer(value: number, size?: number): DeliveryStatus;
  offerSibling(value: number): DeliveryStatus;
}

export function createInterruptedOutput(): InterruptedOutput {
  const output = createWriter();
  const { driver, transport, writer } = output;
  const failure = new Error('selection failed');
  const strategy = new InterruptedSelection();
  const sibling = new FirstValue();

  let writableChecks = 0;

  // The test timeout can't end a synchronous loop.
  vi.spyOn(driver, 'isWritable', 'get').mockImplementation(() => {
    if (++writableChecks > MAX_WRITABLE_CHECKS) throw new Error('A flush without progress kept running');

    return true;
  });
  strategy.interrupt = () => {
    throw failure;
  };

  transport.registerStrategy(strategy);
  transport.registerStrategy(sibling);
  writer.bindDelivery(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, MAX_DELIVERY_BYTES);
  writer.bindDelivery(PROVIDER_ROUTE, 2, Bundle.COMMON, FirstValue, MAX_DELIVERY_BYTES);

  const offer = (value: number, size?: number) =>
    writer.offerDelivery(PROVIDER_ROUTE, 1, value, encodeDelivery(value, size));
  const offerSibling = (value: number) => writer.offerDelivery(PROVIDER_ROUTE, 2, value, encodeDelivery(value));

  return { ...output, failure, strategy, sibling, offer, offerSibling };
}
