/** `start..end` is the payload; `next` is the offset after the footer. */
export interface RecordSpan {
  readonly start: number;
  readonly end: number;
  readonly next: number;
}

export interface Envelope {
  readonly maxHeaderBytes: number;
  readonly maxRecordBytes: number;
  readonly footer: Uint8Array;

  createHeader(length: number): Uint8Array;

  /**
   * Returns `undefined` while the record is incomplete.
   *
   * @throws {StreamError} for a record longer than `maxLength` or a malformed header.
   */
  findRecord(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined;

  /**
   * For length-prefixed records with no footer, returns the payload span as
   * soon as the header is complete. `end` in the result can exceed the bytes
   * available. Enforce the same header and size checks as `findRecord`.
   */
  readRecordHeader?(bytes: Uint8Array, start: number, end: number, maxLength: number): RecordSpan | undefined;

  /**
   * Like `findRecord`, with `previousLength` bytes at `start` already reported
   * incomplete. The buffer may have moved. The limit still covers the full record.
   */
  resumeRecord?(
    bytes: Uint8Array,
    start: number,
    end: number,
    maxLength: number,
    previousLength: number
  ): RecordSpan | undefined;
}
