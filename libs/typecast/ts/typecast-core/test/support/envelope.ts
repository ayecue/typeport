import { StreamError, type Envelope, type RecordSpan } from '../../src/index.js';

/** Layout: a 2-byte big-endian length header and a 2-byte footer. */
export class LengthFooterEnvelope implements Envelope {
  readonly maxHeaderBytes = 2;
  readonly maxRecordBytes = 65_535;
  readonly footer = Uint8Array.of(0x0d, 0x0a);

  createHeader(length: number): Uint8Array {
    if (!Number.isInteger(length) || length < 0 || length > this.maxRecordBytes) {
      throw new RangeError(`invalid record length ${length}`);
    }

    return Uint8Array.of((length >>> 8) & 0xff, length & 0xff);
  }

  findRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    const span = this.readRecordHeader(bytes, start, end, maxLength);

    if (span === undefined || span.next > end) return undefined;

    return span;
  }

  readRecordHeader(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    if (start + this.maxHeaderBytes > end) return undefined;

    const length = (bytes[start]! << 8) | bytes[start + 1]!;

    if (length > maxLength) throw StreamError.createRecordSize(length, maxLength);

    const payloadStart = start + this.maxHeaderBytes;
    const payloadEnd = payloadStart + length;

    return { start: payloadStart, end: payloadEnd, next: payloadEnd + this.footer.byteLength };
  }

  resumeRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined {
    return this.findRecord(bytes, start, end, maxLength);
  }

  encodeFrame(payload: Uint8Array): Uint8Array {
    const header = this.createHeader(payload.byteLength);
    const frameBytes = new Uint8Array(header.byteLength + payload.byteLength + this.footer.byteLength);

    frameBytes.set(header, 0);
    frameBytes.set(payload, header.byteLength);
    frameBytes.set(this.footer, header.byteLength + payload.byteLength);

    return frameBytes;
  }
}

export const reference = new LengthFooterEnvelope();
export const envelope: Envelope = reference;
