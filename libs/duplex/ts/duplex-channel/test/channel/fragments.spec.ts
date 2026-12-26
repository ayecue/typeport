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
} from '../support/channel.js';
import {
  createFragment,
  encodeDeclaredFrame,
  HEADER_LENGTH,
  REQUEST_ID,
  splitIntoFragments,
  U32_MAX
} from '../support/channel/fragments.js';
import { encode, encodeFrame } from '../support/frames.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('fragment lengths', () => {
  it.each([
    [FrameKind.Message, CONNECTION, 1024 * 1024],
    [FrameKind.Ping, CONNECTION, U32_MAX],
    [FrameKind.Open, NO_CONNECTION, U32_MAX]
  ])(
    'should_allocate_for_the_first_fragment_instead_of_the_declared_length (kind %i, connection %i)',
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

  it('should_read_a_length_beyond_32_bits', () => {
    const head = FrameReader.readHead(encodeDeclaredFrame(FrameKind.Message, U32_MAX, 1, REQUEST_ID));

    expect(head).toEqual({ kind: FrameKind.Message, length: U32_MAX + HEADER_LENGTH, id: REQUEST_ID });
  });

  it('should_reject_a_request_with_the_maximum_declared_length', async () => {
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

  it('should_accept_an_open_in_single_byte_fragments_after_a_malformed_one', async () => {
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

  it('should_dispatch_a_notification_in_single_byte_fragments', async () => {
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
