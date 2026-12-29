import type { Driver } from '../../driver/contract.js';
import type { Route } from '../../frame/route.js';
import type { TransportObserver } from '../../monitoring/transport.js';
import type { Scheduler } from '../../scheduler/contract.js';
import type { WorkQueue } from '../../dispatch/queue.js';
import type { Endpoint, EndpointTable } from '../../endpoint/table.js';
import type { Egress } from '../ordered/egress.js';
import type { Drain } from '../drain.js';
import type { RecordSubmission } from '../submission/record.js';
import { WriteTurnTracker } from './grant.js';
import { Occupancy } from './occupancy.js';
import { CapacityWakeup } from './wakeup.js';

/** Decides which endpoint can write next, and resumes the blocked ones in turn. */
export class WriteCapacity {
  readonly #endpoints: EndpointTable;
  readonly #workQueue: WorkQueue;
  readonly #egress: Egress;
  readonly #submission: RecordSubmission;
  readonly #drain: Drain;
  readonly #occupancy: Occupancy;
  readonly #turns = new WriteTurnTracker();
  readonly #wakeup: CapacityWakeup;

  constructor(
    driver: Driver,
    scheduler: Scheduler,
    endpoints: EndpointTable,
    workQueue: WorkQueue,
    egress: Egress,
    submission: RecordSubmission,
    drain: Drain,
    metrics?: TransportObserver
  ) {
    this.#endpoints = endpoints;
    this.#workQueue = workQueue;
    this.#egress = egress;
    this.#submission = submission;
    this.#drain = drain;
    this.#occupancy = new Occupancy(driver, metrics);
    this.#wakeup = new CapacityWakeup(driver, scheduler, submission, () => this.resume(), metrics);
  }

  get hasCapacity(): boolean {
    if (!this.#canWrite()) return false;

    const bytes = this.observeDriverBytes();

    return this.#canWrite() && this.#egress.hasCapacity(bytes);
  }

  #canWrite(): boolean {
    return !this.isReserved && this.#submission.failure === undefined && this.#turns.permitsWrite;
  }

  get isRequested(): boolean {
    return this.#wakeup.isRequested;
  }

  /** True while the next record exceeds the driver's current record capacity. */
  get isRecordWaiting(): boolean {
    return this.#wakeup.isRecordWaiting;
  }

  get isReserved(): boolean {
    return this.#occupancy.isReserved;
  }

  get reservedBytes(): number {
    return this.#occupancy.reservation?.bytes ?? 0;
  }

  /** Infinity if another writer has priority over deliveries. */
  get outputBytes(): number {
    if (this.isReserved || this.#occupancy.isBuildSlotInUse) return Infinity;

    // The driver can commit ordered output or grant another writer capacity during the read.
    const driverBytes = this.observeDriverBytes();

    if (this.hasWaitingWriters(undefined, driverBytes) || this.isReserved || this.#occupancy.isBuildSlotInUse)
      return Infinity;

    return this.#egress.pendingBytes + driverBytes;
  }

  observeDriverBytes(): number {
    return this.#occupancy.observeDriverBytes();
  }

  consumeTurn(): void {
    this.#turns.consumeTurn();
  }

  canForward(endpoint: Endpoint, bytes: number, isCurrent: () => boolean): boolean {
    if (this.isReserved || this.#egress.isEncoding || this.hasWaitingWriters()) return false;

    const driverBytes = this.observeDriverBytes();

    // The driver can detach this endpoint or grant another reservation during the probe.
    if (!isCurrent() || this.isReserved || this.#submission.failure !== undefined) return false;
    if (this.#egress.canForward(driverBytes, bytes)) return true;
    if (
      bytes <= this.#egress.getReservationLimit(driverBytes) &&
      (this.#turns.isInTurn || this.#egress.hasCapacity(driverBytes))
    )
      this.#occupancy.reserve(endpoint, bytes);

    return false;
  }

  tryAcquireBuildSlot(): boolean {
    if (this.#occupancy.isBuildSlotInUse) return false;
    // The driver's capacity probe can accept another endpoint.
    if (!this.hasCapacity || this.#occupancy.isBuildSlotInUse) return false;
    this.#occupancy.acquireBuildSlot();
    if (this.#turns.isInTurn) this.#turns.consumeTurn();

    return true;
  }

  releaseBuildSlot(): void {
    this.#occupancy.releaseBuildSlot();
  }

  requestBuildSlot(): void {
    if (!this.hasCapacity) return this.request();
    this.#wakeup.recordRequest();
    this.scheduleResume();
  }

  hasWaitingWriters(except?: Route, driverBytes?: number): boolean {
    if (this.#turns.isInTurn || !this.isRequested) return false;

    return this.#endpoints.needsCapacity(
      except,
      this.#egress.getReservationLimit(driverBytes ?? this.observeDriverBytes())
    );
  }

  request(): void {
    this.#wakeup.request();
  }

  setDeliveryRetry(retry: (() => void) | undefined): void {
    this.#wakeup.setDeliveryRetry(retry);
  }

  waitForRecord(retry: () => void): void {
    this.#wakeup.waitForRecord(retry);
  }

  resumeRecord(): void {
    this.#wakeup.resumeRecord();
  }

  refresh(): void {
    if (this.isRequested && !this.#workQueue.needsCapacity && !this.#endpoints.needsCapacity())
      this.#wakeup.cancelRequest();
    this.#drain.scheduleCheck();
  }

  detach(endpoint: Endpoint): void {
    if (this.#occupancy.releaseReservation(endpoint)) this.scheduleResume();
    this.refresh();
  }

  scheduleResume(): void {
    this.#wakeup.scheduleResume();
  }

  resumeAfterFlush(): void {
    if (!this.isRequested) return;

    const { reservation } = this.#occupancy;

    if (reservation === undefined ? !this.hasCapacity : !this.#canForwardReservation(reservation.bytes)) return;
    this.scheduleResume();
  }

  resume(): void {
    if (!this.isRequested) return;

    const endpoints = this.#endpoints.listEndpoints();
    const { reservation } = this.#occupancy;

    if (reservation !== undefined) {
      const { endpoint, bytes } = reservation;
      const canForward = this.#canForwardReservation(bytes);

      if (this.#occupancy.reservation !== reservation) return;
      if (!canForward) return this.request();
      this.#occupancy.clearReservation();
      this.#turns.setNextEndpoint(endpoints.indexOf(endpoint));
    }

    if (!this.hasCapacity) return this.request();
    this.#wakeup.cancelRequest();

    const countBefore = this.#turns.turnCounter;

    this.#resumeEndpoints(endpoints);
    this.#workQueue.resumeDispatch();
    if (this.isRequested) this.refresh();
    if (!this.isRequested || !this.hasCapacity || countBefore === this.#turns.turnCounter) return;
    this.scheduleResume();
  }

  clear(): void {
    this.#occupancy.clearReservation();
    this.#wakeup.clear();
  }

  #resumeEndpoints(endpoints: readonly Endpoint[]): void {
    const start = this.#turns.nextEndpoint;

    for (let offset = 0; offset < endpoints.length; offset++) {
      if (!this.hasCapacity) return this.request();

      const index = (start + offset) % endpoints.length;

      if (!this.#resumeEndpoint(endpoints[index]!)) continue;
      this.#turns.setNextEndpoint(index + 1);
    }
  }

  /** Returns true if the endpoint wrote. */
  #resumeEndpoint(endpoint: Endpoint): boolean {
    const countBefore = this.#turns.turnCounter;

    this.#turns.beginTurn();
    try {
      endpoint.resumeWrites?.();
      if (this.hasCapacity) endpoint.resumeBuilder?.();
    } finally {
      this.#turns.endTurn();
    }

    if (endpoint.hasPendingBuilder?.()) this.requestBuildSlot();

    return countBefore !== this.#turns.turnCounter;
  }

  #canForwardReservation(bytes: number): boolean {
    return this.#egress.canForward(this.observeDriverBytes(), bytes);
  }
}
