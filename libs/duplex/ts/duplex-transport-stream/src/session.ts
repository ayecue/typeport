import type { FailureCategory, Receiver } from '@typeport/duplex-transport';

import type { StreamBinding } from './binding.js';
import { StreamReader } from './input/reader.js';
import { StreamWriter } from './output/writer.js';

export class StreamSession {
  readonly reader: StreamReader;
  readonly writer: StreamWriter;
  #closed = false;

  constructor(
    private readonly binding: StreamBinding,
    private readonly receiver: Receiver,
    private readonly release: () => void
  ) {
    this.reader = new StreamReader(binding.input, receiver, this.#disconnect, this.#finish);
    this.writer = new StreamWriter(binding, receiver, (category) => {
      // A paused final read can still contain complete records after the socket has closed.
      if (category === undefined && this.reader.hasEnded) return;
      this.#disconnect(category);
    });
  }

  open(paused: boolean): void {
    this.writer.open();
    if (paused) this.reader.pause();
    this.reader.open();
  }

  readonly close = (): void => {
    if (this.#closed) return;
    this.#closed = true;
    this.binding.cleanup.run(
      () => this.reader.close(),
      () => this.writer.close(),
      this.release
    );
  };

  readonly #disconnect = (category?: FailureCategory): void => {
    if (this.#closed) return;
    this.binding.cleanup.abort(this.close);
    this.receiver.handleDisconnect(undefined, category);
  };

  readonly #finish = (): void => {
    if (this.#closed) return;
    this.binding.cleanup.abort(this.close);
    if (this.receiver.handleEndOfStream) this.receiver.handleEndOfStream();
    else this.receiver.handleDisconnect();
  };
}
