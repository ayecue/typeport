import { Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Relay } from '@typeport/duplex-relay';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { expect } from 'vitest';

import { Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { CONNECTION } from '@typeport/duplex-test-support/harness/channel';
import { encodeFrame, encodeSlices } from '@typeport/duplex-test-support/harness/frames';
import { createObserver } from '@typeport/duplex-test-support/harness/tracking';

export const RELAY_CHANNEL_ID = 3311066957;
export const LIMIT = 16 * 1024 * 1024;

const LARGE_TEXT = 'x'.repeat(3_350_000);

export const KINDS = [FrameKind.Ping, FrameKind.Pong] as const;

export function createTwoSliceBatch(): Uint8Array {
  const route = { from: Role.Provider, channel: RELAY_CHANNEL_ID, connection: CONNECTION };

  return encodeSlices(KINDS.map((kind) => ({ route, bytes: encodeFrame({ kind }) })));
}

/** Leaves `room` bytes between the pending snapshots and the output limit. */
export async function createRelay(room: number) {
  const { driver, transport, observer } = await createObserver();
  const limits = { keys: 5, bytes: LIMIT - 1, updateBytes: 4 * 1024 * 1024 };
  const getPendingBytes = () => transport.getDeliveryStats(SnapshotStrategy)!.pendingBytes;
  const submit = (entityId: number, text: string) => observer.submitDelivery(new Position({ entityId, text }));

  transport.registerStrategy(new SnapshotStrategy(limits));
  observer.bindDelivery(Position, SnapshotStrategy, { limits, maxAge: 60_000 });
  for (let id = 1; id <= 4; id++) submit(id, LARGE_TEXT);

  const usedBytes = getPendingBytes();

  submit(5, 'y'.repeat(LIMIT - usedBytes - room - (usedBytes / 4 - LARGE_TEXT.length)));
  expect(getPendingBytes()).toBe(LIMIT - room);

  const relay = Relay.attach(transport, RELAY_CHANNEL_ID, Role.Provider);
  const events: unknown[] = [];

  relay.port.onmessage = ({ data }: MessageEvent) => events.push(data);

  const takeKinds = (): FrameKind[] => driver.take().flatMap((batch) => batch.frames.map((frame) => frame.kind));

  return { driver, observer, transport, relay, events, takeKinds, getPendingBytes };
}

export const BATCH_SIZE = createTwoSliceBatch().length;
