import type { DeliveryStrategy, OrderedStrategyFactory, StrategyType } from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';

import { ErrorCode, Role, Capabilities } from '@typeport/duplex-core';

import { ContextRegistry, type EndpointAttachment } from './context.js';
import type { Driver } from './driver/contract.js';
import { WriteCompletion } from './driver/submission.js';
import { ChannelError } from './errors/channel.js';
import { Hub } from './hub/runtime.js';
import { FailureCategory, type EventLogFactory, type TransportEventSink } from './monitoring/events.js';
import { ObservationFactory } from './monitoring/factory.js';
import type {
  TransportObserver,
  TransportMetricsFactory,
  TransportGauges,
  TransportGaugeSource
} from './monitoring/transport.js';
import { RuntimeScheduler } from './scheduler/runtime.js';
import type { Scheduler } from './scheduler/contract.js';
import type { SecurityFactory } from './security/contract.js';
import { TransportDispatch } from './dispatch/transport.js';
import { WorkQueue } from './dispatch/queue.js';
import { EndpointTable, type Endpoint, type EndpointLifetime } from './endpoint/table.js';
import { BatchRouter } from './input/router.js';
import { TransportWriter } from './output/writer.js';
import { TransportReceiver } from './input/receiver.js';
import { HandshakeStartKind, TransportSecurity } from './security/session.js';

const MAX_CHANNEL_ID = 0xffff_ffff;

enum Startup {
  Ready,
  InFlight,
  SecurityHandshake,
  Active
}

export interface PreparedTransport {
  readonly transport: Transport;
  start(): void;
  dispose(): void;
}

export type DriverProfile = Pick<
  Driver,
  'capabilities' | 'transport' | 'streamWindow' | 'writeCompletion' | 'createRandomBytes'
>;

export interface TransportOptions {
  readonly security?: SecurityFactory;
  readonly scheduler?: Scheduler;
  readonly metrics?: TransportMetricsFactory;
  readonly logger?: EventLogFactory;
  readonly orderedStrategy?: OrderedStrategyFactory;
}

export class Transport {
  static readonly #activeDrivers = new WeakMap<Driver, Transport>();
  static readonly #owner = Symbol();

  readonly #driver: Driver;
  readonly #profile: DriverProfile;
  readonly #endpoints = new EndpointTable();
  readonly #router: BatchRouter;
  readonly #dispatch: TransportDispatch;
  readonly #security: TransportSecurity;
  readonly #writer: TransportWriter;
  readonly #receiver: TransportReceiver;
  readonly #metrics: TransportObserver | undefined;
  readonly #gaugeSource: TransportGaugeSource | undefined;
  readonly #log: TransportEventSink | undefined;
  #endReason: ErrorCode | undefined;
  #startup = Startup.Ready;
  #checkingSecurity = false;

  static prepare(driver: Driver, options: TransportOptions = {}): PreparedTransport {
    const transport = new Transport(Transport.#owner, driver, options);

    return Object.freeze({
      transport,
      start: () => transport.#start(),
      dispose: () => transport.#end(ErrorCode.ClosedChannel)
    });
  }

  private constructor(owner: symbol, driver: Driver, options: TransportOptions) {
    if (owner !== Transport.#owner) throw new TypeError('Use Transport.prepare to create a transport');
    if (Transport.#activeDrivers.has(driver)) throw new TypeError('the driver already has an active transport');

    // The options and the security factory can run user code that creates another transport.
    Transport.#activeDrivers.set(driver, this);
    try {
      this.#driver = driver;
      this.#profile = Object.freeze({
        capabilities: driver.capabilities,
        transport: driver.transport,
        streamWindow: driver.streamWindow,
        writeCompletion: driver.writeCompletion,
        createRandomBytes: () => driver.createRandomBytes()
      });

      const createLog = ObservationFactory.resolve('events', options.logger);
      const hub = Hub.current;
      const scheduler = options.scheduler ?? new RuntimeScheduler();
      const security = TransportSecurity.create(options.security);
      const isEnded = (): boolean => this.#endReason !== undefined;
      const advanceStartup = () => this.#advanceStartup();
      const createMetrics = ObservationFactory.resolve('transport', options.metrics);
      const reportsSubmissionFailures =
        (createMetrics !== undefined || createLog !== undefined) && driver.reportsSubmissionFailures;
      const end = (reason: ErrorCode, category?: FailureCategory, isEndOfStream?: boolean): void =>
        this.#end(
          reason,
          category === FailureCategory.Write && !reportsSubmissionFailures ? undefined : category,
          isEndOfStream
        );
      const log = createLog?.(this, this.#profile.transport);

      if (createMetrics !== undefined) {
        this.#gaugeSource = { readGauges: () => this.#readGauges() };
        this.#metrics = createMetrics(
          this,
          this.#gaugeSource,
          this.#profile.transport,
          this.#profile.writeCompletion === WriteCompletion.Tracked,
          reportsSubmissionFailures
        );
      }

      const metrics = this.#metrics;
      const workQueue = new WorkQueue(scheduler, hub, this, () => this.#writer.requestCapacity());

      this.#log = log;
      this.#router = new BatchRouter(this.#endpoints, isEnded, metrics);
      this.#security = security;
      this.#writer = new TransportWriter(
        driver,
        this.#profile.writeCompletion,
        scheduler,
        this.#endpoints,
        workQueue,
        this.#security,
        hub,
        end,
        () => this.#detachIfIdle(),
        advanceStartup,
        metrics,
        reportsSubmissionFailures,
        options.orderedStrategy?.()
      );
      this.#dispatch = new TransportDispatch(workQueue, this.#writer);
      this.#receiver = new TransportReceiver(
        driver,
        hub,
        this.#router,
        workQueue,
        this.#security,
        this.#writer,
        isEnded,
        end,
        () => this.#releaseDriver(),
        advanceStartup,
        metrics
      );
      ContextRegistry.register({
        transport: this,
        isStarted: () => this.#startup !== Startup.Ready && this.#endReason === undefined,
        scheduler,
        writer: this.#writer,
        dispatch: this.#dispatch,
        security: this.#security,
        metrics,
        log,
        reserve: (channel, role, endpoint, lifetime) => this.#reserve(channel, role, endpoint, lifetime)
      });
    } catch (error) {
      this.#releaseDriver(driver);
      throw error;
    }
  }

  get driver(): DriverProfile {
    return this.#profile;
  }

  #releaseDriver(driver = this.#driver): void {
    if (Transport.#activeDrivers.get(driver) !== this) return;
    try {
      driver.dispose?.();
    } catch (error) {
      handleError(error, this);
    } finally {
      Transport.#activeDrivers.delete(driver);
    }
  }

  #start(): void {
    if (this.#startup !== Startup.Ready || this.#endReason !== undefined)
      throw new TypeError('The transport has already started or ended');
    this.#startup = Startup.InFlight;
    try {
      this.#beginInput();
    } catch (error) {
      this.#endAfterFailure();
      throw error;
    }
  }

  #beginInput(): void {
    const { hasFailed, hasSecureSession } = this.#security;

    if (hasFailed) return this.#end(ErrorCode.Insecure, FailureCategory.Security);

    const handshake = hasSecureSession ? this.#security.startHandshake() : undefined;

    if (handshake !== undefined && handshake.kind === HandshakeStartKind.Failure) {
      this.#end(ErrorCode.Insecure, FailureCategory.Security);

      return;
    }

    if (this.#endReason !== undefined) return;
    // Rejected registrations still own their slots until close, but never need a reader or a handshake.
    this.#endpoints.rejectPending();
    if (this.#endReason !== undefined) return;
    if (hasSecureSession || this.#endpoints.hasRoutes || this.#driver.setIdle !== undefined) this.#openReceiver();
    if (this.#endReason !== undefined) return;
    if (!hasSecureSession) this.#driver.setIdle?.(this.#endpoints.size === 0);
    if (this.#endReason !== undefined) return;
    if (handshake?.message !== undefined) this.#writer.submitHandshake(handshake.message);
    this.#startup = Startup.SecurityHandshake;
    this.#advanceStartup();
  }

  #advanceStartup(): void {
    if (
      this.#startup !== Startup.SecurityHandshake ||
      this.#endReason !== undefined ||
      this.#writer.hasPendingHandshake
    )
      return;
    if (this.#checkingSecurity) return;
    this.#checkingSecurity = true;
    try {
      if (!this.#security.canSend(this.#end.bind(this))) return;
    } finally {
      this.#checkingSecurity = false;
    }

    if (this.#endReason !== undefined || this.#writer.hasPendingHandshake) return;
    this.#startup = Startup.Active;
    try {
      this.#endpoints.activateAll();
      this.#writer.checkDrain();
    } catch (error) {
      this.#endAfterFailure();
      throw error;
    }
  }

  /** The caller receives the startup error, so report an error of the teardown separately. */
  #endAfterFailure(): void {
    try {
      this.#end(ErrorCode.ConnectionLoss);
    } catch (error) {
      handleError(error, this);
    }
  }

  #openReceiver(): void {
    try {
      this.#receiver.open();
    } catch (error) {
      // Sessions, writes or endpoints that already use the failed subscription can't continue on another one.
      if (this.#receiver.hasReentered) this.#endAfterFailure();
      throw error;
    }
  }

  get endReason(): ErrorCode | undefined {
    return this.#endReason;
  }

  registerStrategy(strategy: DeliveryStrategy): void {
    if (!(this.#profile.capabilities & Capabilities.PERSISTENT)) throw ChannelError.createUnavailable();
    this.#writer.registerStrategy(strategy);
  }

  getDeliveryStats<T>(type: StrategyType<unknown, T>): T | undefined {
    return this.#writer.delivery?.getStats(type);
  }

  drain(signal?: AbortSignal): Promise<void> {
    return this.#writer.drain(signal);
  }

  pause(): void {
    this.#receiver.pause();
  }

  resume(): void {
    this.#receiver.resume();
  }

  #reserve(channel: number, role: Role, endpoint: Endpoint, lifetime: EndpointLifetime = endpoint): EndpointAttachment {
    this.#checkRoute(channel, role);

    const reservation = this.#endpoints.reserve(channel, role, endpoint, lifetime);

    return {
      publish: () => {
        if (this.#endReason !== undefined) return;
        reservation.publish();
      },
      reject: (onStart) => {
        if (this.#startup === Startup.Ready) return reservation.reject(onStart);
        onStart();
      },
      start: () => {
        if (this.#endReason !== undefined || this.#startup !== Startup.Active) return;
        if (this.#endpoints.find(channel, role) !== endpoint) return;
        this.#openReceiver();
        if (this.#endReason !== undefined || this.#endpoints.find(channel, role) !== endpoint) return;
        this.#driver.setIdle?.(false);
        if (this.#endReason !== undefined) return;
        this.#endpoints.activate(endpoint, channel, role);
      },
      detach: () => {
        if (!reservation.detach()) return;
        this.#writer.detach(endpoint);
        this.#handleDetach();
      }
    };
  }

  closeAll(reason: ErrorCode): void {
    // Transport shutdown owns the remaining callbacks, including those deferred until dispatch drains.
    for (const { lifetime } of this.#endpoints.listRegistrations()) {
      if (this.#endReason !== undefined) return;
      lifetime.close(reason);
    }

    this.#writer.flushAll();
  }

  #checkRoute(channelId: number, localRole: Role): void {
    if (!Number.isInteger(channelId) || channelId < 0 || channelId > MAX_CHANNEL_ID)
      throw new RangeError(`channelId must be an unsigned 32-bit integer, got ${channelId}`);
    if (localRole !== Role.Client && localRole !== Role.Provider)
      throw new TypeError(`localRole must be Role.Client or Role.Provider, got ${localRole}`);
    if (!Capabilities.supports(this.#profile.capabilities, localRole, Capabilities.NONE))
      throw new TypeError(`The driver does not support the ${Role[localRole]} role`);
  }

  #readGauges(): TransportGauges {
    return {
      orderedBytes: this.#writer.orderedBytes,
      reservedBytes: this.#writer.reservedBytes,
      pendingStrategyBytes: this.#writer.pendingStrategyBytes,
      submittedRecordPending: this.#writer.isPendingSubmission,
      waitingForCapacity: this.#writer.isWaitingForCapacity,
      readPauseActive: this.#receiver.isPaused,
      readyDispatchWork: this.#dispatch.readyCount,
      attachedChannels: this.#endpoints.size
    };
  }

  #handleDetach(): void {
    this.#writer.flushAll();
    this.#detachIfIdle();
  }

  #detachIfIdle(): void {
    if (this.#startup === Startup.Ready) return;
    // The final Close may still require an acknowledgement for the preceding batch.
    if (
      this.#endReason !== undefined ||
      this.#endpoints.size > 0 ||
      this.#security.hasSecureSession ||
      !this.#writer.isIdle ||
      !this.#driver.isWritable
    )
      return;
    if (this.#endReason !== undefined) return;
    try {
      if (this.#driver.setIdle !== undefined) this.#driver.setIdle(true);
      else this.#receiver.close();
    } catch (error) {
      // An endpoint attached while the subscription closed has no working subscription.
      if (this.#driver.setIdle === undefined && this.#endpoints.size > 0) this.#endAfterFailure();
      handleError(error, this);
    }
  }

  #end(reason: ErrorCode, failureCategory?: FailureCategory, isEndOfStream = false): void {
    if (this.#endReason !== undefined) return;
    this.#endReason = reason;
    this.#metrics?.beginEnd(reason, failureCategory, this.#readGauges());
    this.#log?.beginEnd(reason, failureCategory);

    const deferPeerClose =
      isEndOfStream &&
      this.#dispatch.hasQueuedWork &&
      this.#endpoints.listEndpoints().some((endpoint) => endpoint.hasPendingPeerClose?.());

    try {
      try {
        this.#writer.abort(reason);
        this.#router.clear();
        if (!deferPeerClose) this.#dispatch.clear();
      } finally {
        this.#receiver.close();
      }
    } finally {
      if (deferPeerClose) {
        // Disconnecting siblings releases their fragment marks and cancels requests waiting for output.
        this.#closeEndpoints(reason, true);
        this.#dispatch.enqueue({ proceed: () => this.#finishEnd(reason) });
      } else this.#finishEnd(reason);
    }
  }

  #finishEnd(reason: ErrorCode): void {
    try {
      this.#closeEndpoints(reason, false);
    } finally {
      this.#metrics?.finishEnd();
      this.#log?.finishEnd();
    }
  }

  #closeEndpoints(reason: ErrorCode, deferPeerClose: boolean): void {
    for (const { endpoint, lifetime, routable } of this.#endpoints.listRegistrations()) {
      try {
        if (deferPeerClose && routable && endpoint.hasPendingPeerClose?.()) continue;
        if (reason === ErrorCode.ConnectionLoss) lifetime.handleDisconnect();
        else lifetime.close(reason);
      } catch (error) {
        handleError(error, this);
      }
    }
  }
}
