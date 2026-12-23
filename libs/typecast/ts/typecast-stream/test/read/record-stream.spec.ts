import { describe, expect, it } from 'vitest';
import { LengthEnvelope } from '@typeport/typecast-binary';
import { type Envelope, StreamError } from '@typeport/typecast-core';
import { NewlineEnvelope } from '@typeport/typecast-json';

import { RecordStream } from '../../src/index.js';
import { encloseAll, collectRecords } from '../support/records.js';

describe('RecordStream', () => {
  it('reuses only explicitly released private arrays of the same size', () => {
    const stream = new RecordStream(LengthEnvelope.instance);
    const records: Uint8Array[] = [];
    const receive = (record: Uint8Array) => records.push(record);
    const releaseFirst = (record: Uint8Array) => receive(record) === 1;
    const input = Uint8Array.of(2, 1, 2);

    for (const byte of [3, 4, 5]) {
      stream.process(Uint8Array.of(2, byte), receive, releaseFirst);
      stream.process(Uint8Array.of(byte), receive, releaseFirst);
    }

    stream.process(input, receive, () => {
      throw new Error('input belongs to the caller');
    });
    expect(records[0]).toBe(records[1]);
    expect(records[1]).not.toBe(records[2]);
    expect([...records[1]!]).toEqual([4, 4]);
    expect([...records[2]!]).toEqual([5, 5]);
    expect(records[3]!.buffer).toBe(input.buffer);
  });

  it('does not offer oversized storage or a differently sized view for reuse', () => {
    const stream = new RecordStream(LengthEnvelope.instance);
    const normal: number[] = [];
    const reusable: Uint8Array[] = [];

    for (const length of [8192, 4096, 256 * 1024]) {
      const bytes = RecordStream.enclose(LengthEnvelope.instance, new Uint8Array(length).fill(7));
      const receive = (record: Uint8Array) => normal.push(record.length);

      stream.process(bytes.subarray(0, -1), receive);
      stream.process(bytes.subarray(-1), receive, (record) => {
        reusable.push(record);

        return true;
      });
    }

    expect(normal).toEqual([256 * 1024]);
    expect(reusable.map((record) => record.buffer.byteLength)).toEqual([8192, 4096]);
  });

  it('keeps split payloads stable through further reads and coalesced records', () => {
    const stream = new RecordStream(LengthEnvelope.instance);
    const records: Uint8Array[] = [];
    const receive = (record: Uint8Array) => records.push(record);
    const data = RecordStream.enclose(LengthEnvelope.instance, new Uint8Array(65_536).fill(42));

    stream.process(data.subarray(0, 1), receive);
    stream.process(data.subarray(1, 36_000), receive);
    stream.process(data.subarray(36_000, -1), receive);
    stream.process(Uint8Array.of(42, 0, 2, 1, 2, 3, 4), receive);
    stream.process(Uint8Array.of(5, 6), receive);
    expect(records.map((record) => record.length)).toEqual([65_536, 0, 2, 3]);
    expect(records[0]!.every((byte) => byte === 42)).toBe(true);
    expect([...records[2]!]).toEqual([1, 2]);
    expect([...records[3]!]).toEqual([4, 5, 6]);
  });

  it('resets after malformed headers following a split payload or a partial header', () => {
    const stream = new RecordStream(LengthEnvelope.instance, 128);

    expect(collectRecords(stream, [2, 1])).toEqual([]);
    expect(() => collectRecords(stream, [2, 0x81, 1])).toThrow(StreamError);
    expect(collectRecords(stream, [0x80])).toEqual([]);
    expect(() => collectRecords(stream, [0x80, 0x80, 0x80])).toThrow(StreamError);
    expect(collectRecords(stream, [1, 9])).toEqual([[9]]);
  });

  it('resumes only the incomplete record, including after moving the buffer', () => {
    const newline = NewlineEnvelope.instance;
    const prefixes: number[] = [];
    const envelope: Envelope = {
      ...newline,
      createHeader: () => newline.createHeader(),
      findRecord: newline.findRecord.bind(newline),
      resumeRecord(bytes, start, end, limit, previousLength) {
        prefixes.push(previousLength);

        return newline.resumeRecord(bytes, start, end, limit, previousLength);
      }
    };
    const stream = new RecordStream(envelope);
    const tail = Array<number>(5000).fill(5);

    expect(collectRecords(stream, [1])).toEqual([]);
    expect(collectRecords(stream, [2, 10, 10, 3])).toEqual([[1, 2], []]);
    expect(collectRecords(stream, tail)).toEqual([]);
    expect(collectRecords(stream, [10, 4, 10])).toEqual([[3, ...tail], [4]]);
    expect(prefixes).toEqual([1, 1, 5001]);
  });

  it('limits the line length across reads and resets after an oversized continuation', () => {
    const stream = new RecordStream(NewlineEnvelope.instance, 3);

    expect(collectRecords(stream, [1, 2, 3])).toEqual([]);
    expect(collectRecords(stream, [10, 4, 5])).toEqual([[1, 2, 3]]);
    expect(() => collectRecords(stream, [6, 7, 10])).toThrow(StreamError);
    expect(collectRecords(stream, [8, 10])).toEqual([[8]]);
  });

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
