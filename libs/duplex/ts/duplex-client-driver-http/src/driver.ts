import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';
import { DOWNSTREAM_MODES, HTTP_STREAM_WINDOW } from '@typeport/duplex-transport-http';

import { HttpConnection } from './connection.js';
import { HttpSettings, type HttpOptions } from './options.js';

export class HttpDriver extends Driver {
  readonly transport: string;
  readonly capabilities = Capabilities.CLIENT | Capabilities.PERSISTENT;
  readonly streamWindow = HTTP_STREAM_WINDOW;
  readonly #settings: HttpSettings;
  #connection: HttpConnection | undefined;
  #isPaused = false;
  #isDisposed = false;

  constructor(options: HttpOptions) {
    super();
    this.#settings = new HttpSettings(options);
    this.transport = DOWNSTREAM_MODES[options.downstream].transport;
  }

  open(receiver: Receiver): () => void {
    if (this.#isDisposed) throw new TypeError('the driver is disposed');
    this.#connection?.close();

    const connection = new HttpConnection(this.#settings, receiver);

    if (this.#isPaused) connection.pause();
    this.#connection = connection;

    return () => {
      if (this.#connection === connection) this.#connection = undefined;
      connection.close();
    };
  }

  /** Permanently releases the connection, also if the driver never opened. */
  dispose(): void {
    this.#isDisposed = true;
    this.#connection?.close();
    this.#connection = undefined;
  }

  /** Closing the receiver without channels would cancel the POST that contains the last Close. */
  setIdle(): void {}

  submit(batch: Uint8Array): Submission {
    return this.#connection?.submit(batch) ?? Submission.fail(ErrorCode.ConnectionLoss);
  }

  override get notifiesCapacity(): boolean {
    return this.#connection?.notifiesCapacity ?? false;
  }

  override getQueuedBytes(): number {
    return this.#connection?.queuedBytes ?? 0;
  }

  override pause(): void {
    this.#isPaused = true;
    this.#connection?.pause();
  }

  override resume(): void {
    this.#isPaused = false;
    this.#connection?.resume();
  }
}
