import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { FrameReader } from '@typeport/duplex-transport/endpoint';

import { recordAllocations } from '../support/allocations.js';
import {
  ack,
  CONNECTION,
  createBatch,
  createConnectedProvider,
  createProvider,
  Logger,
  logFrame,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import {
  createFragment,
  encodeDeclaredFrame,
  HEADER_LENGTH,
  REQUEST_ID,
  splitIntoFragments,
  U32_MAX
} from '../support/channel/fragments.js';
import { encode, encodeFrame } from '@typeport/duplex-test-support/harness/frames';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('fragment lengths', () => {
  it.each([
    [FrameKind.Message, CONNECTION, 1024 * 1024],
    [FrameKind.Ping, CONNECTION, U32_MAX],
    [FrameKind.Open, NO_CONNECTION, U32_MAX]
  ])(
    'should allocate for the first fragment instead of the declared length (kind %i, connection %i)',
    async (kind, connection, length) => {
      const { driver } = await createConnectedProvider();
      const MAX_FIRST_FRAGMENT_ALLOCATION = 1024;
      const fragment = createFragment(encodeDeclaredFrame(kind, length, 0), false);
      const batch = encode(createBatch(Role.Client, connection, fragment));

      const lengths = recordAllocations(() => driver.dispatch(batch));

      expect(lengths).toContain(encodeDeclaredFrame(kind, length, 0).length);
      expect(Math.max(...lengths)).toBeLessThan(MAX_FIRST_FRAGMENT_ALLOCATION);
      driver.disconnect();
    }
  );

  it('should read a length beyond 32 bits', () => {
    const head = FrameReader.readHead(encodeDeclaredFrame(FrameKind.Message, U32_MAX, 1, REQUEST_ID));

    expect(head).toEqual({ kind: FrameKind.Message, length: U32_MAX + HEADER_LENGTH, id: REQUEST_ID });
  });

  it('should reject a request with the maximum declared length', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const frame = encodeDeclaredFrame(FrameKind.Message, U32_MAX, 1, REQUEST_ID);

    driver.deliver(Role.Provider, CONNECTION, createFragment(frame, false), createFragment(new Uint8Array(1), true));
    await settle();

    expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
      { kind: FrameKind.Failure, id: REQUEST_ID, code: ErrorCode.Overload }
    ]);
    expect(calculator.closeReason).toBeUndefined();
    driver.disconnect();
  });

  it('should accept an open in single byte fragments after a malformed one', async () => {
    const { driver } = await createProvider();
    const malformed = createFragment(encodeDeclaredFrame(FrameKind.Open, U32_MAX, 0), true);
    const batches = [malformed, ...splitIntoFragments(encodeFrame(open()), HEADER_LENGTH)].map((fragment) =>
      encode(createBatch(Role.Client, NO_CONNECTION, fragment))
    );

    const lengths = recordAllocations(() => {
      for (const batch of batches) driver.dispatch(batch);
    });

    await settle();
    expect(lengths).not.toContain(U32_MAX + HEADER_LENGTH);
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual([ack()]);
    driver.disconnect();
  });

  it('should dispatch a notification in single byte fragments', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();
    const text = 'x'.repeat(1000);

    calculator.use(logger);
    driver.deliver(Role.Provider, CONNECTION, ...splitIntoFragments(encodeFrame(logFrame(text)), HEADER_LENGTH));
    await settle();

    expect(logger.loggedTexts).toEqual([text]);
    driver.disconnect();
  });
});
