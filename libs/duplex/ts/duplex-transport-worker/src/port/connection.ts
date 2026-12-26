import { ErrorCode } from '@typeport/duplex-core';
import { Submission, type Receiver } from '@typeport/duplex-transport';
import { BATCH_RECEIVED, PortRecordCodec } from '@typeport/duplex-local-messaging';

import { Cleanup } from '../cleanup.js';
import type { MessageListener, MessageTarget } from './target.js';
import { PortOwnership } from './ownership.js';
import { PortPost } from './post.js';

export class PortConnection {
  readonly #target: MessageTarget & { ref?(): void; unref?(): void };
  readonly #port: MessagePort | undefined;
  readonly #release: () => void;
  #receiver: Receiver | undefined;
  #opening = true;
  #idle = false;
  #pendingBytes = 0;
  #pendingSequence: number | undefined;
  #readsPaused = false;
  #startPaused = false;
  #initialBatch: Uint8Array | undefined;
  #receiving = false;
  #ackPending = false;
  #submitting = false;
  #posting = false;

  /** Takes the port without using it. Only `start` installs listeners. */
  constructor(target: MessageTarget) {
    this.#target = target;
    this.#port = typeof MessagePort !== 'undefined' && target instanceof MessagePort ? target : undefined;
    this.#release = PortOwnership.acquire(target, () => {
      if (!this.#idle || !this.isWritable || this.#readsPaused || this.#receiving || this.#ackPending || this.#posting)
        return;
      this.#disconnect(ErrorCode.ConnectionLoss);
    });
  }

  start(receiver: Receiver, paused: boolean): void {
    this.#startPaused = paused;
    this.#readsPaused = paused;
    this.#receiver = receiver;
    try {
      this.#port?.addEventListener('close', this.#handleClose);
      if (this.#receiver === undefined) return;
      this.#target.addEventListener('message', this.#handleMessage);
      if (this.#receiver !== undefined) this.#target.start?.();
    } catch (error) {
      this.close();
      throw error;
    } finally {
      this.#opening = false;
    }
  }

  close(): void {
    this.#detach(true);
  }

  /** Gives up a port that was never started, so its peer hears nothing. */
  release(): void {
    this.#release();
  }

  #detach(notifyPeer: boolean): void {
    if (this.#receiver === undefined) return;
    this.#receiver = undefined;
    this.#initialBatch = undefined;
    this.#ackPending = false;
    this.#pendingSequence = undefined;
    this.#pendingBytes = 0;

    // Reentrant listeners must see a closed connection. Keep ownership through the final post.
    const cleanup = new Cleanup();

    cleanup.run(() => this.#target.removeEventListener('message', this.#handleMessage));
    cleanup.run(() => this.#port?.removeEventListener('close', this.#handleClose));
    try {
      if (notifyPeer)
        PortPost.run(() => this.#target.postMessage(PortRecordCodec.encodeDisconnect(ErrorCode.ConnectionLoss)));
    } finally {
      this.#release();
    }
  }

  #disconnect(reason: ErrorCode, notifyPeer = false): void {
    const receiver = this.#receiver;

    try {
      this.#detach(notifyPeer);
    } finally {
      receiver?.handleDisconnect(reason);
    }
  }

  readonly #handleClose = () => this.#dispatch(undefined, true);

  readonly #handleMessage: MessageListener = ({ data }) => this.#dispatch(data, false);

  #dispatch(data: unknown, closed: boolean): void {
    const receiver = this.#receiver;

    if (receiver === undefined) return;
    try {
      if (closed) this.#disconnect(ErrorCode.ConnectionLoss);
      else this.#receive(data, receiver);
    } catch (error) {
      PortPost.rethrowCallbackError(error);
    }
  }

  #receive(data: unknown, receiver: Receiver): void {
    if (data === BATCH_RECEIVED) {
      const sequence = this.#pendingSequence;

      if (sequence === undefined) return;
      this.#pendingBytes = 0;
      this.#pendingSequence = undefined;
      // Only a submission that already returned Pending may call completeWrite.
      if (this.#submitting) return;
      if (receiver.completeWrite !== undefined) receiver.completeWrite(sequence);
      else receiver.resumeWrites?.();

      return;
    }

    const reason = PortRecordCodec.decodeDisconnect(data);

    if (reason !== undefined) return this.#disconnect(reason);

    const bytes = PortRecordCodec.decodeBatch(data);

    if (bytes === undefined) return;
    if (this.#receiving || this.#ackPending || this.#initialBatch !== undefined)
      return this.#disconnect(ErrorCode.ConnectionLoss, true);
    // Keep processing receipts and disconnects. The peer owns only one unacknowledged batch.
    if (this.#startPaused) {
      this.#initialBatch = bytes;

      return;
    }

    this.#deliver(bytes, receiver);
  }

  #deliver(bytes: Uint8Array, receiver: Receiver): void {
    this.#receiving = true;
    try {
      receiver.receive(bytes);
    } finally {
      this.#receiving = false;
    }

    if (this.#receiver === undefined) return;
    this.#ackPending = true;
    // A synchronous start can end the transport before it has the disposer returned by open().
    if (this.#opening) queueMicrotask(() => this.#acknowledge());
    else this.#acknowledge();
  }

  #acknowledge(): void {
    if (!this.#ackPending || this.#readsPaused || this.#opening) return;
    this.#ackPending = false;
    if (this.#post(BATCH_RECEIVED)) return;
    this.#disconnect(ErrorCode.ConnectionLoss, true);
  }

  setIdle(idle: boolean): void {
    if (this.#receiver === undefined) return;
    this.#idle = idle;
    if (idle) this.#target.unref?.();
    else this.#target.ref?.();
  }

  pause(): void {
    if (this.#receiver === undefined) return;
    this.#readsPaused = true;
  }

  resume(): void {
    this.#startPaused = false;
    this.#readsPaused = false;

    const batch = this.#initialBatch;

    if (batch !== undefined && this.#receiver !== undefined) {
      this.#initialBatch = undefined;

      return this.#deliver(batch, this.#receiver);
    }

    this.#acknowledge();
  }

  get isWritable(): boolean {
    return !this.#submitting && this.#pendingSequence === undefined;
  }

  get queuedBytes(): number {
    return this.#pendingBytes;
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    if (this.#receiver === undefined || !this.isWritable) return Submission.fail(ErrorCode.ConnectionLoss);
    this.#pendingBytes = batch.byteLength;
    this.#pendingSequence = sequence;
    this.#submitting = true;
    try {
      if (this.#post(batch) && this.#receiver !== undefined)
        return this.#pendingSequence === undefined ? Submission.COMPLETE : Submission.PENDING;
    } catch (error) {
      // The peer's callback can belong to another runtime. Abort before its exception reaches write accounting.
      new Cleanup().run(() => this.#disconnect(ErrorCode.ConnectionLoss, true));
      throw error;
    } finally {
      this.#submitting = false;
    }

    // A peer disconnect wins over a later throw from the same post.
    if (this.#receiver === undefined) return Submission.fail(ErrorCode.ConnectionLoss);
    this.close();

    return Submission.fail(ErrorCode.ConnectionLoss, 'write');
  }

  #post(message: Uint8Array | typeof BATCH_RECEIVED): boolean {
    const posting = this.#posting;

    this.#posting = true;
    try {
      return PortPost.run(() => {
        if (message === BATCH_RECEIVED) return this.#target.postMessage(message);

        // Transferring a view would detach and expose the rest of its backing store.
        const bytes =
          message.buffer instanceof ArrayBuffer && message.buffer.byteLength === message.byteLength
            ? message
            : new Uint8Array(message);

        this.#target.postMessage(bytes, [bytes.buffer as ArrayBuffer]);
      });
    } finally {
      this.#posting = posting;
    }
  }
}
