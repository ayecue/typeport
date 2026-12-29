import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { ControlledBuilder } from '../support/builder.js';
import {
  addFrame,
  CONNECTION,
  createConnectedProvider,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { MAX_BUFFERED_BYTES } from '../support/channel/capacity.js';
import { FullBatch } from '../support/full-batch.js';

describe('response construction', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should release the build slot of a request cancelled while acquiring it', async () => {
    const { driver, transport, calculator } = await createConnectedProvider();
    const builder = new ControlledBuilder();
    const submit = driver.submit.bind(driver);

    calculator.use(builder);
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), addFrame(1, 3n, 4n));
    await vi.advanceTimersByTimeAsync(0);

    const UNKNOWN_TYPE = 9999;

    // The deferred rejection is written before the slot is acquired, and fills the batch.
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Message, typeId: UNKNOWN_TYPE, id: 9, body: '' });
    driver.queuedBytes = 0;
    FullBatch.prepare(transport, Role.Provider);
    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const outcome = submit(batch, sequence);

      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });

      return outcome;
    });
    builder.starts[0]!();
    expect(builder.builtCount).toBe(0);
    await vi.advanceTimersByTimeAsync(0);

    builder.starts[1]!();
    await vi.advanceTimersByTimeAsync(0);
    expect(builder.builtCount).toBe(1);

    const frames = driver.take().flatMap((batch) => (batch.connection === CONNECTION ? batch.frames : []));

    expect(frames).toMatchObject([
      { kind: FrameKind.Failure, id: 9 },
      { kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation },
      { kind: FrameKind.ResponseEnd, id: 1 }
    ]);
    driver.disconnect();
  });
});
