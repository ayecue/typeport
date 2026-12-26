import { afterEach, beforeEach, expect, it } from 'vitest';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Location, Status, TrackerChannel } from '../../duplex-channel/test/tracking.provider.generated.js';
import {
  CONNECTION,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../../duplex-channel/test/support/channel.js';
import { createTracker, deliverTracking } from '../../duplex-channel/test/support/tracking.js';
import { startTransport } from '../../duplex-channel/test/support/transport.js';
import { limits, options } from '../../duplex-strategy-snapshot/test/support/options.js';
import { ProviderSnapshots, Snapshots } from '../src/index.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

it.each([true, false])('should_validate_provider_offers_and_retain_the_previous_value_%s', async (skipValidation) => {
  const driver = new MemoryDriver();
  const transport = startTransport(driver);
  const tracker = new TrackerChannel(transport, { ...NO_CHECKS, skipValidation });

  transport.registerStrategy(new Snapshots(limits));
  deliverTracking(driver, Role.Client, NO_CONNECTION, open());
  await settle();

  const binding = ProviderSnapshots.bind(tracker, Status, options);
  const update = new Status({ entityId: 7, text: 'first' });

  expect(binding.offer(update)).toBe('stored');

  const before = transport.getDeliveryStats(Snapshots);

  expect(() => binding.offer(new Status({ entityId: 7, text: '' }))).toThrow();
  // @ts-expect-error The selected binding accepts Status only.
  expect(() => binding.offer(new Location({ entityId: 7, x: 1, y: 1 }))).toThrow();
  expect(transport.getDeliveryStats(Snapshots)).toEqual(before);
  driver.disconnect();
});

it('should_revoke_every_operation_when_the_connection_id_is_reused', async () => {
  const { driver, transport, tracker } = await createTracker();

  transport.registerStrategy(new Snapshots(limits));

  const sender = tracker.getProviderSender();
  const first = ProviderSnapshots.bind(tracker, Status, options);
  const update = new Status({ entityId: 7, text: 'first' });

  first.offer(update);
  deliverTracking(driver, Role.Client, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
  deliverTracking(driver, Role.Client, NO_CONNECTION, open(2));
  await settle();
  expect(tracker.connection).toBe(sender.connection);
  expect(transport.getDeliveryStats(Snapshots)?.pendingBytes).toBe(0);
  expect(() => sender.bind(Location, Snapshots, options)).toThrow();

  const current = ProviderSnapshots.bind(tracker, Status, options);

  current.offer(update);
  expect(() => first.offer(update)).toThrow();
  expect(first.invalidate(7)).toBe(false);
  first.flush();
  await transport.drain();
  expect(transport.getDeliveryStats(Snapshots)).toMatchObject({ pendingKeys: 1, committed: 0 });
  current.flush();
  await transport.drain();
  expect(transport.getDeliveryStats(Snapshots)).toMatchObject({ pendingKeys: 0, committed: 1 });
  driver.disconnect();
});
