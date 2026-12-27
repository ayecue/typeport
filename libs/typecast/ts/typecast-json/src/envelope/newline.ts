import { StreamError, type Envelope, type RecordSpan } from '@typeport/typecast-core';

const NEWLINE = 0x0a;

/** Frames each JSON record with a newline footer, and no header; compact JSON contains no newline. */
export class NewlineEnvelope implements Envelope {
  static readonly instance = new NewlineEnvelope();

  readonly maxHeaderBytes = 0;
  readonly maxRecordBytes = Number.MAX_SAFE_INTEGER;
  readonly footer = Uint8Array.of(NEWLINE);

  private constructor() {}

  createHeader(): Uint8Array {
    return new Uint8Array(0);
  }

  findRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    return this.resumeRecord(bytes, start, end, maxLength, 0);
  }

  resumeRecord(
    bytes: Uint8Array,
    start: number,
    end: number,
    maxLength: number,
    previousLength: number
  ): RecordSpan | undefined {
    const searchStart = start + previousLength;
    const searchEnd = Math.min(end, start + maxLength + 1);
    const newlineIndex = bytes.subarray(searchStart, searchEnd).indexOf(NEWLINE);

    if (newlineIndex >= 0) return { start, end: searchStart + newlineIndex, next: searchStart + newlineIndex + 1 };

    if (end - start > maxLength) throw StreamError.createRecordSize(end - start, maxLength);

    return undefined;
  }
}
