import { Role } from '@typeport/duplex-core';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';

import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { ObserverChannel, Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ack, MemoryDriver, NO_CHECKS, NO_CONNECTION } from '@typeport/duplex-test-support/harness/channel';
import { encodeFrame } from '@typeport/duplex-test-support/harness/frames';
import { deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { createGaugeReader } from '../transport/output.js';
import { deliveryLimits, frame, manual } from './tracking.js';

export const original = new Position({ entityId: 7, text: 'first' });
export const replacement = new Position({ entityId: 7, text: 'replacement' });
export const originalBytes = encodeFrame(frame(original)).byteLength;

export function createObserver() {
  const driver = new MemoryDriver();
  const scheduler = new TurnScheduler();
  const { metrics, readGauges } = createGaugeReader();
  const transport = startTransport(driver, { scheduler, metrics });
  const observer = new ObserverChannel(transport, NO_CHECKS);

  deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
  scheduler.drainDeferred();
  driver.take();

  return { driver, scheduler, transport, sender: observer.getClientSender(), readGauges };
}

export function createSender() {
  const { driver, scheduler, transport, sender, readGauges } = createObserver();
  const snapshots = new SnapshotStrategy(deliveryLimits);

  transport.registerStrategy(snapshots);
  sender.bind(Position, SnapshotStrategy, { ...manual, limits: { ...deliveryLimits, keys: 1 } });

  return { driver, scheduler, snapshots, sender, readGauges };
}
