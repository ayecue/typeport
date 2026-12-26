import type { RecordCapacity } from '@typeport/duplex-transport';
import { Records } from '@typeport/duplex-transport-http';

const MAX_SEQUENCE = 0xffff_ffff_ffff_ffffn;
const MIN_ALLOCATION = 4 * 1024;
const MIN_COMPACTION = 1024;

/** Retains accepted records until the client acknowledges them, because it can request them again. */
export class Backlog {
  readonly #limit: number;
  #bytes = new Uint8Array(0);
  /** Total length of the records dropped from the front of `#bytes`. The offsets below include it. */
  #base = 0;
  #start = 0;
  #end = 0;
  #handoffOffset = 0;
  /** End offsets of the records after `#acknowledged`, from `#first`. */
  #ends: number[] = [];
  #first = 0;
  #acknowledged: bigint;
  #lastHandoff: bigint;

  constructor(limit: number, acknowledged = 0n) {
    this.#limit = limit;
    this.#acknowledged = acknowledged;
    this.#lastHandoff = acknowledged;
  }

  get lastSequence(): bigint {
    return this.#acknowledged + BigInt(this.#recordCount);
  }

  get lastAcknowledged(): bigint {
    return this.#acknowledged;
  }

  get hasRetainedRecords(): boolean {
    return this.#recordCount > 0;
  }

  /** Bytes that no response contained yet. */
  get outstandingBytes(): number {
    return this.#end - this.#handoffOffset;
  }

  /** Batch bytes, without the sequence and length prefix of the next record. */
  get capacity(): RecordCapacity | undefined {
    const last = this.lastSequence;

    if (last === MAX_SEQUENCE) return undefined;

    return {
      available: Records.getBatchCapacity(last + 1n, this.#limit - this.#retainedBytes),
      limit: Records.getBatchCapacity(last + 1n, this.#limit)
    };
  }

  get #recordCount(): number {
    return this.#ends.length - this.#first;
  }

  get #retainedBytes(): number {
    return this.#end - this.#start;
  }

  push(batch: Uint8Array): boolean {
    const last = this.lastSequence;

    if (last === MAX_SEQUENCE) return false;

    const prefix = Records.createPrefix(last + 1n, batch.byteLength);

    if (prefix === undefined) return false;

    const length = prefix.byteLength + batch.byteLength;

    if (length > this.#limit - this.#retainedBytes) return false;
    this.#reserve(length);
    this.#bytes.set(prefix, this.#end - this.#base);
    this.#bytes.set(batch, this.#end - this.#base + prefix.byteLength);
    this.#end += length;
    this.#ends.push(this.#end);

    return true;
  }

  /** Returns true if this released records. */
  acknowledge(sequence: bigint): boolean {
    this.recordHandoff(sequence);

    const index = this.#findIndex(sequence);
    const released = index - this.#first;

    if (released <= 0) return false;
    this.#start = this.#ends[index - 1]!;
    this.#acknowledged += BigInt(released);
    this.#first = index;
    if (this.#recordCount === 0) {
      this.#ends = [];
      this.#first = 0;
      this.#bytes = new Uint8Array(0);
      this.#base = this.#end;
    } else if (this.#first >= MIN_COMPACTION && this.#first * 2 >= this.#ends.length) {
      this.#ends = this.#ends.slice(this.#first);
      this.#first = 0;
    }

    return true;
  }

  /** Returns true if this reduced the outstanding bytes. */
  recordHandoff(sequence: bigint): boolean {
    const last = this.lastSequence;
    const handoff = sequence < last ? sequence : last;

    if (handoff <= this.#lastHandoff) return false;
    this.#lastHandoff = handoff;
    this.#handoffOffset = this.#ends[this.#findIndex(handoff) - 1]!;

    return true;
  }

  /** Copies the records after `sequence`, or returns `undefined` without any. */
  collect(sequence: bigint): { readonly records: Uint8Array<ArrayBuffer>; readonly last: bigint } | undefined {
    const index = this.#findIndex(sequence);

    if (index >= this.#ends.length) return undefined;

    const start = index === this.#first ? this.#start : this.#ends[index - 1]!;

    return { records: this.#bytes.slice(start - this.#base, this.#end - this.#base), last: this.lastSequence };
  }

  /** Index of the first record after `sequence`. */
  #findIndex(sequence: bigint): number {
    if (sequence <= this.#acknowledged) return this.#first;
    if (sequence >= this.lastSequence) return this.#ends.length;

    return this.#first + Number(sequence - this.#acknowledged);
  }

  #reserve(length: number): void {
    if (this.#end - this.#base + length <= this.#bytes.byteLength) return;

    const retained = this.#bytes.subarray(this.#start - this.#base, this.#end - this.#base);
    const required = retained.byteLength + length;

    // Moving at most half of the buffer keeps the copies linear in the bytes pushed.
    if (required * 2 <= this.#bytes.byteLength)
      this.#bytes.copyWithin(0, this.#start - this.#base, this.#end - this.#base);
    else {
      const bytes = new Uint8Array(Math.max(MIN_ALLOCATION, Math.min(this.#limit, required * 2), required));

      bytes.set(retained);
      this.#bytes = bytes;
    }

    this.#base = this.#start;
  }
}
