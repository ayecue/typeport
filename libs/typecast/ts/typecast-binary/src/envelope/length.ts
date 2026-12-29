import { StreamError, type Envelope, type RecordSpan } from '@typeport/typecast-core';

const MAX_HEADER_BYTES = 4;
const MIN_CANONICAL = [0, 128, 16_384, 2_097_152] as const;

/** Frames each binary record with a header of its length as a prefix varuint, and no footer. */
export class LengthEnvelope implements Envelope {
  static readonly instance = new LengthEnvelope();

  readonly maxHeaderBytes = MAX_HEADER_BYTES;
  readonly maxRecordBytes = 2 ** (7 * MAX_HEADER_BYTES) - 1;
  readonly footer = new Uint8Array(0);

  private constructor() {}

  createHeader(length: number): Uint8Array {
    if (!Number.isInteger(length) || length < 0 || length > this.maxRecordBytes)
      throw new RangeError(`a record of ${length} bytes exceeds the length header limit`);

    if (length < 0x80) return new Uint8Array([length]);
    if (length < 0x4000) return new Uint8Array([0x80 | (length & 0x3f), length >>> 6]);
    if (length < 0x20_0000) {
      const rest = length >>> 5;

      return new Uint8Array([0xc0 | (length & 0x1f), rest & 0xff, rest >>> 8]);
    }

    const rest = length >>> 4;

    return new Uint8Array([0xe0 | (length & 0x0f), rest & 0xff, (rest >>> 8) & 0xff, rest >>> 16]);
  }

  findRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    const span = this.readRecordHeader(bytes, start, end, maxLength);

    return span !== undefined && span.end <= end ? span : undefined;
  }

  readRecordHeader(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    if (start >= end) return undefined;

    const first = bytes[start]!;
    const tail = Math.clz32(~first & 0xff) - 24;
    const headerLen = 1 + tail;

    if (headerLen > MAX_HEADER_BYTES) throw StreamError.createHeaderSize(MAX_HEADER_BYTES);

    const payloadStart = start + headerLen;

    if (payloadStart > end) return undefined;

    let length: number;

    if (tail === 0) {
      length = first;
    } else if (tail === 1) {
      length = (first & 0x3f) | (bytes[start + 1]! << 6);
    } else if (tail === 2) {
      length = (first & 0x1f) | ((bytes[start + 1]! | (bytes[start + 2]! << 8)) << 5);
    } else {
      length = (first & 0x0f) | ((bytes[start + 1]! | (bytes[start + 2]! << 8) | (bytes[start + 3]! << 16)) << 4);
    }

    if (length < MIN_CANONICAL[tail]!) throw StreamError.createHeaderSize(MAX_HEADER_BYTES);
    if (length > maxLength) throw StreamError.createRecordSize(length, maxLength);

    const recordEnd = payloadStart + length;

    return { start: payloadStart, end: recordEnd, next: recordEnd };
  }
}
