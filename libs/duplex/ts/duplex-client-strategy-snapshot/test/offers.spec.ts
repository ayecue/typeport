import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { Echo, Event, ObserverChannel, Position } from '../../duplex-channel/test/tracking.client.generated.js';
import { Position as ForeignPosition } from '../../duplex-channel/test/tracking.provider.generated.js';
import {
  ack,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../../duplex-channel/test/support/channel.js';
import { deliverTracking } from '../../duplex-channel/test/support/tracking.js';
import { startTransport } from '../../duplex-channel/test/support/transport.js';
import { CallbackCodec } from '../../duplex-channel/test/support/callback-codec.js';
import { limits, options } from '../../duplex-strategy-snapshot/test/support/options.js';
import { ClientSnapshots, Snapshots } from '../src/index.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

it.each([true, false])('should_validate_client_offers_and_retain_the_previous_value_%s', async (skipValidation) => {
  const driver = new MemoryDriver();
  const transport = startTransport(driver);
  const observer = new ObserverChannel(transport, { ...NO_CHECKS, skipValidation });

  transport.registerStrategy(new Snapshots(limits));
  expect(() => ClientSnapshots.bind(observer, Position, options)).toThrow();
  deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
  await settle();
  // @ts-expect-error An ordered event has no key.
  expect(() => ClientSnapshots.bind(observer, Event, options)).toThrow();
  // @ts-expect-error A request always requires ordered output.
  expect(() => ClientSnapshots.bind(observer, Echo, options)).toThrow();
  expect(() => ClientSnapshots.bind(observer, ForeignPosition, options)).toThrow();

  const binding = ClientSnapshots.bind(observer, Position, options);

  expect(binding.offer(new Position({ entityId: 7, text: 'first' }))).toBe('stored');

  const before = transport.getDeliveryStats(Snapshots);

  expect(() => binding.offer(new Position({ entityId: 7, text: '' }))).toThrow();
  expect(() => binding.offer(new ForeignPosition({ entityId: 7, text: 'foreign' }))).toThrow();
  expect(transport.getDeliveryStats(Snapshots)).toEqual(before);
  expect(binding.invalidate(7)).toBe(true);
  observer.close();
  expect(() => binding.offer(new Position({ entityId: 7, text: 'stale' }))).toThrow();
});

it('should_reject_a_new_key_before_encoding_when_full_and_allow_a_replacement', async () => {
  const driver = new MemoryDriver();
  const transport = startTransport(driver);
  const codec = new CallbackCodec();
  const observer = new ObserverChannel(transport, { ...NO_CHECKS, codec });

  transport.registerStrategy(new Snapshots(limits));
  deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
  await settle();

  const binding = ClientSnapshots.bind(observer, Position, options);
  const update = new Position({ entityId: 1, text: 'first' });

  binding.offer(update);
  driver.queuedBytes = 16 << 20;

  const encode = vi.spyOn(codec, 'encodeMessage');

  expect(() => binding.offer(new Position({ entityId: 2, text: 'second' }))).toThrow(
    ChannelError.reject(ErrorCode.Overload)
  );
  expect(encode).not.toHaveBeenCalled();
  expect(binding.offer(update)).toBe('replaced');
  driver.queuedBytes = 0;
  driver.resumeWrites();
  binding.flush();
  await transport.drain();
  expect(encode).toHaveBeenCalledOnce();
  expect(transport.getDeliveryStats(Snapshots)?.committed).toBe(1);
  driver.disconnect();
});
