import { Role } from '@typeport/duplex-core';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';

import { TurnScheduler } from '../../../../duplex-transport/test/support/scheduler.js';
import { ObserverChannel, Position } from '../../tracking.client.generated.js';
import { ack, MemoryDriver, NO_CHECKS, NO_CONNECTION } from '../channel.js';
import { encodeFrame } from '../frames.js';
import { deliverTracking } from '../tracking.js';
import { startTransport } from '../transport.js';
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
