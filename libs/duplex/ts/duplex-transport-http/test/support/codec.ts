import { EventReader, Records } from '../../src/index.js';

export const MAX_SEQUENCE = 0xffff_ffff_ffff_ffffn;

export function readEvents(text: string, limit = 1024): [bigint, number[]][] {
  const events: [bigint, number[]][] = [];
  const reader = new EventReader(limit);

  reader.process(new TextEncoder().encode(text), (sequence, batch) => events.push([sequence, [...batch]]));
  reader.finish();

  return events;
}

export function encodeRecord(sequence: bigint, batch: Uint8Array): Uint8Array {
  const prefix = Records.createPrefix(sequence, batch.byteLength)!;
  const record = new Uint8Array(prefix.byteLength + batch.byteLength);

  record.set(prefix);
  record.set(batch, prefix.byteLength);

  return record;
}
