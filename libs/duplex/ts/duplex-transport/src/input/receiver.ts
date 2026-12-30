import { ErrorCode } from '@typeport/duplex-core';
import type { Driver } from '../driver/contract.js';
import type { Receiver } from '../driver/receiver.js';
import type { Hub } from '../hub/runtime.js';
import type { TransportObserver } from '../monitoring/transport.js';
import { FailureCategory } from '../monitoring/events.js';
import { ReceiveOutcomeKind } from '../security/contract.js';
import type { WorkQueue } from '../dispatch/queue.js';
import type { BatchRouter } from './router.js';
import type { TransportWriter } from '../output/writer.js';
import type { TransportSecurity } from '../security/session.js';

/** Receives the batches of a driver while the transport is in use. */
export class TransportReceiver {
  readonly #driver: Driver;
  readonly #hub: Hub;
  readonly #router: BatchRouter;
  readonly #workQueue: WorkQueue;
  readonly #security: TransportSecurity;
  readonly #writer: TransportWriter;
  readonly #isEnded: () => boolean;
  readonly #end: (reason: ErrorCode, failureCategory?: FailureCategory, isEndOfStream?: boolean) => void;
  readonly #release: () => void;
  readonly #advanceStartup: () => void;
  readonly #metrics: TransportObserver | undefined;
  /** The latest receiver passed to the driver. Callbacks of earlier ones are ignored. */
  #receiver: Receiver | undefined;
  #closeSubscription: (() => void) | undefined;
  #isOpen = false;
  #isUpdating = false;
  #hasReentered = false;
  #pauseCount = 0;
  #hasPausedDriver = false;

  constructor(
    driver: Driver,
    hub: Hub,
    router: BatchRouter,
    workQueue: WorkQueue,
    security: TransportSecurity,
    writer: TransportWriter,
    isEnded: () => boolean,
    end: (reason: ErrorCode, failureCategory?: FailureCategory, isEndOfStream?: boolean) => void,
    release: () => void,
    advanceStartup: () => void,
    metrics?: TransportObserver
  ) {
    this.#driver = driver;
    this.#hub = hub;
    this.#router = router;
    this.#workQueue = workQueue;
    this.#security = security;
    this.#writer = writer;
    this.#isEnded = isEnded;
    this.#end = end;
    this.#release = release;
    this.#advanceStartup = advanceStartup;
    this.#metrics = metrics;
  }

  get isPaused(): boolean {
    return this.#pauseCount > 0;
  }

  /** True if the driver or another endpoint used the subscription before the last update returned. */
  get hasReentered(): boolean {
    return this.#hasReentered;
  }

  open(): void {
    if (this.#isEnded()) return;
    this.#isOpen = true;
    this.#updateSubscription();
  }

  close(): void {
    this.#isOpen = false;
    this.#updateSubscription();
  }

  /** The driver can open or close the receiver again before an update returns, so repeat until both states match. */
  #updateSubscription(): void {
    if (this.#isUpdating) {
      this.#hasReentered = true;

      return;
    }

    this.#isUpdating = true;
    this.#hasReentered = false;
    try {
      while (this.#isOpen !== (this.#closeSubscription !== undefined)) {
        if (this.#isOpen) this.#subscribe();
        else this.#unsubscribe();
      }
    } finally {
      this.#isUpdating = false;
      if (this.#isEnded()) this.#releaseDriver();
    }
  }

  #releaseDriver(): void {
    // The first pause stopped the driver once. Balance it after unsubscribing, while we still own the driver.
    try {
      this.#pauseCount = 0;
      if (!this.#hasPausedDriver) return;
      this.#hasPausedDriver = false;
      this.#driver.resume();
    } finally {
      this.#release();
    }
  }

  #subscribe(): void {
    const receiver = this.#createReceiver();

    this.#receiver = receiver;
    try {
      if (this.isPaused) this.#pauseDriver();
      if (this.#isEnded()) return;
      this.#closeSubscription = this.#driver.open(receiver);
    } catch (error) {
      this.#receiver = undefined;
      this.#isOpen = false;
      throw error;
    }
  }

  #unsubscribe(): void {
    const closeSubscription = this.#closeSubscription;

    this.#receiver = undefined;
    this.#closeSubscription = undefined;
    closeSubscription?.();
  }

  #createReceiver(): Receiver {
    const disconnect = (reason?: ErrorCode, failureCategory?: FailureCategory, isEndOfStream = false) => {
      if (!this.#isCurrent(receiver)) return;
      try {
        this.#end(reason ?? ErrorCode.ConnectionLoss, failureCategory, isEndOfStream);
      } catch (error) {
        this.#hub.rethrowCallbackError(error);
      }
    };

    const receiver: Receiver = {
      receive: (batch) => {
        if (!this.#isCurrent(receiver)) return;
        this.#receiveRecord(batch, false);
      },
      receiveReusable: (batch) => this.#isCurrent(receiver) && this.#receiveRecord(batch, true),
      completeWrite: (sequence) => {
        if (!this.#isCurrent(receiver)) return;
        try {
          this.#writer.completeWrite(sequence);
        } catch (error) {
          this.#hub.rethrowCallbackError(error);
        }
      },
      resumeWrites: () => {
        if (!this.#isCurrent(receiver)) return;
        try {
          this.#writer.resume();
        } catch (error) {
          this.#hub.rethrowCallbackError(error);
        }
      },
      handleDisconnect: disconnect,
      handleEndOfStream: () => disconnect(ErrorCode.ConnectionLoss, undefined, true)
    };

    return receiver;
  }

  #isCurrent(receiver: Receiver): boolean {
    if (this.#receiver !== receiver || this.#isEnded()) return false;
    if (this.#isUpdating) this.#hasReentered = true;

    return true;
  }

  pause(): void {
    if (this.#isEnded()) return;
    if (++this.#pauseCount !== 1) return;
    this.#metrics?.recordReadPause();
    if (!this.#isOpen) return;
    this.#pauseDriver();
  }

  #pauseDriver(): void {
    if (this.#hasPausedDriver) return;
    this.#hasPausedDriver = true;
    this.#driver.pause();
  }

  resume(): void {
    if (this.#isEnded() || !this.isPaused) return;
    if (--this.#pauseCount !== 0 || !this.#hasPausedDriver) return;
    this.#hasPausedDriver = false;
    this.#driver.resume();
  }

  #receiveRecord(bytes: Uint8Array, isReusable: boolean): boolean {
    // Include endEvent: an inline scheduler can run another transport before this callback returns.
    try {
      return this.#processRecord(bytes, isReusable);
    } catch (error) {
      return this.#hub.rethrowCallbackError(error);
    }
  }

  #processRecord(bytes: Uint8Array, isReusable: boolean): boolean {
    this.#metrics?.recordReceival(bytes.byteLength);
    if (!this.#security.hasSecureSession) return this.#routeBatch(bytes, isReusable);

    const outcome = this.#security.unseal(bytes);

    if (this.#isEnded()) return false;

    switch (outcome.kind) {
      case ReceiveOutcomeKind.Batch:
        // The peer can receive the final handshake record and reply before submit returns.
        if (!this.#security.canSend(this.#end) || this.#writer.hasUnsentHandshake) {
          this.#end(ErrorCode.Insecure, FailureCategory.Security);

          return false;
        }

        if (this.#isEnded()) return false;
        this.#routeBatch(outcome.batch, false);

        return false;
      case ReceiveOutcomeKind.Reply:
        this.#writer.submitHandshake(outcome.reply);
        break;
      case ReceiveOutcomeKind.Failure:
        this.#end(this.#security.failureReason, FailureCategory.Security);

        return false;
      case ReceiveOutcomeKind.NoOutput:
        this.#advanceStartup();
        break;
    }

    if (this.#isEnded()) return false;
    this.#writer.flushAll();

    return false;
  }

  #routeBatch(batch: Uint8Array, isReusable: boolean): boolean {
    const hub = this.#hub;

    hub.beginEvent();
    try {
      const canReuse = this.#router.routeBatch(batch, isReusable);

      if (!this.#isEnded()) hub.processAfterBatch(this.#workQueue);

      return canReuse;
    } finally {
      hub.endEvent();
    }
  }
}
