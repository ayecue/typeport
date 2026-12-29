import {
  type DeliveryStatus,
  type DeliveryStrategy,
  type DeliverySubmission,
  Selection
} from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';
import { vi } from 'vitest';

import { Bundle } from '../../src/index.js';
import { FrameEncoder } from '../../src/frame/encoder.js';
import { PROVIDER_ROUTE } from './egress.js';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { createWriter } from './record-capacity.js';

/** Selects its frames in submission order, then runs user code before the selection ends. */
export class InterruptedSelection implements DeliveryStrategy<number, number> {
  readonly deadline = Infinity;
  readonly results: Selection[] = [];
  readonly #frames: symbol[] = [];
  #commitCount = 0;
  interrupt: ((include: (handle: symbol) => Selection) => void) | undefined;

  get isReady(): boolean {
    return this.#frames.length > 0;
  }

  getStats(): number {
    return this.#commitCount;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    submission.store((handle) => this.#frames.push(handle));
  }

  advance(): void {}

  select(include: (handle: symbol) => Selection): void {
    for (const handle of [...this.#frames]) {
      const result = include(handle);

      this.results.push(result);
      if (result !== Selection.Accepted) continue;
      this.#frames.splice(this.#frames.indexOf(handle), 1);
      this.#commitCount++;
    }

    this.interrupt?.(include);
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
  submit(value: number, size?: number): DeliveryStatus;
  submitSibling(value: number): DeliveryStatus;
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

  const submit = (value: number, size?: number) =>
    writer.submitDelivery(PROVIDER_ROUTE, 1, value, encodeDelivery(value, size));
  const submitSibling = (value: number) => writer.submitDelivery(PROVIDER_ROUTE, 2, value, encodeDelivery(value));

  return { ...output, failure, strategy, sibling, submit, submitSibling };
}
