import { FrameKind } from '@typeport/duplex-core/wire';
import { vi } from 'vitest';

import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { MemoryDriver, NO_CHECKS, settle } from '@typeport/duplex-test-support/harness/channel';
import type { TestFrame } from '@typeport/duplex-test-support/harness/frames';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { takeFrames } from './frames.js';

export const MAX_BUFFERED_BYTES = 16 * 1024 * 1024;
export const CAPACITY_RETRY_MS = 10;

export class StalledDriver extends MemoryDriver {
  isStalled = true;

  override submit(batch: Uint8Array, sequence: number) {
    const outcome = super.submit(batch, sequence);

    if (this.isStalled) this.queuedBytes += batch.byteLength;

    return outcome;
  }

  resumePeer(): void {
    this.isStalled = false;
    this.queuedBytes = 0;
  }
}

export class DeferredSummer extends provider.CalculatorRouter {
  resolveSum: ((sum: bigint) => void) | undefined;

  override handleSum(): Promise<bigint> {
    return new Promise((resolve) => {
      this.resolveSum = resolve;
    });
  }
}

export async function createStalledProvider(capacity: number) {
  const driver = new StalledDriver();
  const calculator = new provider.CalculatorChannel(startTransport(driver), NO_CHECKS);

  await settle();
  driver.take();
  driver.queuedBytes = MAX_BUFFERED_BYTES - capacity;

  return { driver, calculator };
}

export function takeNonListenFrames(driver: MemoryDriver): TestFrame[] {
  return takeFrames(driver).filter((frame) => frame.kind !== FrameKind.Listen);
}

export async function advanceToRetry(): Promise<void> {
  await vi.advanceTimersByTimeAsync(CAPACITY_RETRY_MS);
  await settle();
}
