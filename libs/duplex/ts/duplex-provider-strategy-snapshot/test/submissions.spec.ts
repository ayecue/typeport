import { DeliveryStatus } from '@typeport/duplex-strategy';
import { describe, afterEach, beforeEach, expect, it } from 'vitest';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Location, Status, TrackerChannel } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import {
  CONNECTION,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createTracker, deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { limits, options } from '@typeport/duplex-test-support/harness/snapshot-options';
import { ProviderSnapshotBinder, SnapshotStrategy } from '../src/index.js';

describe('provider snapshot submissions', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it.each([true, false])(
    'should validate provider submissions and retain the previous value %s',
    async (skipValidation) => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver);
      const tracker = new TrackerChannel(transport, { ...NO_CHECKS, skipValidation });

      transport.registerStrategy(new SnapshotStrategy(limits));
      deliverTracking(driver, Role.Client, NO_CONNECTION, open());
      await settle();

      const binding = ProviderSnapshotBinder.bind(tracker, Status, options);
      const update = new Status({ entityId: 7, text: 'first' });

      expect(binding.submit(update)).toBe(DeliveryStatus.Stored);

      const before = transport.getDeliveryStats(SnapshotStrategy);

      expect(() => binding.submit(new Status({ entityId: 7, text: '' }))).toThrow();
      // @ts-expect-error The selected binding accepts Status only.
      expect(() => binding.submit(new Location({ entityId: 7, x: 1, y: 1 }))).toThrow();
      expect(transport.getDeliveryStats(SnapshotStrategy)).toEqual(before);
      driver.disconnect();
    }
  );

  it('should revoke every operation when the connection ID is reused', async () => {
    const { driver, transport, tracker } = await createTracker();

    transport.registerStrategy(new SnapshotStrategy(limits));

    const sender = tracker.getProviderSender();
    const first = ProviderSnapshotBinder.bind(tracker, Status, options);
    const update = new Status({ entityId: 7, text: 'first' });

    first.submit(update);
    deliverTracking(driver, Role.Client, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    deliverTracking(driver, Role.Client, NO_CONNECTION, open(2));
    await settle();
    expect(tracker.connection).toBe(sender.connection);
    expect(transport.getDeliveryStats(SnapshotStrategy)?.pendingBytes).toBe(0);
    expect(() => sender.bind(Location, SnapshotStrategy, options)).toThrow();

    const current = ProviderSnapshotBinder.bind(tracker, Status, options);

    current.submit(update);
    expect(() => first.submit(update)).toThrow();
    expect(first.invalidate(7)).toBe(false);
    first.flush();
    await transport.drain();
    expect(transport.getDeliveryStats(SnapshotStrategy)).toMatchObject({ pendingKeys: 1, committed: 0 });
    current.flush();
    await transport.drain();
    expect(transport.getDeliveryStats(SnapshotStrategy)).toMatchObject({ pendingKeys: 0, committed: 1 });
    driver.disconnect();
  });
});
