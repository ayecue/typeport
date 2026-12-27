import { ErrorCode } from '@typeport/duplex-core';
import { BATCH_RECEIVE_TAG, PortRecordCodec } from '@typeport/duplex-local-messaging';
import { handleError } from '@typeport/handle-error';

/** Only the receipt for the outstanding post can release the shared transport reader. */
export class RelayPort {
  readonly remote: MessagePort;
  readonly #local: MessagePort;
  readonly #forward: (bytes: Uint8Array) => void;
  readonly #close: (reason: ErrorCode) => void;
  #receipt: (() => void) | undefined;
  #closed = false;
  #posting = false;
  #received = false;

  constructor(forward: (bytes: Uint8Array) => void, close: (reason: ErrorCode) => void) {
    const { port1, port2 } = new MessageChannel();

    this.remote = port2;
    this.#local = port1;
    this.#forward = forward;
    this.#close = close;
  }

  open(): void {
    this.#local.addEventListener('close', this.#handleClose);
    this.#local.onmessage = ({ data }: MessageEvent) => this.#receive(data);
  }

  readonly #handleClose = (): void => this.#close(ErrorCode.ConnectionLoss);

  send(batch: Uint8Array, acknowledge: () => void): void {
    this.#receipt = acknowledge;
    this.#posting = true;
    try {
      this.#local.postMessage(batch, [batch.buffer]);
    } catch {
      return this.#close(ErrorCode.ConnectionLoss);
    } finally {
      this.#posting = false;
    }

    if (!this.#received) return;
    this.#complete();
  }

  acknowledge(): void {
    try {
      this.#local.postMessage(BATCH_RECEIVE_TAG);
    } catch {
      this.#close(ErrorCode.ConnectionLoss);
    }
  }

  #receive(data: unknown): void {
    if (this.#closed) return;
    if (data === BATCH_RECEIVE_TAG) {
      if (this.#posting) this.#received = true;
      else this.#complete();

      return;
    }

    const reason = PortRecordCodec.decodeDisconnect(data);

    if (reason !== undefined) return this.#close(reason);

    const bytes = PortRecordCodec.decodeBatch(data);

    if (bytes === undefined) return;
    this.#forward(bytes);
  }

  #complete(): void {
    const receipt = this.#receipt;

    this.#received = false;
    this.#receipt = undefined;
    receipt?.();
  }

  disconnect(reason: ErrorCode): void {
    if (this.#closed) return;
    this.#closed = true;
    try {
      this.#cleanup(() => this.#local.removeEventListener('close', this.#handleClose));
      this.#cleanup(() => {
        this.#local.onmessage = null;
      });
      this.#cleanup(() => this.#local.postMessage(PortRecordCodec.encodeDisconnect(reason)));
      this.#cleanup(() => this.#local.close());
    } finally {
      this.#complete();
    }
  }

  #cleanup(run: () => void): void {
    try {
      run();
    } catch (error) {
      handleError(error, this);
    }
  }
}
