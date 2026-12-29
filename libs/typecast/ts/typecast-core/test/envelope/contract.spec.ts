import { describe, expect, expectTypeOf, it } from 'vitest';

import { StreamError, type Envelope, type RecordSpan } from '../../src/index.js';
import { envelope, reference } from '../support/envelope.js';

describe('Envelope contract', () => {
  it('should describe payload span and offset after footer in record span', () => {
    const payload = Uint8Array.of(10, 20, 30);
    const frameBytes = reference.encodeFrame(payload);
    const span = envelope.findRecord(frameBytes, 0, frameBytes.byteLength, 100);

    expect(span).toBeDefined();
    expect(span!.start).toBe(2);
    expect(span!.end).toBe(5);
    expect(span!.end - span!.start).toBe(payload.byteLength);
    expect(span!.next).toBe(7);
    expect(span!.next).toBe(span!.end + reference.footer.byteLength);
    expect(frameBytes.subarray(span!.start, span!.end)).toEqual(payload);
    expectTypeOf<RecordSpan['start']>().toEqualTypeOf<number>();
  });

  it('should honour start and end window offsets inside a larger buffer', () => {
    const first = reference.encodeFrame(Uint8Array.of(1));
    const second = reference.encodeFrame(Uint8Array.of(7, 8, 9));
    const buffer = new Uint8Array(first.byteLength + second.byteLength + 3);

    buffer.set(first, 0);
    buffer.set(second, first.byteLength);
    buffer.fill(0xff, first.byteLength + second.byteLength);

    const span = envelope.findRecord(buffer, first.byteLength, first.byteLength + second.byteLength, 10);

    expect(span).toEqual({ start: first.byteLength + 2, end: first.byteLength + 5, next: first.byteLength + 7 });
    expect(buffer.subarray(span!.start, span!.end)).toEqual(Uint8Array.of(7, 8, 9));
  });

  it('should return undefined for incomplete headers and incomplete bodies or footers', () => {
    const frameBytes = reference.encodeFrame(Uint8Array.of(5, 6, 7));

    expect(envelope.findRecord(frameBytes, 0, 0, 100)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, 1, 100)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, 2, 100)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, 4, 100)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, frameBytes.byteLength - 1, 100)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, frameBytes.byteLength, 100)).toEqual({
      start: 2,
      end: 5,
      next: frameBytes.byteLength
    });
  });

  it('should return a header span before payload arrives through read record header', () => {
    const frameBytes = reference.encodeFrame(Uint8Array.of(1, 2, 3, 4, 5));
    const onlyHeader = frameBytes.subarray(0, 2);

    expect(envelope.findRecord(onlyHeader, 0, onlyHeader.byteLength, 10)).toBeUndefined();

    const span = envelope.readRecordHeader!(onlyHeader, 0, onlyHeader.byteLength, 10);

    expect(span).toBeDefined();
    expect(span!.start).toBe(2);
    expect(span!.end).toBe(7);
    expect(span!.end).toBeGreaterThan(onlyHeader.byteLength);
    expect(envelope.readRecordHeader!(onlyHeader, 0, 1, 10)).toBeUndefined();
  });

  it('should throw a stream error once declared length exceeds max length even without payload', () => {
    const header = envelope.createHeader(50);
    const maxLength = 20;

    for (const read of [
      () => envelope.findRecord(header, 0, header.byteLength, maxLength),
      () => envelope.readRecordHeader!(header, 0, header.byteLength, maxLength),
      () => envelope.resumeRecord!(header, 0, header.byteLength, maxLength, 2)
    ]) {
      expect(read).toThrowError(StreamError);
      expect(read).toThrowError('a record of 50 bytes is longer than 20');
    }

    expect(envelope.findRecord(header, 0, header.byteLength, 50)).toBeUndefined();
  });

  it('should cover the full record length on resume even when the buffer moved', () => {
    const frameBytes = reference.encodeFrame(Uint8Array.of(9, 8, 7, 6, 5, 4));

    expect(envelope.findRecord(frameBytes, 0, 4, 100)).toBeUndefined();

    const view = frameBytes.subarray(0);
    const range = envelope.resumeRecord!(view, 0, view.byteLength, 6, 4);

    expect(range).toEqual({ start: 2, end: 8, next: 10 });

    const nextBuffer = new Uint8Array(20);

    nextBuffer.set(frameBytes, 7);
    expect(envelope.resumeRecord!(nextBuffer, 7, 7 + frameBytes.byteLength, 6, 4)).toEqual({
      start: 9,
      end: 15,
      next: 17
    });
    expect(() => envelope.resumeRecord!(nextBuffer, 7, 7 + frameBytes.byteLength, 5, 4)).toThrowError(
      'a record of 6 bytes is longer than 5'
    );
  });

  it('should satisfy the interface without optional header or resume methods', () => {
    const minimal: Envelope = {
      maxHeaderBytes: 1,
      maxRecordBytes: 255,
      footer: new Uint8Array(0),
      createHeader: (length: number) => Uint8Array.of(length),
      findRecord: (bytes: Uint8Array, start: number, end: number): RecordSpan | undefined =>
        start < end ? { start: start + 1, end: end, next: end } : undefined
    };

    expect(minimal.readRecordHeader).toBeUndefined();
    expect(minimal.resumeRecord).toBeUndefined();
    expect(minimal.findRecord(Uint8Array.of(2, 9, 9), 0, 3, 10)).toEqual({ start: 1, end: 3, next: 3 });
    expect(minimal.findRecord(new Uint8Array(0), 0, 0, 10)).toBeUndefined();
  });

  it('should reject invalid lengths in create header', () => {
    expect(() => envelope.createHeader(65_535)).not.toThrow();

    for (const length of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, 65_536]) {
      expect(() => envelope.createHeader(length)).toThrowError(RangeError);
    }
  });
});
