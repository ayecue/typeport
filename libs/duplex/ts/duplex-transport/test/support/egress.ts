import { FrameReader, type RawFrame } from '../../src/frame/reader.js';
import { Egress } from '../../src/output/ordered/egress.js';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Bundle } from '../../src/index.js';
import { Role } from '@typeport/duplex-core';
import { BatchReader } from '../../src/frame/batch/reader.js';
import { InboundAliasTable } from '../../src/input/aliases.js';
import type { Route } from '../../src/frame/route.js';

export const ROUTE = { from: Role.Client, channel: 1, connection: undefined };

export const PROVIDER_ROUTE = { from: Role.Provider, channel: 1, connection: 1 };

export const OTHER = { from: Role.Client, channel: 2, connection: undefined };

export const BATCH_BYTES = 64 * 1024;

export function write(
  egress: Egress,
  route: Route,
  payload: Uint8Array,
  maxFrame = Number.POSITIVE_INFINITY,
  bundle: Bundle = Bundle.COMMON,
  queuedBytes = 0
): void {
  const frames = egress.begin(route, bundle, 0, maxFrame, queuedBytes);

  try {
    frames.writeRawFrame(0, payload);
  } finally {
    egress.commitFrame();
  }
}

export function flushAll(egress: Egress): Uint8Array[] {
  const sentBatches: Uint8Array[] = [];

  while (!egress.isEmpty) egress.flush((batch) => sentBatches.push(batch));

  return sentBatches;
}

function* iterateFrames(
  sentBatches: readonly Uint8Array[],
  channel?: number
): Generator<{ bytes: Uint8Array; frame: RawFrame }> {
  const aliases = new InboundAliasTable();

  for (const bytes of sentBatches) {
    const batch = BatchReader.read(bytes)!;

    for (let slice = batch.readNext(); slice !== undefined; slice = batch.readNext()) {
      const route = aliases.getRoute(slice.key);

      if (channel !== undefined && route?.channel !== channel) continue;

      const frames = new FrameReader(bytes, slice.start, slice.end);

      for (let frame = frames.readNextRaw(); frame !== undefined; frame = frames.readNextRaw()) yield { bytes, frame };
    }
  }
}

export function collectPayloads(sentBatches: readonly Uint8Array[], channel?: number): Uint8Array[] {
  const payloads: Uint8Array[] = [];
  let fragments: number[] = [];

  for (const { bytes, frame } of iterateFrames(sentBatches, channel)) {
    if (frame.kind !== FrameKind.Fragment) {
      payloads.push(bytes.subarray(frame.start, frame.end));
      continue;
    }

    fragments.push(...bytes.subarray(frame.start + 1, frame.end));
    if (bytes[frame.start] !== 1) continue;

    const reassembledFrame = Uint8Array.from(fragments);
    const raw = new FrameReader(reassembledFrame, 0, reassembledFrame.length).readNextRaw()!;

    payloads.push(reassembledFrame.subarray(raw.start, raw.end));
    fragments = [];
  }

  return payloads;
}

export function readPackedSingleBytes(count: number, body: { readLength(): number; readByte(): number }): number[] {
  const values: number[] = [];

  for (let i = 0; i < count; i++) {
    if (body.readLength() !== 1) throw new Error('expected single-byte packed item');
    values.push(body.readByte());
  }

  return values;
}
