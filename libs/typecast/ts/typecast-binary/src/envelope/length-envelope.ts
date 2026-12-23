import { StreamError, type Envelope, type RecordSpan } from '@typeport/typecast-core';

import { CONTINUATION, PAYLOAD, SHIFT } from '../encoding/const.js';

const MAX_HEADER_BYTES = 4;

/** Frames each binary record with a header of its length as a varuint, and no footer. */
export class LengthEnvelope implements Envelope {
  static readonly instance = new LengthEnvelope();

  readonly maxHeaderBytes = MAX_HEADER_BYTES;
  readonly maxRecordBytes = 2 ** (7 * MAX_HEADER_BYTES) - 1;
  readonly footer = new Uint8Array(0);

  private constructor() {}

  createHeader(length: number): Uint8Array {
    if (!Number.isInteger(length) || length < 0 || length > this.maxRecordBytes)
      throw new RangeError(`a record of ${length} bytes exceeds the length header limit`);

    let size = 1;

    for (let remainder = length; remainder >= CONTINUATION; remainder = Math.floor(remainder / CONTINUATION)) size++;

    const header = new Uint8Array(size);
    let index = 0;
    let remainder = length;

    while (remainder >= CONTINUATION) {
      header[index++] = (remainder & PAYLOAD) | CONTINUATION;
      remainder = Math.floor(remainder / CONTINUATION);
    }

    header[index] = remainder;

    return header;
  }

  findRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    const span = this.readRecordHeader(bytes, start, end, maxLength);

    return span !== undefined && span.end <= end ? span : undefined;
  }

  readRecordHeader(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    let length = 0;
    let index = start;

    while (index < end && index - start < MAX_HEADER_BYTES) {
      const byte = bytes[index]!;

      length += (byte & PAYLOAD) * 2 ** (SHIFT * (index - start));
      index++;

      if ((byte & CONTINUATION) !== 0) continue;

      if (length > maxLength) throw StreamError.createRecordSize(length, maxLength);

      const recordEnd = index + length;

      return { start: index, end: recordEnd, next: recordEnd };
    }

    if (index - start >= MAX_HEADER_BYTES) throw StreamError.createHeaderSize(MAX_HEADER_BYTES);

    return undefined;
  }
}
