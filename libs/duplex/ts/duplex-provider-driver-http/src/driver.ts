import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { Driver, Submission, type Receiver, type RecordCapacity } from '@typeport/duplex-transport';
import { DOWNSTREAM_MODES, HTTP_STREAM_WINDOW, type Downstream } from '@typeport/duplex-transport-http';

import type { Session } from './session.js';

export type { RecordCapacity } from '@typeport/duplex-transport';

export class HttpDriver extends Driver {
  readonly transport: string;
  readonly capabilities = Capabilities.PROVIDER | Capabilities.PERSISTENT;
  readonly streamWindow = HTTP_STREAM_WINDOW;
  readonly #session: Session;

  constructor(session: Session, downstream: Downstream) {
    super();
    this.#session = session;
    this.transport = DOWNSTREAM_MODES[downstream].transport;
  }

  open(receiver: Receiver): () => void {
    this.#session.connect(receiver);

    return () => this.#session.finish();
  }

  dispose(): void {
    this.#session.disconnect();
  }

  /** The session outlasts its channels, so the receiver stays open without them. */
  setIdle(): void {}

  submit(batch: Uint8Array): Submission {
    if (!this.#session.isConnected) return Submission.fail(ErrorCode.ConnectionLoss);

    return this.#session.send(batch) ? Submission.UNTRACKED : Submission.fail(ErrorCode.Overload);
  }

  /** `undefined` once no sequence remains. */
  override get recordCapacity(): RecordCapacity | undefined {
    return this.#session.backlog.capacity;
  }

  override get isWritable(): boolean {
    return this.#session.isConnected;
  }

  override get notifiesCapacity(): boolean {
    return this.#session.isConnected && this.#session.backlog.hasRetainedRecords;
  }

  override getQueuedBytes(): number {
    return this.#session.backlog.outstandingBytes;
  }

  override pause(): void {
    this.#session.pauseReading();
  }

  override resume(): void {
    this.#session.resumeReading();
  }
}
