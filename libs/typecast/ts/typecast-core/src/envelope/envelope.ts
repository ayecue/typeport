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
}
