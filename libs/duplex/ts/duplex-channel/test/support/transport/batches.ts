import { Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';

import { Calculation } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { encodeFrame, encodeSlices } from '@typeport/duplex-test-support/harness/frames';

export const ping = { kind: FrameKind.Ping } as const;
export const pong = { kind: FrameKind.Pong } as const;

export function createSingleSliceBatch(
  from: Role,
  connection: number | undefined,
  ...frames: Uint8Array[]
): Uint8Array {
  const length = frames.reduce((sum, frame) => sum + frame.byteLength, 0);
  const slice = new Uint8Array(length);
  let offset = 0;

  for (const frame of frames) {
    slice.set(frame, offset);
    offset += frame.byteLength;
  }

  return encodeSlices([{ route: { from, channel: Calculation.channelId, connection }, bytes: slice }]);
}

export function createMalformedAckFrame(): Uint8Array {
  // Valid raw frame envelope (FrameKind.Ack, 0-byte body) whose Ack payload fails to decode.
  return Uint8Array.of(FrameKind.Ack, 0);
}

export function createRelayPingBatch(
  kind: FrameKind.Ping | FrameKind.Pong,
  channel: number = Calculation.channelId,
  connection?: number
): Uint8Array {
  return encodeSlices([{ route: { from: Role.Provider, channel, connection }, bytes: encodeFrame({ kind }) }]);
}
