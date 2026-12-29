import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ProviderChannel } from '@typeport/duplex-provider';
import { ChannelError, type Transport } from '@typeport/duplex-transport';
import { vi } from 'vitest';

import { ReleaseHook } from '@typeport/duplex-test-support/harness/release-hook';
import type { ChannelOptions } from '../../../src/index.js';
import { Calculation, CalculationPeer, Sum } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { Location } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import {
  createMemoryTransport,
  type Delayer,
  type MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  settle
} from '@typeport/duplex-test-support/harness/channel';
import type { TestFrame } from '@typeport/duplex-test-support/harness/frames';
import { FullBatch } from '../full-batch.js';

// Calculation has no keyed provider notification. Location occupies the next provider message ID.
const protocol = {
  ...Calculation,
  messages: [[...Calculation.messages[Role.Client], Location], Calculation.messages[Role.Provider]]
} as const;

class TeardownProvider extends ProviderChannel<typeof Calculation | typeof protocol, CalculationPeer.Calculator> {
  readonly #transport: Transport;

  constructor(transport: Transport, options: ChannelOptions) {
    super(transport, protocol, CalculationPeer.Calculator, options);
    this.#transport = transport;
  }

  bindReleaseHook(interrupt: () => void): void {
    this.#transport.registerStrategy(new ReleaseHook(interrupt));
    this.getProviderSender().bind(Location, ReleaseHook, 80);
  }
}

export async function createTeardownProvider(options: ChannelOptions = NO_CHECKS) {
  const { driver, transport } = createMemoryTransport();
  const calculator = new TeardownProvider(transport, options);

  await settle();
  driver.take();
  driver.deliver(Role.Provider, NO_CONNECTION, open());
  await settle();
  driver.take();

  return { driver, transport, calculator };
}

export function oldEnd(): ChannelError {
  return ChannelError.createChannelEnd(ErrorCode.Denial);
}

export function flush(): Promise<unknown> {
  return vi.advanceTimersByTimeAsync(0);
}

export function sumFrame(id: number): TestFrame {
  return { kind: FrameKind.Message, typeId: Sum.id, id, body: '' };
}

export function takeFrames(driver: MemoryDriver): TestFrame[] {
  return driver.take().flatMap(({ channel, frames }) => (channel === FullBatch.CHANNEL_ID ? [] : frames));
}

/** Runs the code in the first teardown step that can run user code, or in the last one. */
export function interruptTeardown(
  step: string,
  calculator: TeardownProvider,
  delayer: Delayer,
  interrupt: () => void
): void {
  if (step === 'release') calculator.bindReleaseHook(interrupt);
  else delayer.delayedRequests[0]!.signal.addEventListener('abort', interrupt);
}
