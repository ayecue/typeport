import { describe, expect, it } from 'vitest';
import { LengthEnvelope } from '@typeport/typecast-binary';
import { StreamError } from '@typeport/typecast-core';

import { RecordStream } from '../../src/index.js';
import { encloseAll, collectRecords } from '../support/records.js';

describe('RecordStream', () => {
  it('should write a record after its length', () => {
    expect(encloseAll([7, 8, 9])).toEqual([3, 7, 8, 9]);
  });

  it('should write a long record after its length as a varuint', () => {
    const data = RecordStream.enclose(LengthEnvelope.instance, new Uint8Array(300));

    expect([...data.subarray(0, 2)]).toEqual([0xac, 0x02]);
    expect(data.byteLength).toBe(302);
  });

  it('should read back the records of one read', () => {
    const records = collectRecords(new RecordStream(LengthEnvelope.instance), encloseAll([1], [2, 2], [3, 3, 3]));

    expect(records).toEqual([[1], [2, 2], [3, 3, 3]]);
  });

  it('should wait for the remainder of a record split across reads', () => {
    const stream = new RecordStream(LengthEnvelope.instance);
    const longRecord = Array.from({ length: 200 }, (_, index) => index);
    const bytes = encloseAll([1, 2, 3], longRecord);
    const recordsPerChunk = [bytes.slice(0, 2), bytes.slice(2, 5), bytes.slice(5)].map((chunk) =>
      collectRecords(stream, chunk)
    );

    expect(recordsPerChunk).toEqual([[], [[1, 2, 3]], [longRecord]]);
  });

  it('should reject a length past the longest record', () => {
    const process = () => collectRecords(new RecordStream(LengthEnvelope.instance), [0xff, 0xff, 0xff, 0x7f]);

    expect(process).toThrow(StreamError);
  });

  it('should reject a length of more than four bytes', () => {
    const process = () => collectRecords(new RecordStream(LengthEnvelope.instance), [0x80, 0x80, 0x80, 0x80, 0x01]);

    expect(process).toThrow('a record header exceeds 4 bytes');
  });

  it('should read back, a byte at a time, records longer than its buffer', () => {
    const stream = new RecordStream(LengthEnvelope.instance);
    const longRecord = Array.from({ length: 10_000 }, (_, index) => index % 251);
    const bytes = encloseAll([1, 2], longRecord, [3]);
    const records = bytes.flatMap((byte) => collectRecords(stream, [byte]));

    expect(records).toEqual([[1, 2], longRecord, [3]]);
  });

  it('should split whole records', () => {
    const records: number[][] = [];

    RecordStream.split(LengthEnvelope.instance, new Uint8Array(encloseAll([1], [], [2, 2])), (record) =>
      records.push([...record])
    );

    expect(records).toEqual([[1], [], [2, 2]]);
  });

  it('should refuse to split records ending inside one', () => {
    const truncatedBytes = new Uint8Array(encloseAll([1, 2, 3]).slice(0, -1));

    expect(() => RecordStream.split(LengthEnvelope.instance, truncatedBytes, () => {})).toThrow(
      'the input ends inside a record'
    );
  });
});
