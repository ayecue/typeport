import {
  Driver,
  Submission,
  Transport,
  WriteCompletion,
  type Receiver,
  type TransportOptions
} from '@typeport/duplex-transport';
import { ErrorCode, type Capabilities } from '@typeport/duplex-core';

import { WorkerAttachment } from '../attachment.js';
import { PortConnection } from './connection.js';
import type { MessageTarget } from './target.js';

export type PreparedPort = ReturnType<typeof Transport.prepare>;

export class PortDriver extends Driver {
  readonly transport = 'worker';
  declare readonly capabilities: Capabilities;
  override readonly writeCompletion = WriteCompletion.Tracked;
  readonly #target: MessageTarget;
  #connection: PortConnection | undefined;
  #reservation: PortConnection | undefined;
  #isDisposed = false;
  #paused = false;

  /** Reserves the port until opened or disposed, including when passed directly to Transport.prepare. */
  constructor(target: MessageTarget, attachments: readonly WorkerAttachment[]) {
    super();
    // The field of the base class is writable, and a redefinition retains every attribute it doesn't name.
    Object.defineProperty(this, 'capabilities', {
      value: WorkerAttachment.combine(attachments),
      writable: false,
      configurable: false
    });
    this.#target = target;
    this.#reservation = new PortConnection(target);
  }

  /** Takes the port at once, but neither reads nor writes until the owner starts. */
  static prepare(
    target: MessageTarget,
    attachments: readonly WorkerAttachment[],
    options?: TransportOptions
  ): PreparedPort {
    const driver = new PortDriver(target, attachments);

    try {
      return Transport.prepare(driver, options);
    } catch (error) {
      driver.dispose();
      throw error;
    }
  }

  override get reportsSubmissionFailures(): boolean {
    return true;
  }

  open(receiver: Receiver): () => void {
    if (this.#isDisposed) throw new Error('The port driver was disposed');

    // A listener or receive callback can outlive its subscription, even on the same driver.
    const connection = this.#reservation ?? new PortConnection(this.#target);

    this.#reservation = undefined;
    this.#connection = connection;
    connection.start(receiver, this.#paused);

    return () => connection.close();
  }

  /** Releases the reservation and connection without disposing the port itself. */
  dispose(): void {
    this.#isDisposed = true;
    this.#reservation?.release();
    this.#reservation = undefined;
    this.#connection?.close();
  }

  setIdle(idle: boolean): void {
    this.#connection?.setIdle(idle);
  }

  override pause(): void {
    this.#paused = true;
    this.#connection?.pause();
  }

  override resume(): void {
    this.#paused = false;
    this.#connection?.resume();
  }

  override get isWritable(): boolean {
    return this.#connection?.isWritable ?? false;
  }

  override getQueuedBytes(): number {
    return this.#connection?.queuedBytes ?? 0;
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    return this.#connection?.submit(batch, sequence) ?? Submission.fail(ErrorCode.ConnectionLoss);
  }
}
