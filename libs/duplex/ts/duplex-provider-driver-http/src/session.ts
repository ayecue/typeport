import type { Receiver } from '@typeport/duplex-transport';
import { handleError } from '@typeport/handle-error';

import type { ConnectionScope } from './options.js';
import { Backlog } from './session/backlog.js';
import { ReadGate } from './session/read-gate.js';
import { Signal } from './session/signal.js';

/** Milliseconds from the response of a POST, or from the last early return, until a poll returns early. */
const RELEASE_INTERVAL = 100;

/** The state that the requests of one transport share. */
export class Session {
  readonly backlog: Backlog;
  readonly #readGate = new ReadGate();
  readonly #change = new Signal();
  readonly #errorContext: unknown;
  readonly #handleEnd: () => void;
  #receiver: Receiver | undefined;
  #scope: ConnectionScope | undefined;
  #isEnded = false;
  #posts = 0;
  #waitingPosts = 0;
  #requests = 0;
  #lastRequest = performance.now();
  #lastResponse = 0n;
  /** The next poll can still precede the response of the POST, so early returns need a delay between them. */
  #nextRelease = 0;

  constructor(maxBacklog: number, errorContext: unknown, handleEnd: () => void = () => {}) {
    this.backlog = new Backlog(maxBacklog);
    this.#errorContext = errorContext;
    this.#handleEnd = handleEnd;
  }

  get isEnded(): boolean {
    return this.#isEnded;
  }

  get isConnected(): boolean {
    return this.#receiver !== undefined;
  }

  /** A POST that waits for the transport to resume reading has no response soon, so polls must not wait for it. */
  get #isHandlingPost(): boolean {
    return this.#posts > 0 && !this.#readGate.isPaused;
  }

  /** Infinity unless the client has to acknowledge the response of a POST. */
  get #pollReleaseTime(): number {
    const needsAcknowledgement = this.backlog.lastAcknowledged < this.#lastResponse;

    return needsAcknowledgement && !this.#isHandlingPost ? this.#nextRelease : Infinity;
  }

  connect(receiver: Receiver): void {
    if (this.#isEnded || this.isConnected) throw new TypeError('the session already had a transport');
    this.#receiver = receiver;
  }

  /** Disposes the scope at once if the transport has already ended. */
  retain(scope: ConnectionScope | undefined): void {
    this.#scope = scope;
    if (!this.#isEnded) return;
    this.#releaseScope();
  }

  receive(batch: Uint8Array): void {
    this.#notify(() => this.#receiver?.receive(batch));
  }

  disconnect(): void {
    this.#notify(() => this.#receiver?.handleDisconnect());
    this.finish();
  }

  finish(): void {
    if (this.#isEnded) return;
    this.#isEnded = true;
    this.#receiver = undefined;
    this.#readGate.resume();
    this.#change.notify();
    this.#handleEnd();
    this.#releaseScope();
  }

  pauseReading(): void {
    this.#readGate.pause();
    this.#change.notify();
  }

  resumeReading(): void {
    this.#readGate.resume();
  }

  waitForReading(cancellation: AbortSignal): Promise<void> {
    const reading = this.#readGate.wait(cancellation);

    if (!this.#readGate.isPaused || cancellation.aborted) return reading;
    // The stream may already be idle when a POST reaches a paused reader.
    this.#waitingPosts++;
    this.#change.notify();

    return reading.finally(() => {
      this.#waitingPosts--;
    });
  }

  send(batch: Uint8Array): boolean {
    if (!this.backlog.push(batch)) return false;
    this.#change.notify();

    return true;
  }

  acknowledge(sequence: bigint): void {
    if (!this.backlog.acknowledge(sequence)) return;
    this.#resumeWrites();
  }

  recordHandoff(sequence: bigint): void {
    if (!this.backlog.recordHandoff(sequence)) return;
    this.#resumeWrites();
  }

  beginRequest(): () => void {
    this.#requests++;

    return () => {
      this.#requests--;
      this.#lastRequest = performance.now();
    };
  }

  isExpired(idleTimeout: number): boolean {
    return this.#requests === 0 && performance.now() - this.#lastRequest > idleTimeout;
  }

  /** Polls wait for the POST, whose response takes the records that its batches caused. */
  beginPost(lastBatch: bigint): () => void {
    this.#posts++;
    // The client repeats an earlier sequence if it never received a response.
    if (lastBatch < this.#lastResponse) this.#lastResponse = lastBatch;

    return () => {
      this.#posts--;
      this.#change.notify();
    };
  }

  /** Takes the records after `lastBatch` for the response of a POST. */
  takeResponse(lastBatch: bigint): Uint8Array | undefined {
    const collection = this.backlog.collect(lastBatch);

    if (collection === undefined) return undefined;
    if (collection.last > this.#lastResponse) {
      this.#lastResponse = collection.last;
      this.#nextRelease = performance.now() + RELEASE_INTERVAL;
    }

    this.recordHandoff(collection.last);

    return collection.records;
  }

  /**
   * Resolves with the sequence after which a poll responds.
   *
   * A poll that started before the response of a POST can't acknowledge the records in it. The transport might wait for
   * their space, so the poll returns after `RELEASE_INTERVAL` and the next one acknowledges them.
   */
  async waitForPoll(lastBatch: bigint, timeout: number, cancellation: AbortSignal): Promise<bigint> {
    const deadline = performance.now() + timeout;

    for (;;) {
      const sequence = lastBatch > this.#lastResponse ? lastBatch : this.#lastResponse;
      const now = performance.now();
      const releaseTime = this.#pollReleaseTime;

      if (this.#isEnded || cancellation.aborted || now >= deadline) return sequence;
      if (!this.#isHandlingPost && this.backlog.lastSequence > sequence) return sequence;

      if (now >= releaseTime) {
        this.#nextRelease = now + RELEASE_INTERVAL;

        return sequence;
      }

      await this.#change.wait(cancellation, Math.min(deadline, releaseTime) - now);
    }
  }

  /** While a paused POST blocks the next acknowledgement, let a fresh GET carry the stream's cursor. */
  shouldReleaseStream(sequence: bigint): boolean {
    return this.#waitingPosts > 0 && this.backlog.lastAcknowledged < sequence;
  }

  /** Resolves once records follow `lastBatch`, the session changes, or after `timeout` milliseconds. */
  async waitForRecords(lastBatch: bigint, timeout: number, cancellation: AbortSignal): Promise<void> {
    if (this.#isEnded || this.backlog.lastSequence > lastBatch) return;
    await this.#change.wait(cancellation, timeout);
  }

  #resumeWrites(): void {
    this.#notify(() => this.#receiver?.resumeWrites?.());
  }

  #releaseScope(): void {
    const scope = this.#scope;

    if (scope === undefined) return;
    this.#scope = undefined;
    // The transport closes its endpoints after its driver. Disposing earlier would replace their close reason.
    queueMicrotask(() => this.#notify(() => this.#disposeScope(scope)));
  }

  /** An async dispose method also satisfies ConnectionScope. */
  #disposeScope(scope: ConnectionScope): void {
    Promise.resolve(scope.dispose() as unknown).catch((error: unknown) => handleError(error, this.#errorContext));
  }

  /** An error of an application callback leaves the transport usable, so it must not fail the request. */
  #notify(callback: () => void): void {
    try {
      callback();
    } catch (error) {
      handleError(error, this.#errorContext);
    }
  }
}
