import type { ChannelMetricsReader } from '@typeport/duplex-metrics-channel';
import type { MetricsReader } from '@typeport/duplex-metrics-transport';
import type { LogReader } from '@typeport/duplex-event-log';
import type { Channel, ConnectionState } from '../../../src/index.js';
import type { Protocol, PeerOf } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { takeLogReader } from '@typeport/duplex-event-log';

import type { DetachedChannelSample } from '../batch/channel-sample.js';
import type { DetachedTransportSample } from '../batch/transport-sample.js';
import { Deadline } from '../deadline.js';
import type { ExportSink } from '../sinks/sink.js';
import { ChannelEntry } from './entries/channel.js';
import type { SampledEntry } from './entries/entry.js';
import { SampleRotation } from './entries/rotation.js';
import { TransportEntry } from './entries/transport.js';
import type { SamplerOptions } from './options.js';
import { Registration, type RegistrationHandle, RegistrationStatus } from './registration.js';
import type { SamplerShutdownReport } from './report.js';
import type { SamplerStatistics } from './statistics.js';

const DEFAULT_INTERVAL_MS = 1000;
const DEFAULT_MAX_REGISTRATIONS = 1024;
const DEFAULT_MAX_TRANSPORTS_PER_TICK = 32;
const DEFAULT_MAX_EVENTS_PER_TRANSPORT = 16;
const DEFAULT_MAX_CHANNELS_PER_TICK = 32;
const DRAIN_STEP_MS = 1;

/**
 * Rotates through bounded transport and channel readers and hands detached scalar batches to an ExportSink. It takes
 * one of the sink's owner places while it has registrations.
 */
export class Sampler {
  readonly #sink: ExportSink;
  readonly #intervalMs: number;
  readonly #maxEventsPerTransport: number;
  readonly #detailedChannelMetrics: boolean;
  readonly #clock: () => number;
  readonly #scheduleInterval: (periodMs: number, task: () => void) => () => void;
  readonly #transports: SampleRotation<DetachedTransportSample>;
  readonly #channels: SampleRotation<DetachedChannelSample>;
  /** Retained while idle, so that a batch that is still outstanding counts towards later registrations. */
  #ownerId: number | undefined;
  #hasOwnerPlace = false;
  #nextLocalId = 0;
  #batchSequence = 0;
  #batchesSubmitted = 0;
  #skippedTicks = 0;
  #omittedSamples = 0;
  #omittedEvents = 0;
  #isStopping = false;
  #shutdown: Promise<SamplerShutdownReport> | undefined;
  #stopTimer: (() => void) | undefined;

  constructor(options: SamplerOptions) {
    this.#sink = options.sink;
    this.#intervalMs = options.intervalMs ?? DEFAULT_INTERVAL_MS;
    this.#maxEventsPerTransport = options.maxEventsPerTransport ?? DEFAULT_MAX_EVENTS_PER_TRANSPORT;
    this.#detailedChannelMetrics = options.detailedChannelMetrics ?? false;
    this.#clock = options.clock ?? (() => performance.now());
    this.#scheduleInterval = options.scheduleInterval ?? Sampler.#createDefaultInterval;
    this.#transports = new SampleRotation(
      options.maxTransports ?? DEFAULT_MAX_REGISTRATIONS,
      options.maxTransportsPerTick ?? DEFAULT_MAX_TRANSPORTS_PER_TICK
    );
    this.#channels = new SampleRotation(
      options.maxChannels ?? DEFAULT_MAX_REGISTRATIONS,
      options.maxChannelsPerTick ?? DEFAULT_MAX_CHANNELS_PER_TICK
    );
  }

  get hasActiveTimer(): boolean {
    return this.#stopTimer !== undefined;
  }

  registerTransport(transport: Transport): RegistrationHandle {
    const status = this.#prepareRegistration(this.#transports);

    // A rejection lets the application retain the transport's only log reader.
    if (status !== RegistrationStatus.Registered) return Sampler.#createRejectedHandle(status);

    const handle = this.registerTransportReaders(getTransportMetrics(transport), takeLogReader(transport), transport);

    // A transport without monitoring releases the unused owner place.
    this.#releaseIfIdle();

    return handle;
  }

  /** Pass the transport if neither reader comes from it. Only a weak reference to it is retained. */
  registerTransportReaders(
    metrics: MetricsReader | undefined,
    log: LogReader | undefined,
    transport?: Transport
  ): RegistrationHandle {
    if (metrics === undefined && log === undefined) return Sampler.#createRejectedHandle(RegistrationStatus.Disabled);

    return this.#register(
      this.#transports,
      (registration) => new TransportEntry(registration, metrics, log, transport, this.#maxEventsPerTransport)
    );
  }

  registerChannel<P extends Protocol, L extends PeerOf<P>, State extends ConnectionState>(
    channel: Channel<P, L, State>
  ): RegistrationHandle {
    return this.registerChannelReader(getChannelMetrics(channel));
  }

  registerChannelReader(reader: ChannelMetricsReader | undefined): RegistrationHandle {
    if (reader === undefined) return Sampler.#createRejectedHandle(RegistrationStatus.Disabled);

    return this.#register(
      this.#channels,
      (registration) => new ChannelEntry(registration, reader, this.#detailedChannelMetrics)
    );
  }

  /**
   * Samples at most one bounded group if the sink grants a slot; skips without advancing log cursors otherwise. Releases
   * every registration once the sink is unavailable, since it never becomes available again.
   */
  sampleNow(): boolean {
    if (this.#isStopping || this.#isIdle) return false;
    if (!this.#sink.isAvailable) {
      this.#releaseRegistrations();

      return false;
    }

    if (this.#trySampleGroup()) return true;
    this.#skippedTicks++;

    return false;
  }

  /** Submits one final sample per registration and the unread events, then releases every registration. */
  stop(deadlineMs = 100): Promise<SamplerShutdownReport> {
    this.#shutdown ??= this.#stopWithin(new Deadline(deadlineMs));

    return this.#shutdown;
  }

  getStatistics(): SamplerStatistics {
    return {
      registeredTransports: this.#transports.size,
      registeredChannels: this.#channels.size,
      batchesSubmitted: this.#batchesSubmitted,
      skippedTicks: this.#skippedTicks,
      omittedSamples: this.#omittedSamples,
      omittedEvents: this.#omittedEvents
    };
  }

  get #isIdle(): boolean {
    return this.#transports.size === 0 && this.#channels.size === 0;
  }

  get #hasPending(): boolean {
    return this.#transports.hasPending || this.#channels.hasPending;
  }

  async #stopWithin(deadline: Deadline): Promise<SamplerShutdownReport> {
    this.#isStopping = true;
    this.#cancelTimer();
    this.#transports.beginFinalSampling();
    this.#channels.beginFinalSampling();
    try {
      while (this.#hasPending && this.#sink.isAvailable) {
        this.#trySampleGroup();
        if (!this.#hasPending || deadline.isExpired) break;
        await deadline.wait(DRAIN_STEP_MS);
      }
    } finally {
      this.#releaseRegistrations();
    }

    return {
      drained: this.#omittedSamples === 0 && this.#omittedEvents === 0,
      batchesSubmitted: this.#batchesSubmitted,
      skippedTicks: this.#skippedTicks,
      omittedSamples: this.#omittedSamples,
      omittedEvents: this.#omittedEvents
    };
  }

  #releaseRegistrations(): void {
    this.#omittedSamples += this.#transports.omittedSamples + this.#channels.omittedSamples;
    this.#omittedEvents += this.#transports.unreadEvents;
    this.#transports.disableAll();
    this.#channels.disableAll();
    this.#releaseIfIdle();
  }

  #trySampleGroup(): boolean {
    const ownerId = this.#ownerId;

    if (ownerId === undefined) return false;

    const grant = this.#sink.tryReserveSlot(ownerId, this.#isStopping);

    if (grant === undefined) return false;
    try {
      const sampleTimeMs = this.#clock();
      const transports = this.#transports.capture(sampleTimeMs);
      const channels = this.#channels.capture(sampleTimeMs);

      this.#batchesSubmitted++;
      grant.commit({ ownerId, sequence: ++this.#batchSequence, sampleTimeMs, transports, channels });
    } finally {
      grant.release();
      this.#releaseIfIdle();
    }

    return true;
  }

  #prepareRegistration<Sample>(rotation: SampleRotation<Sample>): RegistrationStatus {
    if (this.#isStopping || !this.#sink.isAvailable) return RegistrationStatus.Disabled;
    if (rotation.isFull) return RegistrationStatus.Full;
    if (this.#hasOwnerPlace) return RegistrationStatus.Registered;

    const ownerId = this.#sink.registerOwner(this.#intervalMs, this.#ownerId);

    if (ownerId === undefined) return RegistrationStatus.Full;
    this.#ownerId = ownerId;
    this.#hasOwnerPlace = true;

    return RegistrationStatus.Registered;
  }

  #register<Sample>(
    rotation: SampleRotation<Sample>,
    createEntry: (registration: Registration) => SampledEntry<Sample>
  ): RegistrationHandle {
    const status = this.#prepareRegistration(rotation);

    if (status !== RegistrationStatus.Registered) return Sampler.#createRejectedHandle(status);

    const registration = new Registration(++this.#nextLocalId, (registrationToRetire) => {
      rotation.retire(registrationToRetire);
      this.#releaseIfIdle();
    });

    rotation.add(createEntry(registration));
    this.#stopTimer ??= this.#scheduleInterval(this.#intervalMs, () => {
      this.sampleNow();
    });

    return registration;
  }

  #releaseIfIdle(): void {
    if (!this.#isIdle) return;
    this.#cancelTimer();
    if (this.#ownerId === undefined || !this.#hasOwnerPlace) return;
    this.#hasOwnerPlace = false;
    this.#sink.unregisterOwner(this.#ownerId);
  }

  #cancelTimer(): void {
    this.#stopTimer?.();
    this.#stopTimer = undefined;
  }

  static #createRejectedHandle(status: RegistrationStatus): RegistrationHandle {
    return { status, localId: undefined, unregister: () => {} };
  }

  static #createDefaultInterval(periodMs: number, task: () => void): () => void {
    const timer = setInterval(task, periodMs);

    if (typeof timer === 'object' && 'unref' in timer && typeof timer.unref === 'function') timer.unref();

    return () => clearInterval(timer);
  }
}
