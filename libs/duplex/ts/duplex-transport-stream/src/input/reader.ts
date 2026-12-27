import type { Readable } from 'node:stream';

import { FailureCategory, type Receiver } from '@typeport/duplex-transport';
import { LengthEnvelope } from '@typeport/typecast-binary';
import { RecordStream } from '@typeport/typecast-stream';

import { ReadGate } from './gate.js';

export class StreamReader {
  readonly #stream = new RecordStream(LengthEnvelope.instance);
  readonly #gate: ReadGate;
  readonly #receive: Receiver['receive'];
  readonly #reuse: Receiver['receiveReusable'];
  #ended = false;
  #closed = false;
  #processing = false;
  #delivering = false;

  constructor(
    private readonly input: Readable,
    receiver: Receiver,
    private readonly disconnect: (category?: FailureCategory.Read | FailureCategory.Framing) => void,
    private readonly finish: () => void
  ) {
    this.#gate = new ReadGate(input);
    this.#receive = (batch) => {
      this.#delivering = true;
      receiver.receive(batch);
      this.#delivering = false;
    };

    const reuse = receiver.receiveReusable?.bind(receiver);

    if (!reuse) return;
    this.#reuse = (batch) => {
      this.#delivering = true;

      const reusable = reuse(batch);

      this.#delivering = false;

      return reusable;
    };
  }

  get hasEnded(): boolean {
    return this.#ended;
  }

  open(): void {
    this.input.prependListener('error', this.#handleError);
    this.input.on('close', this.#handleClose);
    this.input.on('end', this.#handleEnd);
    if (this.input.readableEnded) return this.#handleEnd();
    if (this.input.destroyed) return this.#handleClose();
    this.input.on('data', this.#handleData);
    if (this.#shouldStop() || !this.input.isPaused()) return;
    this.input.resume();
  }

  close(): void {
    this.#closed = true;
    this.input.off('data', this.#handleData);
    this.input.off('end', this.#handleEnd);
    this.input.off('error', this.#handleError);
    this.input.off('close', this.#handleClose);
    // Removing the last data handler alone does not exit Node's flowing mode.
    if (this.input.destroyed) return;
    if (this.input.listenerCount('data') === 0) return this.#gate.pause();
    if (!this.#gate.isPaused()) return;
    this.input.resume();
  }

  pause(): void {
    this.#gate.pause();
  }

  resume(): void {
    this.#gate.resume(() => {
      if (this.#processing) return;
      this.#handleData(new Uint8Array());
    });
  }

  readonly #shouldStop = (): boolean => this.#closed || this.#gate.isPaused();

  readonly #handleData = (bytes: Uint8Array): void => {
    if (this.#closed) return;
    if (!(bytes instanceof Uint8Array)) return this.disconnect(FailureCategory.Framing);
    this.#processing = true;
    try {
      this.#stream.process(bytes, this.#receive, this.#reuse, this.#shouldStop);
    } catch (error) {
      if (this.#delivering) throw error;

      return this.disconnect(FailureCategory.Framing);
    } finally {
      this.#processing = false;
      this.#delivering = false;
    }

    if (!this.#ended) return;
    this.#handleEnd();
  };

  readonly #handleEnd = (): void => {
    this.#ended = true;
    if (this.#processing || this.#shouldStop()) return;
    if (!this.#stream.isEmpty) return this.disconnect(FailureCategory.Framing);
    this.finish();
  };

  readonly #handleError = (): void => this.disconnect(FailureCategory.Read);

  readonly #handleClose = (): void => {
    if (this.#ended) return;
    this.disconnect();
  };
}
