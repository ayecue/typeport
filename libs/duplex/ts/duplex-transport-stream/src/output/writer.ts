import type { Writable } from 'node:stream';

import { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory, Submission, type Receiver } from '@typeport/duplex-transport';
import { CONTINUATION, LengthEnvelope } from '@typeport/typecast-binary';
import { RecordStream } from '@typeport/typecast-stream';

import { StreamBinding } from '../binding.js';
import { RecordCompletion } from './completion.js';

export class StreamWriter {
  readonly #output: Writable;
  #needsDrain = false;
  #closed = false;

  constructor(
    private readonly binding: StreamBinding,
    private readonly receiver: Receiver,
    private readonly disconnect: (category?: FailureCategory.Write) => void
  ) {
    this.#output = binding.output;
  }

  get needsDrain(): boolean {
    return this.#needsDrain || this.#output.writableNeedDrain;
  }

  open(): void {
    this.#needsDrain = this.#output.writableNeedDrain;
    this.#output.on('error', this.#handleEnd);
    this.#output.on('close', this.#handleEnd);
    this.#output.on('drain', this.#handleDrain);
  }

  close(): void {
    this.#closed = true;
    this.#output.off('drain', this.#handleDrain);
    // Node emits 'error' after a failed write callback, even after input EOF.
    if (!this.#output.closed && (this.binding.hasPendingWrites || this.#output.errored)) return;
    this.#detach();
  }

  readonly #handleDrain = (): void => {
    if (this.#closed) return;
    this.#needsDrain = false;
    this.receiver.resumeWrites?.();
  };

  readonly #handleEnd = (): void => {
    this.#detach();
    // Only the write callback can attribute an error to a particular record.
    if (this.#closed) return;
    this.disconnect();
  };

  #detach(): void {
    this.#output.off('error', this.#handleEnd);
    this.#output.off('close', this.#handleEnd);
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    if (this.#closed || !this.#output.writable) return Submission.fail(ErrorCode.ConnectionLoss);
    if (this.needsDrain || batch.length > RecordStream.DEFAULT_MAX_RECORD_BYTES)
      return Submission.fail(ErrorCode.Overload);

    const completion = new RecordCompletion((inline, isFailure) => {
      this.binding.finishWrite();
      if (this.#closed) {
        if (!this.binding.hasPendingWrites && !isFailure) this.#detach();

        return;
      }

      if (inline) return;
      if (isFailure) this.disconnect(FailureCategory.Write);
      else this.receiver.completeWrite?.(sequence);
    });

    this.binding.beginWrite();
    try {
      this.#writeRecord(batch, completion);
    } catch {
      return completion.fail();
    }

    return completion.finish();
  }

  #writeRecord(batch: Uint8Array, completion: RecordCompletion): void {
    const stream = this.#output;
    const { complete } = completion;

    if (batch.length < CONTINUATION) {
      const record = Buffer.allocUnsafe(batch.length + 1);

      record[0] = batch.length;
      record.set(batch, 1);
      this.#needsDrain = !stream.write(record, complete);

      return;
    }

    const header = LengthEnvelope.instance.createHeader(batch.length);

    // Combine the prefix and record into one write if the prefix alone would reach the high water mark.
    if (
      batch.length >= Buffer.poolSize / 2 &&
      StreamBinding.isSocket(stream) &&
      stream.writableLength + header.length < stream.writableHighWaterMark
    ) {
      stream.cork();
      try {
        if (!stream.write(header)) throw new Error('Socket stopped accepting a record prefix');
        this.#needsDrain = !stream.write(batch, complete);
        completion.markAccepted();
      } finally {
        stream.uncork();
      }

      return;
    }

    this.#needsDrain = !stream.write(Buffer.concat([header, batch]), complete);
  }
}
