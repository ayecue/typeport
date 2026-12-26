import type { Driver } from '../../driver/contract.js';
import type { Endpoint } from '../../endpoint/table.js';
import type { TransportObserver } from '../../monitoring/transport.js';

export interface ForwardReservation {
  readonly endpoint: Endpoint;
  readonly bytes: number;
}

/** Tracks what occupies the output: the driver's queue, a reservation for a relayed batch and the build slot. */
export class Occupancy {
  readonly #driver: Driver;
  readonly #metrics: TransportObserver | undefined;
  #reservation: ForwardReservation | undefined;
  #buildSlotInUse = false;

  constructor(driver: Driver, metrics?: TransportObserver) {
    this.#driver = driver;
    this.#metrics = metrics;
  }

  get reservation(): ForwardReservation | undefined {
    return this.#reservation;
  }

  get isReserved(): boolean {
    return this.#reservation !== undefined;
  }

  get isBuildSlotInUse(): boolean {
    return this.#buildSlotInUse;
  }

  observeDriverBytes(): number {
    const bytes = this.#driver.getQueuedBytes();

    this.#metrics?.observeDriverBytes(bytes);

    return bytes;
  }

  reserve(endpoint: Endpoint, bytes: number): void {
    this.#reservation = { endpoint, bytes };
  }

  /** Returns false if the endpoint has no reservation. */
  releaseReservation(endpoint: Endpoint): boolean {
    if (this.#reservation?.endpoint !== endpoint) return false;
    this.#reservation = undefined;

    return true;
  }

  clearReservation(): void {
    this.#reservation = undefined;
  }

  acquireBuildSlot(): void {
    this.#buildSlotInUse = true;
  }

  releaseBuildSlot(): void {
    this.#buildSlotInUse = false;
  }
}
