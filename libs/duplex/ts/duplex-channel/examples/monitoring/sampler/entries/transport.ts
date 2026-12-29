import { SampleState } from '@typeport/duplex-transport/observation';
import type { MetricsReader, TransportMetrics } from '@typeport/duplex-metrics-transport';
import type { LogReader } from '@typeport/duplex-event-log';
import type { Transport } from '@typeport/duplex-transport';

import type { TransportCounterSnapshot } from '../../batch/counters.js';
import type { DetachedTransportSample } from '../../batch/transport-sample.js';
import type { Registration } from '../registration.js';
import type { SampledEntry } from './entry.js';

export class TransportEntry implements SampledEntry<DetachedTransportSample> {
  readonly registration: Registration;
  readonly #metrics: MetricsReader | undefined;
  readonly #log: LogReader | undefined;
  readonly #transport: WeakRef<Transport> | undefined;
  readonly #maxEvents: number;
  #previous: TransportCounterSnapshot | undefined;
  #lastSampleTimeMs: number | undefined;
  #isFinalSampling = false;
  #hasFinalSample = false;
  #isRetired = false;
  #remainingEvents = Infinity;

  constructor(
    registration: Registration,
    metrics: MetricsReader | undefined,
    log: LogReader | undefined,
    transport: Transport | undefined,
    maxEvents: number
  ) {
    this.registration = registration;
    this.#metrics = metrics;
    this.#log = log;
    this.#transport = transport === undefined ? undefined : new WeakRef(transport);
    this.#maxEvents = maxEvents;
  }

  get isPending(): boolean {
    if (!this.#isFinalSampling || !this.#hasFinalSample) return true;

    return this.#remainingEvents > 0 && this.unreadEvents > 0;
  }

  get isRetired(): boolean {
    return this.#isRetired;
  }

  get hasFinalSample(): boolean {
    return this.#hasFinalSample;
  }

  get unreadEvents(): number {
    return this.#log?.unreadCount ?? 0;
  }

  /** A live transport can log faster than the export drains it, so one log's capacity is the most that is read. */
  beginFinalSampling(): void {
    this.#isFinalSampling = true;
    this.#remainingEvents = this.#log?.capacity ?? 0;
  }

  capture(sampleTimeMs: number): DetachedTransportSample {
    const log = this.#log;
    const previous = this.#previous;
    const sampleAgeMs = Math.max(0, sampleTimeMs - (this.#lastSampleTimeMs ?? sampleTimeMs));
    const metrics = this.#hasFinalSample ? undefined : this.#metrics?.read();
    const events = log?.read(Math.min(this.#maxEvents, this.#remainingEvents)) ?? [];

    this.#lastSampleTimeMs = sampleTimeMs;
    this.#remainingEvents -= events.length;
    this.#hasFinalSample = this.#isFinalSampling;
    this.#isRetired = this.unreadEvents === 0 && this.#isFinished(metrics);
    if (metrics !== undefined) this.#previous = TransportEntry.#copyCounters(metrics);

    return {
      localId: this.registration.localId,
      sampleAgeMs,
      metrics,
      previous,
      events,
      lostEvents: log?.lostEvents ?? 0,
      endDetails: log?.endDetails
    };
  }

  #isFinished(metrics: TransportMetrics | undefined): boolean {
    const isCollected = this.#transport !== undefined && this.#transport.deref() === undefined;

    if (isCollected || this.#log?.isDetached || metrics?.state === SampleState.Detached) return true;
    if (metrics !== undefined && metrics.state !== SampleState.End) return false;

    return this.#log?.isEnded ?? true;
  }

  static #copyCounters(metrics: TransportMetrics): TransportCounterSnapshot {
    return {
      recordsReceived: metrics.recordsReceived,
      bytesReceived: metrics.bytesReceived,
      recordsSubmitted: metrics.recordsSubmitted,
      bytesSubmitted: metrics.bytesSubmitted,
      isSaturated: metrics.isSaturated
    };
  }
}
