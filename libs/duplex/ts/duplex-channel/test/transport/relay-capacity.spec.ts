import { DeliveryStatus } from '@typeport/duplex-strategy';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Relay } from '@typeport/duplex-relay';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { ChannelError } from '@typeport/duplex-transport';
import { RelayRegistration } from '@typeport/duplex-transport/relay';
import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';

import {
  ack,
  CONNECTION,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encodeFrame } from '@typeport/duplex-test-support/harness/frames';
import { deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { createRelayPingBatch } from '../support/transport/batches.js';
import { createGaugeReader, hasOutputCapacity } from '../support/transport/output.js';
import { BATCH_SIZE, createTwoSliceBatch, KINDS, LIMIT, RELAY_CHANNEL_ID } from '../support/transport/relay.js';
import { Event, ObserverChannel, Position, Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';

describe('relay capacity', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  it.each(['driver', 'strategy'] as const)(
    'should hold a relay reservation against siblings until the %s releases the last byte',
    async (source) => {
      const driver = new MemoryDriver();
      const writable = vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(true);
      const { metrics, readGauges } = createGaugeReader();
      const transport = startTransport(driver, { metrics });
      const observer = new ObserverChannel(transport, NO_CHECKS);
      const limits = { keys: 1, bytes: 4096, updateBytes: 2048 };

      deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
      await settle();
      driver.take();
      transport.registerStrategy(new SnapshotStrategy(limits));
      observer.bindDelivery(Position, SnapshotStrategy, { limits, maxAge: 60_000 });
      observer.submitDelivery(new Position({ entityId: 1, text: 'x'.repeat(1000) }));
      writable.mockReturnValue(false);
      observer.send(new Event({ text: 'ordered' }));

      const { orderedBytes, pendingStrategyBytes } = readGauges();
      const siblingChannelId = RELAY_CHANNEL_ID + 1;
      const siblingBatch = createRelayPingBatch(FrameKind.Ping, siblingChannelId, CONNECTION);
      const relay = Relay.attach(transport, RELAY_CHANNEL_ID, Role.Provider);
      const sibling = Relay.attach(transport, siblingChannelId, Role.Provider);
      const forward = vi.spyOn(RelayRegistration.prototype, 'forward');
      const receipts: string[] = [];

      relay.port.onmessage = () => receipts.push('relay');
      sibling.port.onmessage = () => receipts.push('sibling');
      try {
        expect(orderedBytes).toBeGreaterThan(0);
        expect(pendingStrategyBytes).toBeGreaterThan(1000);
        expect(siblingBatch.byteLength).toBeLessThan(BATCH_SIZE);

        // One byte short of the whole batch, but enough for its first slice or for the sibling's batch.
        driver.queuedBytes = LIMIT - pendingStrategyBytes - orderedBytes - BATCH_SIZE + 1;
        relay.port.postMessage(createTwoSliceBatch());
        await vi.waitFor(() => expect(readGauges().reservedBytes).toBe(BATCH_SIZE));
        sibling.port.postMessage(siblingBatch);
        await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(2));
        driver.resumeWrites();
        await settle();
        expect(hasOutputCapacity(transport)).toBe(false);
        expect(() => observer.send(new Event({ text: 'refused' }))).toThrow(ChannelError.reject(ErrorCode.Overload));
        expect(readGauges()).toMatchObject({
          orderedBytes,
          pendingStrategyBytes,
          reservedBytes: BATCH_SIZE,
          waitingForCapacity: true
        });

        if (source === 'driver') {
          driver.queuedBytes--;
          driver.resumeWrites();
        } else
          expect(observer.submitDelivery(new Position({ entityId: 1, text: 'x'.repeat(999) }))).toBe(
            DeliveryStatus.Replaced
          );

        // Both batches fit once the reserved one is written, since the output counts frames without batch headers.
        const relayedBytes = [...KINDS, FrameKind.Ping as const].reduce(
          (size, kind) => size + encodeFrame({ kind }).byteLength,
          0
        );

        await vi.waitFor(() => expect(readGauges().orderedBytes).toBe(orderedBytes + relayedBytes));
        expect(readGauges().reservedBytes).toBe(0);
        expect(driver.postedBatches).toEqual([]);
        expect(receipts).toEqual([]);

        driver.queuedBytes = 0;
        writable.mockReturnValue(true);
        driver.resumeWrites();
        await vi.waitFor(() => expect(receipts).toEqual(['relay', 'sibling']));
        expect(driver.take()).toEqual([
          {
            channel: Tracking.channelId,
            from: Role.Client,
            connection: CONNECTION,
            frames: [expect.objectContaining({ kind: FrameKind.Message, typeId: Event.id })]
          },
          {
            channel: RELAY_CHANNEL_ID,
            from: Role.Provider,
            connection: CONNECTION,
            frames: KINDS.map((kind) => ({ kind }))
          },
          {
            channel: siblingChannelId,
            from: Role.Provider,
            connection: CONNECTION,
            frames: [{ kind: FrameKind.Ping }]
          }
        ]);
        expect(readGauges()).toMatchObject({ orderedBytes: 0, reservedBytes: 0, waitingForCapacity: false });
        expect(hasOutputCapacity(transport)).toBe(true);
      } finally {
        driver.disconnect();
        relay.port.close();
        sibling.port.close();
      }
    }
  );
});
