import { describe, expect, it } from 'vitest';

import { CodecError, RecordReader, Records } from '../src/index.js';
import { encodeRecord as encode, MAX_SEQUENCE } from './support/codec.js';

describe('Records', () => {
  it('should_prefix_batches_with_length_and_sequence', () => {
    expect(encode(1n, Uint8Array.of(7, 8))).toEqual(Uint8Array.of(3, 1, 7, 8));
    expect(encode(200n, Uint8Array.of(9))).toEqual(Uint8Array.of(3, 0xc8, 0x01, 9));
  });

  it.each([1n, 127n, 128n, 2n ** 53n, 2n ** 53n + 1n, MAX_SEQUENCE])('should_round_trip_sequence_%s', (sequence) => {
    const batches: [bigint, Uint8Array][] = [];
    const reader = new RecordReader(64, false);

    for (const byte of encode(sequence, Uint8Array.of(5, 6)))
      reader.process(Uint8Array.of(byte), (received, batch) => batches.push([received, batch.slice()]));
    reader.finish();
    expect(batches).toEqual([[sequence, Uint8Array.of(5, 6)]]);
  });

  it.each([
    ['a zero sequence', [2, 0, 9]],
    ['an empty batch', [1, 1]],
    ['a sequence without an end', [2, 0x80, 0x80]],
    ['a sequence above 64 bits', [11, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 1]],
    ['a heartbeat outside a stream', [0]],
    ['a record above the limit', [65]]
  ])('should_reject_invalid_record_%s', (_, bytes) => {
    expect(() => new RecordReader(64, false).process(Uint8Array.from(bytes), () => {})).toThrow(CodecError);
  });

  it('should_skip_stream_heartbeats_and_reject_truncated_records', () => {
    const reader = new RecordReader(64, true);
    const sequences: bigint[] = [];

    reader.process(Uint8Array.of(0, 2, 1, 9, 0, 2, 2), (sequence) => sequences.push(sequence));
    expect(sequences).toEqual([1n]);
    expect(() => reader.finish()).toThrow(CodecError);
  });

  it('should_preserve_unread_record_input_on_pause', () => {
    const reader = new RecordReader(64, false);
    const sequences: bigint[] = [];
    const receive = (sequence: bigint): void => void sequences.push(sequence);

    reader.process(Uint8Array.of(2, 1, 9, 2, 2, 9, 2), receive, () => true);
    expect(sequences).toEqual([1n]);
    reader.resume(receive, () => true);
    expect(sequences).toEqual([1n, 2n]);
    reader.process(Uint8Array.of(3, 9), receive);
    expect(sequences).toEqual([1n, 2n, 3n]);
    reader.finish();
  });

  it('should_propagate_record_listener_errors', () => {
    const failure = new RangeError('listener');

    expect(() =>
      new RecordReader(64, false).process(Uint8Array.of(2, 1, 9), () => {
        throw failure;
      })
    ).toThrow(failure);
  });

  it('should_compute_maximum_batch_capacity_at_each_prefix_boundary', () => {
    for (const sequence of [1n, 127n, 128n, MAX_SEQUENCE])
      for (const available of [0, 1, 2, 3, 12, 127, 128, 129, 130, 131, 16_384, 16_385, 16_386, 16_387, 16_388]) {
        const capacity = Records.getBatchCapacity(sequence, available);
        const fits = (length: number): boolean =>
          Records.createPrefix(sequence, length)!.byteLength + length <= available;

        if (capacity > 0) expect(fits(capacity)).toBe(true);
        expect(fits(capacity + 1)).toBe(false);
      }
  });

  it('should_split_bodies_only_into_complete_batches', () => {
    expect([...Records.split(Uint8Array.of(1, 7, 2, 8, 9))]).toEqual([Uint8Array.of(7), Uint8Array.of(8, 9)]);
    for (const body of [[0], [2, 1], [0x80], [0x80, 0x80, 0x80, 0x80, 1]])
      expect(() => [...Records.split(Uint8Array.from(body))]).toThrow(CodecError);
  });
});
