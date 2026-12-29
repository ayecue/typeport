import {
  MAX_BUFFERED_BYTES,
  type Bundle,
  type DeliveryStatus,
  type DeliveryStrategy,
  type OrderedStrategy,
  type StrategyType
} from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { ErrorCode } from '@typeport/duplex-core';
import type { Driver, RecordCapacity } from '../driver/contract.js';
import { WriteCompletion } from '../driver/submission.js';
import { ChannelError } from '../errors/channel.js';
import { NO_LIMIT, type FrameEncoder } from '../frame/encoder.js';
import type { StreamItemKind } from '../frame/packed.js';
import type { Route } from '../frame/route.js';
import type { Hub } from '../hub/runtime.js';
import type { TransportObserver } from '../monitoring/transport.js';
import { FailureCategory } from '../monitoring/events.js';
import type { Scheduler } from '../scheduler/contract.js';
import type { WorkQueue } from '../dispatch/queue.js';
import type { Endpoint, EndpointTable } from '../endpoint/table.js';
import type { TransportSecurity } from '../security/session.js';
import { WriteCapacity } from './capacity/state.js';
import { Egress } from './ordered/egress.js';
import type { DeliveryRegistry } from './delivery/registry.js';
import { DeliverySchedule } from './delivery/schedule.js';
import { Drain } from './drain.js';
import { FlushSchedule } from './flush.js';
import type { WriteReceipt } from './submission/receipt.js';
import { RecordSubmission } from './submission/record.js';

export interface CommitListener {
  /** Runs before the driver can receive the committed frame and reply to it. */
  handleCommit(): void;
}

/** Coordinates the output of a transport. Each decision belongs to one of its parts. */
export class TransportWriter {
  readonly driver: Driver;
  readonly #scheduler: Scheduler;
  readonly #endpoints: EndpointTable;
  readonly #security: TransportSecurity;
  readonly #disconnect: (reason: ErrorCode, failureCategory?: FailureCategory) => void;
  readonly #handleIdle: () => void;
  readonly #advanceStartup: () => void;
  readonly #egress: Egress;
  readonly #submission: RecordSubmission;
  readonly #capacity: WriteCapacity;
  readonly #schedule: FlushSchedule;
  readonly #drain: Drain;
  #delivery: DeliverySchedule | undefined;
  readonly #isWritable = (): boolean => !this.#capacity.isRecordWaiting && this.#submission.isWritable;
  readonly #resume = (): void => this.resume(true);
  readonly #getRecordCapacity = (): RecordCapacity | undefined => {
    const capacity = this.driver.recordCapacity;

    return capacity === undefined ? undefined : this.#security.reserveOverhead(capacity);
  };

  readonly #sealAndSend = (batch: Uint8Array): void => {
    const record = this.#security.seal(batch);

    if (record === undefined) return this.#disconnect(ErrorCode.Insecure, FailureCategory.Security);
    this.#submission.submit(record);
  };

  #isFlushing = false;
  /** Set if a codec requested output while its own frame was open. */
  #isInterrupted = false;

  constructor(
    driver: Driver,
    writeCompletion: WriteCompletion,
    scheduler: Scheduler,
    endpoints: EndpointTable,
    workQueue: WorkQueue,
    security: TransportSecurity,
    hub: Hub,
    disconnect: (reason: ErrorCode, failureCategory?: FailureCategory) => void,
    handleIdle: () => void,
    advanceStartup: () => void,
    metrics?: TransportObserver,
    reportsSubmissionFailures = false,
    orderedStrategy?: OrderedStrategy
  ) {
    this.#egress = new Egress(orderedStrategy);
    this.driver = driver;
    this.#scheduler = scheduler;
    this.#endpoints = endpoints;
    this.#security = security;
    this.#disconnect = disconnect;
    this.#handleIdle = handleIdle;
    this.#advanceStartup = advanceStartup;
    this.#submission = new RecordSubmission(
      driver,
      this.#egress,
      disconnect,
      0,
      reportsSubmissionFailures ? hub : undefined,
      metrics,
      writeCompletion
    );
    this.#drain = new Drain(() => this.#isDrained);
    this.#capacity = new WriteCapacity(
      driver,
      scheduler,
      endpoints,
      workQueue,
      this.#egress,
      this.#submission,
      this.#drain,
      metrics
    );
    this.#schedule = new FlushSchedule(driver, scheduler, hub, (isDeferred) => this.flush(false, isDeferred));
  }

  get isIdle(): boolean {
    return this.#submission.isIdle && this.#egress.isEmpty && !this.delivery?.isReady;
  }

  get orderedBytes(): number {
    return this.#egress.pendingBytes;
  }

  get reservedBytes(): number {
    return this.#capacity.reservedBytes;
  }

  get pendingStrategyBytes(): number {
    return this.#delivery?.registry.pendingBytes ?? 0;
  }

  get isPendingSubmission(): boolean {
    return this.#submission.isInFlight;
  }

  get isWaitingForCapacity(): boolean {
    return this.#capacity.isRequested;
  }

  get #isDrained(): boolean {
    return (
      this.isIdle &&
      !this.#endpoints
        .listEndpoints()
        .some((endpoint) => endpoint.hasPendingStartup?.() || endpoint.hasPendingOutput?.())
    );
  }

  get hasPendingHandshake(): boolean {
    return this.#submission.hasPendingHandshake;
  }

  get hasUnsentHandshake(): boolean {
    return this.#submission.hasUnsentHandshake;
  }

  checkDrain(): void {
    this.#drain.check();
  }

  get delivery(): Pick<DeliveryRegistry, 'getStats' | 'isReady'> | undefined {
    return this.#delivery?.registry;
  }

  get hasCapacity(): boolean {
    return this.#capacity.hasCapacity;
  }

  requireWriteCompletion(): void {
    if (this.#submission.writeCompletion !== WriteCompletion.Tracked)
      throw new TypeError('The driver does not support write completion');
  }

  registerStrategy(strategy: DeliveryStrategy): void {
    const { failure } = this.#submission;

    if (failure !== undefined) throw ChannelError.createChannelEnd(failure);
    if (this.#delivery === undefined) {
      this.#delivery = new DeliverySchedule(
        this.driver,
        this.#scheduler,
        this.#capacity,
        this.#drain,
        this.#schedule,
        () => !this.#capacity.isRecordWaiting && this.#submission.canSubmit && this.#security.canSend(this.#disconnect)
      );
      this.#egress.delivery = this.#delivery.registry;
    }

    this.#delivery.registry.register(strategy);
  }

  bindDelivery<O>(route: Route, type: number, bundle: Bundle, strategy: StrategyType<O>, options: O): void {
    this.#requireDelivery().registry.bind(route, type, bundle, strategy, options);
  }

  getDeliveryLimit(route: Route, type: number, key: number): number {
    return this.#requireDelivery().getLimit(route, type, key);
  }

  submitDelivery(route: Route, type: number, key: number, frame: Uint8Array): DeliveryStatus {
    return this.#requireDelivery().submit(route, type, key, frame);
  }

  invalidateDelivery(route: Route, type: number, key: number): boolean {
    return this.#delivery?.invalidate(route, type, key) ?? false;
  }

  flushDelivery(route: Route): void {
    this.#delivery?.flush(route);
  }

  async drain(signal?: AbortSignal): Promise<void> {
    signal?.throwIfAborted();
    this.requireWriteCompletion();
    this.flushAll();

    const { failure } = this.#submission;

    if (failure !== undefined) throw ChannelError.createChannelEnd(failure);
    if (this.#isDrained) return;

    return this.#drain.wait(signal);
  }

  track(receipt: WriteReceipt): void {
    this.#submission.addReceipt(receipt);
    this.#handleWrite();
  }

  untrack(receipt: WriteReceipt): void {
    this.#submission.removeReceipt(receipt);
  }

  submitHandshake(message: Uint8Array): void {
    this.#submission.submitHandshake(message);
    if (!this.#advanceHandshake()) return;
    if (this.#egress.isEmpty || !this.#security.canSend(this.#disconnect) || !this.#isWritable()) return;
    this.#schedule.schedule();
  }

  #advanceHandshake(): boolean {
    if (this.hasPendingHandshake) {
      if (this.#submission.canSubmit) this.#capacity.waitForRecord(this.#resume);

      return false;
    }

    this.#advanceStartup();
    this.#drain.check();

    return !this.hasPendingHandshake;
  }

  completeWrite(sequence: number): void {
    if (!this.#submission.complete(sequence)) return;
    if (this.#submission.failure !== undefined || this.#submission.isInFlight) return;
    this.resume();
    this.#drain.check();
  }

  resume(isDeferred = false): void {
    this.#capacity.resumeRecord();
    if (this.hasPendingHandshake) {
      this.#submission.resumeHandshake();
      if (!this.#advanceHandshake()) return;
    } else this.#advanceStartup();
    this.#capacity.resume();
    this.flush(false, isDeferred);
    this.#handleIdle();
  }

  abort(reason: ErrorCode): void {
    this.#delivery?.close();
    this.#delivery = undefined;
    this.#submission.abort(reason);
    this.#drain.abort(ChannelError.createChannelEnd(reason));
    this.#capacity.clear();
    this.#schedule.clear();
    this.#egress.clear();
  }

  canForward(endpoint: Endpoint, bytes: number, isCurrent: () => boolean): boolean {
    return this.#capacity.canForward(endpoint, bytes, isCurrent);
  }

  detach(endpoint: Endpoint): void {
    this.#capacity.detach(endpoint);
  }

  tryAcquireBuildSlot(): boolean {
    return this.#capacity.tryAcquireBuildSlot();
  }

  releaseBuildSlot(): void {
    this.#capacity.releaseBuildSlot();
  }

  requestBuildSlot(): void {
    if (this.#egress.isEncoding) this.#isInterrupted = true;
    this.#capacity.requestBuildSlot();
  }

  hasWaitingWriters(except?: Route): boolean {
    return this.#capacity.hasWaitingWriters(except);
  }

  refreshCapacity(): void {
    this.#capacity.refresh();
  }

  requestCapacity(): void {
    if (this.#egress.isEncoding) this.#isInterrupted = true;
    this.#capacity.request();
  }

  begin(route: Route, bundle: Bundle, minor: number, maxFrame = NO_LIMIT): FrameEncoder {
    if (this.#capacity.isReserved) throw ChannelError.reject(ErrorCode.Overload);

    return this.#egress.begin(route, bundle, minor, maxFrame, this.#capacity.observeDriverBytes());
  }

  /** Only for built-in encoders immediately after a capacity check. */
  beginAfterCapacityCheck(route: Route, bundle: Bundle, minor: number, maxFrame: number): FrameEncoder {
    return this.#egress.beginAfterCapacityCheck(route, bundle, minor, maxFrame);
  }

  /** Begins a slice of a batch that `canForward` admitted. */
  beginForward(route: Route, bundle: Bundle): FrameEncoder {
    return this.#egress.beginAfterCapacityCheck(route, bundle, BinaryWriter.NEWEST_MINOR);
  }

  /** Commits a relayed frame. `canForward` checks capacity once per batch, and `track` counts the batch as one write. */
  commitForward(): boolean {
    return this.#commitFrame();
  }

  commit(isStream = false, listener?: CommitListener): void {
    if (!this.#commitFrame(listener)) return;
    if (isStream) this.#schedule.recordStreamWrite();
    this.#handleWrite();
  }

  commitStreamItem(
    itemKind: StreamItemKind,
    id: number,
    source: BinaryWriter,
    bodyLength: number,
    bytes?: Uint8Array
  ): void {
    try {
      if (!this.#egress.commitStreamItem(itemKind, id, source, bodyLength, bytes)) return;
    } finally {
      this.#resumeWrites();
    }

    this.#schedule.recordStreamWrite();
    this.#handleWrite();
  }

  /** Applies the transition a frame announces before the driver can receive the frame, and reply to it. */
  commitWith(transition: () => void): boolean {
    if (!this.#commitFrame(undefined, transition)) return false;
    this.#handleWrite();

    return true;
  }

  /** Drops the open frame. */
  discard(): void {
    this.#egress.discardFrame();
    this.#resumeWrites();
  }

  release(route: Route): void {
    this.#egress.release(route);
    this.#delivery?.release(route);
  }

  requestPromptFlush(): void {
    if (this.#egress.isEmpty || !this.#schedule.tryBeginPrompt()) return;
    this.flush(true);
  }

  flush(isOrdered = false, isDeferred = false): void {
    if (this.#isFlushing || this.hasPendingHandshake) return;
    if (this.#egress.isEncoding) {
      this.#isInterrupted = true;

      return;
    }

    this.#schedule.clear();
    if (!this.#security.canSend(this.#disconnect)) return;
    if (!this.#isWritable()) {
      // Scheduling the timer again has no effect unless an earlier attempt failed.
      if (this.#capacity.isRecordWaiting) this.#capacity.waitForRecord(this.#resume);

      return this.#delivery?.schedule();
    }

    let allowFlush = true;
    let interrupted = true;

    this.#isFlushing = true;
    try {
      this.#delivery?.advance(isDeferred);

      const didSelect = !isOrdered && this.#tryFlushDelivery(isDeferred);

      interrupted = false;
      if (!didSelect) {
        allowFlush = isOrdered || !this.#egress.isEmpty;
        this.#egress.flush(this.#sealAndSend, this.#isWritable, this.#getRecordCapacity);
      }
    } finally {
      this.#isFlushing = false;
      if (this.#egress.hasDeferredRecord) this.#capacity.waitForRecord(this.#resume);
      // The exception goes to the caller. Only committed output needs another turn.
      else if (interrupted && !this.#egress.isEmpty) this.#schedule.schedule();
    }

    this.#delivery?.schedule(allowFlush);
    this.#drain.check();
    if (this.isIdle && this.#submission.failure === undefined) this.#handleIdle();
    this.#capacity.resumeAfterFlush();
    if (this.#egress.isEmpty || !this.#isWritable()) return;
    this.#schedule.schedule();
  }

  flushAll(): void {
    if (this.#egress.isEncoding) return this.flush();
    while (
      !this.#isFlushing &&
      !this.hasPendingHandshake &&
      !this.#egress.isEmpty &&
      this.#security.canSend(this.#disconnect) &&
      this.#isWritable()
    )
      this.flush();
  }

  #commitFrame(listener?: CommitListener, transition?: () => void): boolean {
    try {
      if (!this.#egress.commitFrame()) return false;
      // Resuming a deferred flush can synchronously deliver a reply.
      listener?.handleCommit();
      transition?.();

      return true;
    } finally {
      this.#resumeWrites();
    }
  }

  #resumeWrites(): void {
    if (!this.#isInterrupted) return;
    this.#isInterrupted = false;
    if (this.#submission.failure !== undefined) return;
    this.#schedule.schedule();
    if (!this.#capacity.isRequested) return;
    this.#capacity.scheduleResume();
  }

  #handleWrite(): void {
    if (this.#delivery?.registry.isAdvancing) this.#delivery.registry.handleWriteDuringAdvance();
    this.#capacity.consumeTurn();
    this.#schedule.recordWrite(this.#egress.isFull);
  }

  #requireDelivery(): DeliverySchedule {
    if (this.#delivery === undefined) throw ChannelError.createUnavailable();

    return this.#delivery;
  }

  #tryFlushDelivery(isDeferred: boolean): boolean {
    return (
      this.delivery?.isReady === true &&
      this.#capacity.observeDriverBytes() < MAX_BUFFERED_BYTES &&
      this.#egress.flushDelivery(this.#sealAndSend, this.#getRecordCapacity, isDeferred)
    );
  }
}
