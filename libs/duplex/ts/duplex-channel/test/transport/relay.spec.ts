import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '../support/transport.js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { CONNECTION, MemoryDriver, restoreMocksAndTimers, zeroRandomValues } from '../support/channel.js';
import { encodeFrame, encodeSlices } from '../support/frames.js';
import { createObserver } from '../support/tracking.js';
import { Event } from '../tracking.client.generated.js';
import {
  BATCH_SIZE,
  createRelay,
  createTwoSliceBatch,
  KINDS,
  LIMIT,
  RELAY_CHANNEL_ID
} from '../support/transport/relay.js';
import { flushOutput, hasOutputCapacity } from '../support/transport/output.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

it('should_filter_other_routes_and_their_aliases_before_forwarding_a_mixed_batch', async () => {
  const driver = new MemoryDriver();
  const transport = startTransport(driver);
  const relay = Relay.attach(transport, RELAY_CHANNEL_ID, Role.Provider);
  const route = { from: Role.Provider, channel: RELAY_CHANNEL_ID, connection: CONNECTION };
  const ping = encodeFrame({ kind: FrameKind.Ping });
  const pong = encodeFrame({ kind: FrameKind.Pong });
  const received = vi.fn();

  const batch = encodeSlices([
    { alias: 1, route: { ...route, channel: 12 }, bytes: ping },
    { alias: 1, bytes: ping },
    { route: { ...route, from: Role.Client }, bytes: ping },
    { route, bytes: pong }
  ]);

  relay.port.onmessage = received;
  try {
    relay.port.postMessage(batch);
    await vi.waitFor(() => expect(received).toHaveBeenCalledOnce());
    expect(driver.take()).toEqual([{ ...route, frames: [{ kind: FrameKind.Pong }] }]);
  } finally {
    driver.disconnect();
    relay.port.close();
  }
});

it('should_expose_the_relay_port_and_close_without_the_endpoint', async () => {
  const { driver, transport } = await createObserver();
  const relay = Relay.attach(transport, RELAY_CHANNEL_ID, Role.Provider);

  try {
    expect(Reflect.ownKeys(relay).sort()).toEqual(['close', 'port']);
    expect(relay).not.toHaveProperty('completeWrite');
    expect(relay).not.toHaveProperty('receive');
  } finally {
    relay.close(ErrorCode.ClosedChannel);
    relay.port.close();
    driver.disconnect();
  }
});

it('should_validate_relay_channel_id_and_role_before_allocating_a_port', () => {
  const driver = new MemoryDriver();
  const transport = startTransport(driver);
  const open = vi.spyOn(driver, 'open');

  expect(() => Relay.attach(transport, -1, Role.Provider)).toThrow(RangeError);
  expect(() => Relay.attach(transport, 0x1_0000_0000, Role.Provider)).toThrow(RangeError);
  expect(() => Relay.attach(transport, 1.5, Role.Client)).toThrow(RangeError);
  expect(() => Relay.attach(transport, 1, 2 as Role)).toThrow(TypeError);
  expect(open).not.toHaveBeenCalled();
  driver.disconnect();
});

it.each([
  { name: 'enough space', room: 128, queuedBytes: 0 },
  { name: 'exactly enough space', room: BATCH_SIZE + 1, queuedBytes: 1 },
  { name: 'only strategy bytes pending', room: 1, queuedBytes: 0 }
])('should_admit_a_relay_batch_once ($name)', async ({ room, queuedBytes }) => {
  const { driver, relay, events, takeKinds, getPendingBytes } = await createRelay(room);

  driver.queuedBytes = queuedBytes;
  relay.port.postMessage(createTwoSliceBatch());
  await vi.waitFor(() => expect(events).toEqual(['duplex:received']));
  expect(takeKinds()).toEqual(KINDS);
  expect(getPendingBytes()).toBe(LIMIT - room);
  driver.disconnect();
  relay.port.close();
});

it('should_forward_all_slices_after_capacity_returns', async () => {
  const { driver, relay, events, takeKinds } = await createRelay(2);
  const getQueuedBytes = vi.spyOn(driver, 'getQueuedBytes');

  driver.queuedBytes = 1;
  relay.port.postMessage(createTwoSliceBatch());
  await vi.waitFor(() => expect(getQueuedBytes).toHaveBeenCalled());
  expect(takeKinds()).toEqual([]);
  expect(events).toEqual([]);

  driver.queuedBytes = 0;
  driver.resumeWrites();
  await vi.waitFor(() => expect(events).toEqual(['duplex:received']));
  expect(takeKinds()).toEqual(KINDS);
  driver.disconnect();
  relay.port.close();
});

it('should_allow_sibling_writes_while_a_batch_requires_empty_output', async () => {
  const { driver, observer, transport, relay, events, takeKinds } = await createRelay(2);
  const readDepth = vi.spyOn(driver, 'getQueuedBytes');

  try {
    driver.queuedBytes = 1;
    relay.port.postMessage(createTwoSliceBatch());
    await vi.waitFor(() => expect(readDepth).toHaveBeenCalled());
    driver.resumeWrites();
    expect(takeKinds()).toEqual([]);
    observer.send(new Event({ text: 'sibling' }));
    flushOutput(transport);
    expect(takeKinds()).toEqual([FrameKind.Message]);
    expect(events).toEqual([]);
    relay.close(ErrorCode.Panic);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await transport.drain();
    expect(takeKinds()).toEqual([...KINDS, FrameKind.Close]);
    await vi.waitFor(() => expect(events).toEqual([['duplex:disconnected', ErrorCode.Panic]]));
    expect(hasOutputCapacity(transport)).toBe(true);
    observer.send(new Event({ text: 'after close' }));
    flushOutput(transport);
    expect(takeKinds()).toEqual([FrameKind.Message]);
  } finally {
    driver.disconnect();
    relay.port.close();
  }
});
