import { DeliveryStatus } from '@typeport/duplex-strategy';
import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { Echo, Event, ObserverChannel, Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { Position as ForeignPosition } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import {
  ack,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';
import { limits, options } from '@typeport/duplex-test-support/harness/snapshot-options';
import { ClientSnapshotBinder, SnapshotStrategy } from '../src/index.js';

describe('client snapshot submissions', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it.each([true, false])(
    'should validate client submissions and retain the previous value %s',
    async (skipValidation) => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver);
      const observer = new ObserverChannel(transport, { ...NO_CHECKS, skipValidation });

      transport.registerStrategy(new SnapshotStrategy(limits));
      expect(() => ClientSnapshotBinder.bind(observer, Position, options)).toThrow();
      deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
      await settle();
      // @ts-expect-error An ordered event has no key.
      expect(() => ClientSnapshotBinder.bind(observer, Event, options)).toThrow();
      // @ts-expect-error A request always requires ordered output.
      expect(() => ClientSnapshotBinder.bind(observer, Echo, options)).toThrow();
      expect(() => ClientSnapshotBinder.bind(observer, ForeignPosition, options)).toThrow();

      const binding = ClientSnapshotBinder.bind(observer, Position, options);

      expect(binding.submit(new Position({ entityId: 7, text: 'first' }))).toBe(DeliveryStatus.Stored);

      const before = transport.getDeliveryStats(SnapshotStrategy);

      expect(() => binding.submit(new Position({ entityId: 7, text: '' }))).toThrow();
      expect(() => binding.submit(new ForeignPosition({ entityId: 7, text: 'foreign' }))).toThrow();
      expect(transport.getDeliveryStats(SnapshotStrategy)).toEqual(before);
      expect(binding.invalidate(7)).toBe(true);
      observer.close();
      expect(() => binding.submit(new Position({ entityId: 7, text: 'stale' }))).toThrow();
    }
  );

  it('should reject a new key before encoding when full and allow a replacement', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const codec = new CallbackCodec();
    const observer = new ObserverChannel(transport, { ...NO_CHECKS, codec });

    transport.registerStrategy(new SnapshotStrategy(limits));
    deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
    await settle();

    const binding = ClientSnapshotBinder.bind(observer, Position, options);
    const update = new Position({ entityId: 1, text: 'first' });

    binding.submit(update);
    driver.queuedBytes = 16 << 20;

    const encode = vi.spyOn(codec, 'encodeMessage');

    expect(() => binding.submit(new Position({ entityId: 2, text: 'second' }))).toThrow(
      ChannelError.reject(ErrorCode.Overload)
    );
    expect(encode).not.toHaveBeenCalled();
    expect(binding.submit(update)).toBe(DeliveryStatus.Replaced);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    binding.flush();
    await transport.drain();
    expect(encode).toHaveBeenCalledOnce();
    expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(1);
    driver.disconnect();
  });
});
