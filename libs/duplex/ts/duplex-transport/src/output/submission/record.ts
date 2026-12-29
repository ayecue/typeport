import { ErrorCode } from '@typeport/duplex-core';
import type { Driver } from '../../driver/contract.js';
import { SubmissionKind, WriteCompletion } from '../../driver/submission.js';
import { isErrorCode } from '../../errors/code.js';
import type { Hub } from '../../hub/runtime.js';
import type { TransportObserver } from '../../monitoring/transport.js';
import { FailureCategory } from '../../monitoring/events.js';
import { DirectSubmission } from './direct.js';
import { WriteReceiptSet, type SubmissionOutput, type WriteReceipt } from './receipt.js';
import { TrackedSubmission } from './tracked.js';

enum SubmissionState {
  Idle,
  Send,
  Pending
}

/** Submits one record at a time and completes the receipts of the output it contained. */
export class RecordSubmission {
  readonly #driver: Driver;
  readonly #disconnect: (reason: ErrorCode, failureCategory?: FailureCategory) => void;
  readonly #submissionHub: Hub | undefined;
  readonly #metrics: TransportObserver | undefined;
  readonly #receipts: WriteReceiptSet;
  readonly #mode: DirectSubmission | TrackedSubmission;
  #pendingHandshake: { readonly message: Uint8Array } | undefined;
  #submittingHandshake = false;
  #state = SubmissionState.Idle;
  #failure: ErrorCode | undefined;

  constructor(
    driver: Driver,
    output: SubmissionOutput,
    disconnect: (reason: ErrorCode, failureCategory?: FailureCategory) => void,
    initialSequence = 0,
    submissionHub?: Hub,
    metrics?: TransportObserver,
    readonly writeCompletion: WriteCompletion = driver.writeCompletion
  ) {
    this.#driver = driver;
    this.#disconnect = disconnect;
    this.#submissionHub = submissionHub;
    this.#metrics = metrics;
    this.#receipts = new WriteReceiptSet(output);
    this.#mode =
      writeCompletion === WriteCompletion.Tracked ? new TrackedSubmission(initialSequence) : new DirectSubmission();
  }

  get canSubmit(): boolean {
    return this.#state === SubmissionState.Idle && this.#failure === undefined;
  }

  get isWritable(): boolean {
    if (!this.canSubmit || !this.#driver.isWritable) return false;

    // The driver can start a nested submission while reporting writability.
    return this.canSubmit;
  }

  get isPending(): boolean {
    return this.#state === SubmissionState.Pending;
  }

  get isInFlight(): boolean {
    return this.#state !== SubmissionState.Idle;
  }

  get isIdle(): boolean {
    return this.#state === SubmissionState.Idle && this.#pendingHandshake === undefined && this.#receipts.isEmpty;
  }

  get hasPendingHandshake(): boolean {
    return this.hasUnsentHandshake || this.#submittingHandshake;
  }

  get hasUnsentHandshake(): boolean {
    return this.#pendingHandshake !== undefined;
  }

  get failure(): ErrorCode | undefined {
    return this.#failure;
  }

  submit(record: Uint8Array): void {
    this.#submitSingle(record);
    this.resumeHandshake();
  }

  // The peer can reply before the driver acknowledges our previous handshake message.
  submitHandshake(message: Uint8Array): void {
    if (this.#failure !== undefined) return;
    if (this.#pendingHandshake !== undefined) return this.#fail(ErrorCode.Insecure, FailureCategory.Security);
    // A session can reuse the same buffer for a later reply during a capacity probe.
    this.#pendingHandshake = { message };
    this.resumeHandshake();
  }

  resumeHandshake(): void {
    while (this.#pendingHandshake !== undefined) {
      const handshake = this.#pendingHandshake;
      const { message } = handshake;

      if (!this.isWritable || this.#pendingHandshake !== handshake) return;

      try {
        const capacity = this.#driver.recordCapacity;

        if (this.#pendingHandshake !== handshake) return;
        // The driver rejects records that can never fit.
        if (capacity !== undefined && message.byteLength > capacity.available && message.byteLength <= capacity.limit)
          return;
      } catch {
        if (this.#pendingHandshake === handshake) this.#fail(ErrorCode.ConnectionLoss);

        return;
      }

      if (this.#pendingHandshake !== handshake || !this.canSubmit) return;
      this.#pendingHandshake = undefined;
      this.#submittingHandshake = true;
      try {
        this.#submitSingle(message);
      } finally {
        this.#submittingHandshake = false;
      }
    }
  }

  addReceipt(receipt: WriteReceipt): void {
    this.#receipts.add(receipt);
  }

  removeReceipt(receipt: WriteReceipt): void {
    this.#receipts.remove(receipt);
  }

  complete(sequence: number): boolean {
    if (this.#failure !== undefined) return false;
    if (this.#state === SubmissionState.Send) {
      if (sequence === this.#mode.activeSequence) this.#fail(ErrorCode.ConnectionLoss);

      return false;
    }

    if (this.#state !== SubmissionState.Pending || sequence !== this.#mode.activeSequence) return false;
    this.#completeRecord();

    return true;
  }

  #completeRecord(): void {
    this.#state = SubmissionState.Idle;
    this.#mode.end();
    this.#metrics?.recordCompletion();
    this.#completeReceipts();
  }

  #completeReceipts(): void {
    if (this.#state !== SubmissionState.Idle || this.#failure !== undefined) return;

    // Snapshot eligible receipts before callbacks so reentrant flushes cannot complete a newer pending write.
    const ready = this.#receipts.takeReady();

    if (ready === undefined) return;
    for (const receipt of ready) {
      if (this.#failure !== undefined) return;
      receipt.completeWrite();
    }
  }

  abort(reason: ErrorCode): void {
    this.#failure ??= reason;
    this.#state = SubmissionState.Idle;
    this.#mode.end();
    this.#pendingHandshake = undefined;
    this.#receipts.clear();
  }

  #fail(reason: ErrorCode, failureCategory?: FailureCategory): void {
    if (this.#failure !== undefined) return;
    if (failureCategory === FailureCategory.Write) this.#metrics?.recordSubmissionFailure();
    this.abort(reason);
    this.#disconnect(reason, failureCategory);
  }

  #submitSingle(record: Uint8Array): void {
    if (this.#failure !== undefined || this.#state !== SubmissionState.Idle) return;

    const sequence = this.#mode.begin();

    if (sequence === undefined) return this.#fail(ErrorCode.ConnectionLoss);
    this.#state = SubmissionState.Send;
    this.#metrics?.recordSubmit(record.byteLength);

    const hub = this.#submissionHub;
    const previousError = hub?.beginSubmission();
    let outcome: unknown;

    try {
      outcome = this.#driver.submit(record, sequence);
    } catch (error) {
      return this.#fail(
        ErrorCode.ConnectionLoss,
        hub?.isCallbackError(error) === false ? FailureCategory.Write : undefined
      );
    } finally {
      hub?.endSubmission(previousError);
    }

    if (this.#failure !== undefined) return;
    if (typeof outcome !== 'object' || outcome === null) return this.#fail(ErrorCode.ConnectionLoss);

    let kind: SubmissionKind;
    let reason: ErrorCode | undefined;
    let failureCategory: FailureCategory.Write | undefined;

    try {
      const candidate = outcome as {
        readonly kind?: unknown;
        readonly reason?: unknown;
        readonly failureCategory?: unknown;
      };
      const rawKind = candidate.kind;

      if (this.#failure !== undefined) return;
      if (typeof rawKind !== 'number' || !Number.isInteger(rawKind)) return this.#fail(ErrorCode.ConnectionLoss);
      kind = rawKind;

      if (kind === SubmissionKind.Failure) {
        const rawReason = candidate.reason;

        if (this.#failure !== undefined) return;
        if (!isErrorCode(rawReason)) return this.#fail(ErrorCode.ConnectionLoss);
        reason = rawReason;

        const category = candidate.failureCategory;

        if (category !== undefined && category !== FailureCategory.Write) return this.#fail(ErrorCode.ConnectionLoss);
        failureCategory = category;
      }
    } catch {
      // Accessors on a malformed outcome can throw after submit has returned.
      return this.#fail(ErrorCode.ConnectionLoss);
    }

    if (this.#failure !== undefined) return;
    if (reason !== undefined) return this.#fail(reason, failureCategory);
    if (!this.#mode.accepts(kind)) return this.#fail(ErrorCode.ConnectionLoss);
    if (kind === SubmissionKind.Complete) return this.#completeRecord();
    this.#state = kind === SubmissionKind.Pending ? SubmissionState.Pending : SubmissionState.Idle;
  }
}
