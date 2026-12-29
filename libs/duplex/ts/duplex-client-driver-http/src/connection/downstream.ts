import {
  CodecError,
  Cursor,
  DOWNSTREAM_MODES,
  EventReader,
  RecordReader,
  Downstream
} from '@typeport/duplex-transport-http';

import type { HttpSettings } from '../options.js';

const NO_CONTENT = 204;

export interface DownstreamTarget {
  readonly isClosed: boolean;
  receive(batch: Uint8Array): void;
}

/** Delivers the records of POST and GET responses in sequence. */
export class DownstreamReader {
  readonly #downstream: Downstream;
  readonly #maxRecordBytes: number;
  readonly #target: DownstreamTarget;
  readonly #cursor = new Cursor();
  readonly #isBlocked = (): boolean => this.#isPaused || this.#target.isClosed;
  readonly #handleBatch = (sequence: bigint, batch: Uint8Array): void => this.#deliver(sequence, batch);
  #isPaused = false;
  #continue: (() => void)[] = [];

  constructor(settings: HttpSettings, target: DownstreamTarget) {
    this.#downstream = settings.downstream;
    this.#maxRecordBytes = settings.maxRecordBytes;
    this.#target = target;
  }

  get sequence(): bigint {
    return this.#cursor.sequence;
  }

  pause(): void {
    this.#isPaused = true;
  }

  resume(): void {
    this.#isPaused = false;
    this.#releaseReaders();
  }

  close(): void {
    this.#releaseReaders();
  }

  async wait(): Promise<void> {
    while (this.#isPaused && !this.#target.isClosed)
      await new Promise<void>((resolve) => {
        this.#continue.push(resolve);
      });
  }

  async read(body: ReadableStream<Uint8Array> | undefined, response: Response): Promise<void> {
    if (response.status === NO_CONTENT) return;
    this.#checkContentType(response);
    if (body === undefined) return;

    const records =
      this.#downstream === Downstream.Events
        ? new EventReader(this.#maxRecordBytes)
        : new RecordReader(this.#maxRecordBytes, this.#downstream === Downstream.Stream);
    const reader = body.getReader();

    for (;;) {
      await this.wait();
      if (this.#target.isClosed) return;

      const { done, value } = await reader.read();

      if (done) break;
      // A read can finish after the reader paused.
      await this.wait();
      if (this.#target.isClosed) return;
      records.process(value, this.#handleBatch, this.#isBlocked);
      while (this.#isPaused && !this.#target.isClosed) {
        await this.wait();
        if (this.#target.isClosed) return;
        records.resume(this.#handleBatch, this.#isBlocked);
      }
    }

    if (this.#target.isClosed) return;
    records.finish();
  }

  #deliver(sequence: bigint, batch: Uint8Array): void {
    if (this.#target.isClosed) return;
    if (this.#cursor.advance(sequence)) this.#target.receive(batch);
    // Only a poll can overtake a second response that contains the missing sequence.
    else if (sequence > this.#cursor.sequence && this.#downstream !== Downstream.LongPoll) throw new CodecError();
  }

  #checkContentType(response: Response): void {
    const contentType = response.headers.get('content-type')?.split(';')[0]!.trim().toLowerCase();

    if (contentType !== DOWNSTREAM_MODES[this.#downstream].contentType) throw new CodecError();
  }

  #releaseReaders(): void {
    const readers = this.#continue;

    this.#continue = [];
    for (const resume of readers) resume();
  }
}
