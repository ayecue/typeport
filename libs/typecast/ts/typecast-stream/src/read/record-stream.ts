import { StreamError, type Envelope } from '@typeport/typecast-core';

const INITIAL_CAPACITY = 4 * 1024;
const MAX_REUSABLE_PAYLOAD_BYTES = 128 * 1024;

export class RecordStream {
  static readonly DEFAULT_MAX_RECORD_BYTES = 64 * 1024 * 1024;

  readonly #envelope: Envelope;
  readonly #maxRecordBytes: number;
  #buffer: Uint8Array | undefined;
  #start = 0;
  #end = 0;
  #payload: Uint8Array | undefined;
  #reusablePayload: Uint8Array | undefined;
  #receivedBytes = 0;

  constructor(envelope: Envelope, maxRecordBytes = RecordStream.DEFAULT_MAX_RECORD_BYTES) {
    this.#envelope = envelope;
    this.#maxRecordBytes = Math.min(maxRecordBytes, envelope.maxRecordBytes);
  }

  get isEmpty(): boolean {
    return this.#payload === undefined && this.#start === this.#end;
  }

  static enclose(envelope: Envelope, record: Uint8Array): Uint8Array<ArrayBuffer> {
    const header = envelope.createHeader(record.byteLength);
    const data = new Uint8Array(header.byteLength + record.byteLength + envelope.footer.byteLength);

    data.set(header);
    data.set(record, header.byteLength);
    data.set(envelope.footer, header.byteLength + record.byteLength);

    return data;
  }

  /** Throws `StreamError` if `bytes` contains an oversized, malformed, or incomplete record. */
  static split(
    envelope: Envelope,
    bytes: Uint8Array,
    receive: (record: Uint8Array) => void,
    maxRecordBytes = RecordStream.DEFAULT_MAX_RECORD_BYTES
  ): void {
    let offset = 0;

    while (offset < bytes.byteLength) {
      const span = envelope.findRecord(bytes, offset, bytes.byteLength, maxRecordBytes);

      if (span === undefined) throw StreamError.createIncomplete();
      receive(bytes.subarray(span.start, span.end));
      offset = span.next;
    }
  }

  /**
   * `receiveReusable` may return true only if it retains no views into the buffer.
   * After a pause, pass empty input to process buffered records before the next read.
   * @throws {StreamError} for an oversized or malformed record, after resetting the stream.
   */
  process(
    bytes: Uint8Array,
    receive: (record: Uint8Array) => void,
    receiveReusable?: (record: Uint8Array) => boolean,
    isPaused?: () => boolean
  ): void {
    const payload = this.#payload;

    if (payload !== undefined) {
      const remainingBytes = payload.length - this.#receivedBytes;

      if (bytes.length < remainingBytes) {
        payload.set(bytes, this.#receivedBytes);
        this.#receivedBytes += bytes.length;

        return;
      }

      payload.set(bytes.subarray(0, remainingBytes), this.#receivedBytes);
      this.#payload = undefined;
      if (receiveReusable === undefined || payload.length > MAX_REUSABLE_PAYLOAD_BYTES) receive(payload);
      else if (receiveReusable(payload) === true) this.#reusablePayload = payload;
      if (remainingBytes === bytes.length) return;
      bytes = bytes.subarray(remainingBytes);
      if (isPaused?.()) {
        this.#append(bytes);

        return;
      }
    }

    if (this.#start === this.#end) {
      const consumedLength = this.#readRecords(bytes, 0, bytes.byteLength, receive, 0, isPaused);

      if (consumedLength < bytes.byteLength) this.#append(bytes.subarray(consumedLength));

      return;
    }

    const previousLength = this.#end - this.#start;
    const buffer = this.#append(bytes);

    try {
      this.#start = this.#readRecords(buffer, this.#start, this.#end, receive, previousLength, isPaused);
    } catch (error) {
      this.#start = this.#end = 0;
      throw error;
    }

    if (this.#start !== this.#end) return;
    this.#start = this.#end = 0;
  }

  #readRecords(
    bytes: Uint8Array,
    start: number,
    end: number,
    receive: (record: Uint8Array) => void,
    previousLength: number,
    isPaused?: () => boolean
  ): number {
    const copies = previousLength > 0;
    let offset = start;

    for (;;) {
      const span =
        offset === start &&
        previousLength > 0 &&
        previousLength < end - start &&
        this.#envelope.resumeRecord !== undefined
          ? this.#envelope.resumeRecord(bytes, offset, end, this.#maxRecordBytes, previousLength)
          : this.#envelope.findRecord(bytes, offset, end, this.#maxRecordBytes);

      if (span === undefined) {
        if (offset === end) return end;
        if (end - offset > this.#maxRecordBytes + this.#envelope.maxHeaderBytes)
          throw StreamError.createRecordSize(end - offset, this.#maxRecordBytes);

        return this.#startPayload(bytes, offset, end) ? end : offset;
      }

      receive(copies ? bytes.slice(span.start, span.end) : bytes.subarray(span.start, span.end));
      offset = span.next;
      if (isPaused?.()) return offset;
    }
  }

  #startPayload(bytes: Uint8Array, offset: number, end: number): boolean {
    const header = this.#envelope.readRecordHeader?.(bytes, offset, end, this.#maxRecordBytes);

    if (header === undefined) return false;

    const length = header.end - header.start;
    const availableBytes = end - header.start;

    // Continue growing with the input until at least half a large payload has
    // arrived. A header must not trigger a large allocation by itself.
    if (length > Math.max(INITIAL_CAPACITY, availableBytes * 2)) return false;

    this.#payload = this.#reusablePayload?.length === length ? this.#reusablePayload : new Uint8Array(length);
    this.#reusablePayload = undefined;
    this.#payload.set(bytes.subarray(header.start, end));
    this.#receivedBytes = availableBytes;

    return true;
  }

  #append(bytes: Uint8Array): Uint8Array {
    let buffer = (this.#buffer ??= new Uint8Array(INITIAL_CAPACITY));
    const unreadLength = this.#end - this.#start;

    if (this.#end + bytes.byteLength > buffer.byteLength) {
      const requiredLength = unreadLength + bytes.byteLength;
      let capacity = buffer.byteLength;

      while (capacity < requiredLength) capacity *= 2;
      if (capacity === buffer.byteLength) {
        buffer.copyWithin(0, this.#start, this.#end);
      } else {
        const largerBuffer = new Uint8Array(capacity);

        largerBuffer.set(buffer.subarray(this.#start, this.#end));
        buffer = this.#buffer = largerBuffer;
      }

      this.#start = 0;
      this.#end = unreadLength;
    }

    buffer.set(bytes, this.#end);
    this.#end += bytes.byteLength;

    return buffer;
  }
}
