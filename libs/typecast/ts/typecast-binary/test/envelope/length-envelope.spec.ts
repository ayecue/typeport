import { StreamError, type Envelope } from '@typeport/typecast-core';
import { describe, expect, it } from 'vitest';

import { LengthEnvelope } from '../../src/index.js';
import { encodeFrame, envelope } from '../support/envelope.js';

describe('LengthEnvelope', () => {
  it('should expose singleton header footer and record limit constants', () => {
    expect(LengthEnvelope.instance).toBe(envelope);
    expect(envelope).toBeInstanceOf(LengthEnvelope);
    expect(envelope.maxHeaderBytes).toBe(4);
    expect(envelope.maxRecordBytes).toBe(2 ** 28 - 1);
    expect(envelope.footer).toBeInstanceOf(Uint8Array);
    expect(envelope.footer.byteLength).toBe(0);
    expect((envelope as Envelope).resumeRecord).toBeUndefined();
  });

  it('should create canonical varuint headers at each 7 bit boundary', () => {
    expect(envelope.createHeader(0)).toEqual(Uint8Array.of(0x00));
    expect(envelope.createHeader(1)).toEqual(Uint8Array.of(0x01));
    expect(envelope.createHeader(127)).toEqual(Uint8Array.of(0x7f));
    expect(envelope.createHeader(128)).toEqual(Uint8Array.of(0x80, 0x01));
    expect(envelope.createHeader(129)).toEqual(Uint8Array.of(0x81, 0x01));
    expect(envelope.createHeader(16_383)).toEqual(Uint8Array.of(0xff, 0x7f));
    expect(envelope.createHeader(16_384)).toEqual(Uint8Array.of(0x80, 0x80, 0x01));
    expect(envelope.createHeader(2 ** 21 - 1)).toEqual(Uint8Array.of(0xff, 0xff, 0x7f));
    expect(envelope.createHeader(2 ** 21)).toEqual(Uint8Array.of(0x80, 0x80, 0x80, 0x01));
    expect(envelope.createHeader(envelope.maxRecordBytes)).toEqual(Uint8Array.of(0xff, 0xff, 0xff, 0x7f));
  });

  it('should reject invalid lengths in create header with range error messages', () => {
    for (const length of [-1, 0.5, -0.5, Number.NaN, Number.POSITIVE_INFINITY, envelope.maxRecordBytes + 1]) {
      expect(() => envelope.createHeader(length)).toThrowError(RangeError);
      expect(() => envelope.createHeader(length)).toThrowError(
        `a record of ${length} bytes exceeds the length header limit`
      );
    }
  });

  it('should find records by window offset with next equal to end and no footer', () => {
    const payload = Uint8Array.of(10, 20, 30, 40);
    const single = encodeFrame(payload);
    const combined = new Uint8Array(single.byteLength + 5);

    combined.set(single, 5);

    const span = envelope.findRecord(combined, 5, 5 + single.byteLength, payload.byteLength);

    expect(span).toEqual({
      start: 5 + envelope.createHeader(payload.byteLength).byteLength,
      end: 5 + single.byteLength,
      next: 5 + single.byteLength
    });
    expect(span!.next).toBe(span!.end);
    expect(combined.subarray(span!.start, span!.end)).toEqual(payload);
    expect(envelope.findRecord(combined, 5, 5 + single.byteLength, payload.byteLength + 100)).toEqual(span);
  });

  it('should distinguish incomplete windows from complete headers in find vs read header', () => {
    const payload = Uint8Array.of(1, 2, 3, 4, 5);
    const frameBytes = encodeFrame(payload);
    const headerLength = envelope.createHeader(payload.byteLength).byteLength;

    expect(envelope.findRecord(frameBytes, 0, 0, 10)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, headerLength - 1, 10)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, headerLength, 10)).toBeUndefined();
    expect(envelope.findRecord(frameBytes, 0, frameBytes.byteLength - 1, 10)).toBeUndefined();

    const headerOnly = frameBytes.subarray(0, headerLength);
    const span = envelope.readRecordHeader(headerOnly, 0, headerOnly.byteLength, 5);

    expect(span).toEqual({ start: headerLength, end: headerLength + 5, next: headerLength + 5 });
    expect(span!.end).toBeGreaterThan(headerOnly.byteLength);
  });

  it('should enforce max length at exact boundary and on header only reads', () => {
    const payload = Uint8Array.of(1, 2, 3);
    const header = envelope.createHeader(payload.byteLength);
    const length = payload.byteLength;

    const frameBytes = encodeFrame(payload);

    expect(envelope.findRecord(frameBytes, 0, frameBytes.byteLength, length)).toEqual({
      start: header.byteLength,
      end: header.byteLength + length,
      next: header.byteLength + length
    });

    expect(() => envelope.findRecord(header, 0, header.byteLength, length - 1)).toThrowError(StreamError);
    expect(() => envelope.readRecordHeader(header, 0, header.byteLength, length - 1)).toThrowError(
      new StreamError(`a record of ${length} bytes is longer than ${length - 1}`)
    );
  });

  it('should throw header size stream error only after four continuation bytes not at smaller end window', () => {
    const fourContinuations = Uint8Array.of(0x80, 0x80, 0x80, 0x80);

    expect(envelope.findRecord(fourContinuations, 0, 3, 100)).toBeUndefined();
    expect(envelope.readRecordHeader(fourContinuations, 0, 2, 100)).toBeUndefined();
    expect(() => envelope.findRecord(fourContinuations, 0, 4, 100)).toThrowError(StreamError);
    expect(() => envelope.readRecordHeader(fourContinuations, 0, 4, 100)).toThrowError(
      'a record header exceeds 4 bytes'
    );
  });

  it('should accept a four byte header when the fourth byte terminates varuint', () => {
    const fourByteHeader = envelope.createHeader(2 ** 21);

    expect(fourByteHeader.byteLength).toBe(4);

    const span = envelope.readRecordHeader(fourByteHeader, 0, 4, 2 ** 21);

    expect(span).toEqual({ start: 4, end: 4 + 2 ** 21, next: 4 + 2 ** 21 });
    expect(envelope.findRecord(fourByteHeader, 0, 4, 2 ** 21)).toBeUndefined();
  });
});
