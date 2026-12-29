import { Role } from '@typeport/duplex-core';
import { BATCH_RECEIVE_TAG } from '@typeport/duplex-local-messaging';
import { Relay } from '@typeport/duplex-relay';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';

import {
  CHANNEL,
  CONNECTION,
  createBatch,
  logFrame,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { createGaugeReader } from '../support/transport/output.js';
import { BoundedDriver } from '../support/transport/record-capacity.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a transport whose driver bounds records', () => {
  it.each(['immediate', 'deferred'] as const)(
    'should acknowledge a relayed batch only after its record is sent (%s completion)',
    async (completion) => {
      const pending = completion === 'deferred';
      const driver = new BoundedDriver(pending);
      const submit = vi.spyOn(driver, 'submit');
      const { metrics, readGauges } = createGaugeReader();
      const transport = startTransport(driver, { metrics });
      const relay = Relay.attach(transport, CHANNEL, Role.Provider);
      const batch = createBatch(Role.Provider, CONNECTION, logFrame('relayed'));
      const events: unknown[] = [];

      onTestFinished(() => {
        driver.disconnect();
        relay.port.close();
      });
      relay.port.onmessage = ({ data }: MessageEvent) => events.push(data);
      relay.port.postMessage(encode(batch));
      await vi.waitFor(() => expect(readGauges().orderedBytes).toBeGreaterThan(0));

      const { orderedBytes } = readGauges();

      driver.resumeWrites();
      await waitForSettlement();
      expect(readGauges()).toMatchObject({ orderedBytes, submittedRecordPending: false });
      expect(submit).not.toHaveBeenCalled();
      expect(driver.postedBatches).toEqual([]);
      expect(events).toEqual([]);

      driver.capacity.available = driver.capacity.limit;
      driver.resumeWrites();
      await settle();
      expect(driver.postedBatches).toHaveLength(1);
      expect(readGauges()).toMatchObject({ orderedBytes: 0, submittedRecordPending: pending });
      if (pending) {
        driver.resumeWrites();
        await waitForSettlement();
        expect(readGauges().submittedRecordPending).toBe(true);
        expect(events).toEqual([]);
        driver.completeWrite();
      }

      await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
      expect(submit).toHaveBeenCalledOnce();
      expect(driver.take()).toEqual([batch]);
      expect(readGauges()).toMatchObject({ orderedBytes: 0, submittedRecordPending: false });
      expect(transport.endReason).toBeUndefined();
    }
  );
});
