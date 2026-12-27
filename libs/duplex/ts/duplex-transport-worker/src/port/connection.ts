import { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory, Submission, type Receiver } from '@typeport/duplex-transport';
import { BATCH_RECEIVE_TAG, PortRecordCodec } from '@typeport/duplex-local-messaging';

import { Cleanup } from '../cleanup.js';
import type { MessageListener, MessageTarget } from './target.js';
import { PortOwnership } from './ownership.js';
import { PortPost } from './post.js';

enum PortState {
  None = 0,
  IsAttaching = 1 << 0,
  Idle = 1 << 1,
  ReadPause = 1 << 2,
  StartPause = 1 << 3,
  IsReceiving = 1 << 4,
  AckPending = 1 << 5,
  IsSubmitting = 1 << 6,
  ActivePost = 1 << 7
}

const RECEIVE_BUSY = PortState.IsReceiving | PortState.AckPending;
const HANDOFF_MASK = PortState.Idle | PortState.ReadPause | RECEIVE_BUSY | PortState.ActivePost;
const RECEIPT_MASK = PortState.AckPending | PortState.ReadPause | PortState.IsAttaching;
const PAUSE_MASK = PortState.StartPause | PortState.ReadPause;

export class PortConnection {
  readonly #target: MessageTarget & { ref?(): void; unref?(): void };
  readonly #port: MessagePort | undefined;
  readonly #release: () => void;
  #receiver: Receiver | undefined;
  #state: PortState = PortState.IsAttaching;
  #pendingBytes = 0;
  #pendingSequence: number | undefined;
  #initialBatch: Uint8Array | undefined;

  /** Takes the port without using it. Only `start` installs listeners. */
  constructor(target: MessageTarget) {
    this.#target = target;
    this.#port = typeof MessagePort !== 'undefined' && target instanceof MessagePort ? target : undefined;
    this.#release = PortOwnership.acquire(target, () => {
      if ((this.#state & HANDOFF_MASK) !== PortState.Idle || !this.isWritable) return;
      this.#disconnect(ErrorCode.ConnectionLoss);
    });
  }

  start(receiver: Receiver, paused: boolean): void {
    if (paused) this.#state |= PAUSE_MASK;
    else this.#state &= ~PAUSE_MASK;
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
      this.#state &= ~PortState.IsAttaching;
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
    this.#state &= ~PortState.AckPending;
    this.#pendingSequence = undefined;
    this.#pendingBytes = 0;

    // Reentrant listeners must see a closed connection. Retain ownership through the final post.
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
    if (data === BATCH_RECEIVE_TAG) {
      const sequence = this.#pendingSequence;

      if (sequence === undefined) return;
      this.#pendingBytes = 0;
      this.#pendingSequence = undefined;
      // Only a submission that already returned Pending may call completeWrite.
      if ((this.#state & PortState.IsSubmitting) !== 0) return;
      if (receiver.completeWrite !== undefined) receiver.completeWrite(sequence);
      else receiver.resumeWrites?.();

      return;
    }

    const reason = PortRecordCodec.decodeDisconnect(data);

    if (reason !== undefined) return this.#disconnect(reason);

    const bytes = PortRecordCodec.decodeBatch(data);

    if (bytes === undefined) return;
    if ((this.#state & RECEIVE_BUSY) !== 0 || this.#initialBatch !== undefined)
      return this.#disconnect(ErrorCode.ConnectionLoss, true);
    // Continue processing receipts and disconnects. The peer owns only one unacknowledged batch.
    if ((this.#state & PortState.StartPause) !== 0) {
      this.#initialBatch = bytes;

      return;
    }

    this.#deliver(bytes, receiver);
  }

  #deliver(bytes: Uint8Array, receiver: Receiver): void {
    this.#state |= PortState.IsReceiving;
    try {
      receiver.receive(bytes);
    } finally {
      this.#state &= ~PortState.IsReceiving;
    }

    if (this.#receiver === undefined) return;
    this.#state |= PortState.AckPending;
    // A synchronous start can end the transport before it has the disposer returned by open().
    if ((this.#state & PortState.IsAttaching) !== 0) queueMicrotask(() => this.#acknowledge());
    else this.#acknowledge();
  }

  #acknowledge(): void {
    if ((this.#state & RECEIPT_MASK) !== PortState.AckPending) return;
    this.#state &= ~PortState.AckPending;
    if (this.#post(BATCH_RECEIVE_TAG)) return;
    this.#disconnect(ErrorCode.ConnectionLoss, true);
  }

  setIdle(idle: boolean): void {
    if (this.#receiver === undefined) return;
    if (idle) {
      this.#state |= PortState.Idle;
      this.#target.unref?.();
    } else {
      this.#state &= ~PortState.Idle;
      this.#target.ref?.();
    }
  }

  pause(): void {
    if (this.#receiver === undefined) return;
    this.#state |= PortState.ReadPause;
  }

  resume(): void {
    this.#state &= ~PAUSE_MASK;

    const batch = this.#initialBatch;

    if (batch !== undefined && this.#receiver !== undefined) {
      this.#initialBatch = undefined;

      return this.#deliver(batch, this.#receiver);
    }

    this.#acknowledge();
  }

  get isWritable(): boolean {
    return (this.#state & PortState.IsSubmitting) === 0 && this.#pendingSequence === undefined;
  }

  get queuedBytes(): number {
    return this.#pendingBytes;
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    if (this.#receiver === undefined || !this.isWritable) return Submission.fail(ErrorCode.ConnectionLoss);
    this.#pendingBytes = batch.byteLength;
    this.#pendingSequence = sequence;
    this.#state |= PortState.IsSubmitting;
    try {
      if (this.#post(batch) && this.#receiver !== undefined)
        return this.#pendingSequence === undefined ? Submission.COMPLETE : Submission.PENDING;
    } catch (error) {
      // The peer's callback can belong to another runtime. Abort before its exception reaches write accounting.
      new Cleanup().run(() => this.#disconnect(ErrorCode.ConnectionLoss, true));
      throw error;
    } finally {
      this.#state &= ~PortState.IsSubmitting;
    }

    // A peer disconnect wins over a later throw from the same post.
    if (this.#receiver === undefined) return Submission.fail(ErrorCode.ConnectionLoss);
    this.close();

    return Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
  }

  #post(message: Uint8Array | typeof BATCH_RECEIVE_TAG): boolean {
    const previousPost = this.#state & PortState.ActivePost;

    this.#state |= PortState.ActivePost;
    try {
      return PortPost.run(() => {
        if (message === BATCH_RECEIVE_TAG) return this.#target.postMessage(message);

        // Transferring a view would detach and expose the rest of its backing store.
        const bytes =
          message.buffer instanceof ArrayBuffer && message.buffer.byteLength === message.byteLength
            ? message
            : new Uint8Array(message);

        this.#target.postMessage(bytes, [bytes.buffer as ArrayBuffer]);
      });
    } finally {
      // A nested post can pause reads or defer a receipt.
      this.#state = (this.#state & ~PortState.ActivePost) | previousPost;
    }
  }
}
