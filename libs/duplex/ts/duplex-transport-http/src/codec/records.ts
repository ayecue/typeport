import { LengthEnvelope } from '@typeport/typecast-binary';
import { StreamError } from '@typeport/typecast-core';
import { RecordStream } from '@typeport/typecast-stream';

import { CodecError } from './error.js';
import { Sequence } from './sequence.js';

export type BatchListener = (sequence: bigint, batch: Uint8Array) => void;

const EMPTY = new Uint8Array(0);
const ENVELOPE = LengthEnvelope.instance;

export const Records = {
  MAX_LENGTH: RecordStream.DEFAULT_MAX_RECORD_BYTES,
  HEARTBEAT: Uint8Array.of(0),

  /** Largest batch whose sequence and length prefix fit in `available` bytes. */
  getBatchCapacity(sequence: bigint, available: number): number {
    const bounded = Math.min(available, Records.MAX_LENGTH + ENVELOPE.maxHeaderBytes);
    let length = Math.max(0, bounded - Sequence.measure(BigInt(Math.max(0, bounded))));

    // Removing the prefix can move the length below a varuint boundary.
    if (length + 1 + Sequence.measure(BigInt(length + 1)) <= bounded) length++;

    return Math.max(0, Math.min(length, Records.MAX_LENGTH) - Sequence.measure(sequence));
  },

  /** Returns `undefined` if the batch exceeds the length limit of a record. */
  createPrefix(sequence: bigint, batchLength: number): Uint8Array | undefined {
    const sequenceLength = Sequence.measure(sequence);
    const length = sequenceLength + batchLength;

    if (length > Records.MAX_LENGTH) return undefined;

    const header = ENVELOPE.createHeader(length);
    const prefix = new Uint8Array(header.byteLength + sequenceLength);

    prefix.set(header);
    Sequence.write(prefix, header.byteLength, sequence);

    return prefix;
  },

  decode(record: Uint8Array): { readonly sequence: bigint; readonly batch: Uint8Array } {
    const { sequence, end } = Sequence.read(record);
    const batch = record.subarray(end);

    if (sequence === 0n || batch.byteLength === 0) throw new CodecError();

    return { sequence, batch };
  },

  /** Yields the batches of a POST body. Throws `CodecError` at an empty, oversized or incomplete batch. */
  *split(body: Uint8Array): Generator<Uint8Array, void, undefined> {
    for (let offset = 0; offset < body.byteLength;) {
      const span = Records.findBatch(body, offset);

      yield body.subarray(span.start, span.end);
      offset = span.next;
    }
  },

  findBatch(body: Uint8Array, offset: number): { readonly start: number; readonly end: number; readonly next: number } {
    let span;

    try {
      span = ENVELOPE.findRecord(body, offset, body.byteLength, Records.MAX_LENGTH);
    } catch (cause) {
      throw new CodecError({ cause });
    }

    if (span === undefined || span.start === span.end) throw new CodecError();

    return span;
  }
} as const;

/** Reads sequenced records across arbitrary chunk boundaries. */
export class RecordReader {
  readonly #stream: RecordStream;
  readonly #allowsHeartbeats: boolean;

  /** `limit` covers the sequence and the batch of a record. */
  constructor(limit: number, allowsHeartbeats: boolean) {
    this.#stream = new RecordStream(ENVELOPE, limit);
    this.#allowsHeartbeats = allowsHeartbeats;
  }

  /** Stops after the batch during which `isPaused` became true. `resume` continues with the remaining input. */
  process(chunk: Uint8Array, receive: BatchListener, isPaused?: () => boolean): void {
    try {
      this.#stream.process(chunk, (record) => this.#readRecord(record, receive), undefined, isPaused);
    } catch (error) {
      if (!(error instanceof StreamError)) throw error;
      throw new CodecError({ cause: error });
    }
  }

  resume(receive: BatchListener, isPaused?: () => boolean): void {
    this.process(EMPTY, receive, isPaused);
  }

  finish(): void {
    if (!this.#stream.isEmpty) throw new CodecError();
  }

  #readRecord(record: Uint8Array, receive: BatchListener): void {
    if (record.byteLength === 0 && this.#allowsHeartbeats) return;

    const { sequence, batch } = Records.decode(record);

    receive(sequence, batch);
  }
}
