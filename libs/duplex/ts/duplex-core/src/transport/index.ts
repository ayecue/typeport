import { Bundle } from '../channel/options.js';
import { CAPACITY_RETRY_MS, NO_LIMIT, SETTLE_ROUNDS } from '../const.js';
import { ErrorCode, type Role } from '../definition.generated.js';
import type { Driver } from '../driver/index.js';
import { EntropyUnavailable } from '../errors.js';
import type { FrameEncoder } from '../frame/encoder.js';
import type { Route } from '../frame/route.js';
import type { PeerOf, Protocol, SecurityLevel } from '../protocol/index.js';
import { ReceiveOutcomeKind, type Security } from '../security/secure.js';
import { Egress } from './egress.js';
import { EndpointTable, type Endpoint } from './endpoints.js';
import { TransportSecurity } from './security.js';
import { Hub } from '../hub/index.js';
import { WorkQueue, type Work } from './work-queue.js';
import { Relay } from './relay.js';

export interface TransportOptions {
  readonly security?: Security;
}

export class Transport {
  static readonly #transports = new WeakMap<Driver, Transport>();

  readonly driver: Driver;
  readonly #endpoints = new EndpointTable();
  readonly #egress = new Egress();
  readonly #workQueue: WorkQueue;
  readonly #security: TransportSecurity;
  readonly #flushTask = (): void => this.#settleThenFlush();
  readonly #flushStream = (): void => {
    if (this.#streamFlush !== 'scheduled') return;
    this.flush();
  };

  readonly #deferFlushTask = (): void => {
    this.#isFlushAfterEvent = false;
    this.#scheduleFlush();
  };

  readonly #sealAndSend = (batch: Uint8Array): void => {
    const sealedBatch = this.#security.seal(batch);

    if (sealedBatch === undefined) return;
    this.driver.send(sealedBatch);
  };

  readonly #hub = Hub.current;
  #hasPendingFlush = false;
  #streamFlush: 'requested' | 'scheduled' | undefined;
  #isFlushAfterEvent = false;
  #writeCount = 0;
  #settledWriteCount = 0;
  #settleRounds = 0;
  #closeReceiver: (() => void) | undefined;
  #endReason: ErrorCode | undefined;

  constructor(driver: Driver, options: TransportOptions = {}) {
    this.driver = driver;
    this.#workQueue = new WorkQueue(driver, this.#hub);

    let guard: TransportSecurity | undefined;

    try {
      guard = TransportSecurity.create(options.security);
    } catch (error) {
      if (!(error instanceof EntropyUnavailable)) throw error;
    }

    this.#security = guard ?? TransportSecurity.NONE;
    Transport.#transports.set(driver, this);
    if (guard === undefined) {
      this.#end(ErrorCode.Insecure);

      return;
    }

    if (!guard.hasSecureSession) return;
    this.#openReceiver();

    const firstHandshakeMessage = guard.startHandshake();

    if (firstHandshakeMessage === undefined) return;
    driver.send(firstHandshakeMessage);
  }

  static resolve(driver: Driver): Transport {
    return Transport.#transports.get(driver) ?? new Transport(driver);
  }

  get endReason(): ErrorCode | undefined {
    return this.#endReason;
  }

  get hasCapacity(): boolean {
    return this.#egress.hasCapacity(this.driver.getQueuedBytes());
  }

  /** Polls because drivers don't report when their queued bytes decrease. */
  scheduleCapacityRetry(task: () => void): () => void {
    return this.driver.scheduleTimeout(CAPACITY_RETRY_MS, task);
  }

  get hasQueuedWork(): boolean {
    return this.#workQueue.hasWork;
  }

  matchesSecurity(level: SecurityLevel | undefined, requiresSignature = false): boolean {
    return this.#security.matchesSecurity(level, requiresSignature);
  }

  attach(channel: number, role: Role, endpoint: Endpoint): () => void {
    const detach = this.#endpoints.attach(channel, role, endpoint);

    this.#openReceiver();

    return () => {
      if (!detach()) return;
      this.#handleDetach();
    };
  }

  begin(route: Route, bundle: Bundle, minor: number, maxFrame = NO_LIMIT): FrameEncoder {
    return this.#egress.begin(route, bundle, minor, maxFrame, this.driver.getQueuedBytes());
  }

  commit(isStream = false): void {
    if (!this.#egress.commitFrame()) return;
    if (isStream) this.#streamFlush ??= 'requested';
    this.#handleWrite();
  }

  enqueue(work: Work): void {
    this.#workQueue.enqueue(work);
  }

  addFragmentMark(owner: object): void {
    this.#workQueue.addFragmentMark(owner);
  }

  fillFragmentMark(owner: object): void {
    this.#workQueue.fillFragmentMark(owner);
  }

  removeFragmentMark(owner: object): void {
    this.#workQueue.removeFragmentMark(owner);
  }

  release(route: Route): void {
    this.#egress.aliases.release(route);
  }

  flush(): void {
    this.#hasPendingFlush = false;
    this.#streamFlush = undefined;
    if (!this.#security.canSend) return;
    this.#egress.flush(this.#sealAndSend);
    if (this.#egress.isEmpty) return;
    this.#scheduleFlush();
  }

  flushAll(): void {
    while (this.#security.canSend && !this.#egress.isEmpty) this.flush();
  }

  closeAll(reason: ErrorCode): void {
    for (const endpoint of this.#endpoints.toArray()) endpoint.close(reason);
    this.flushAll();
  }

  relay<P extends Protocol>(protocol: P, peer: PeerOf<P>, bundle: Bundle = Bundle.COMMON): Relay {
    return new Relay(this, protocol.channelId, peer, bundle);
  }

  #handleDetach(): void {
    this.flushAll();
    if (this.#endpoints.size > 0 || this.#security.hasSecureSession) return;
    this.#closeReceiver?.();
    this.#closeReceiver = undefined;
  }

  #handleWrite(): void {
    this.#writeCount++;
    // A chain of awaited sends can defer the driver's flush indefinitely by
    // adding microtasks, so limit the number of deferrals too.
    if (
      this.#egress.isFull ||
      (this.#streamFlush === 'scheduled' && this.#writeCount - this.#settledWriteCount >= SETTLE_ROUNDS)
    )
      this.flush();
    else if (this.#hub.inEvent) {
      if (this.#hasPendingFlush || this.#isFlushAfterEvent) return;
      this.#isFlushAfterEvent = true;
      this.#hub.scheduleAfterEvent(this.#deferFlushTask);
    } else this.#scheduleFlush();
  }

  #scheduleFlush(): void {
    if (this.#hasPendingFlush) return;
    this.#hasPendingFlush = true;
    this.#settledWriteCount = this.#writeCount;
    this.#settleRounds = 0;
    this.driver.defer(this.#flushTask);
  }

  #settleThenFlush(): void {
    if (!this.#hasPendingFlush) return;
    if (this.#streamFlush !== undefined && this.driver.deferStreamFlush !== undefined) {
      if (this.#streamFlush === 'scheduled') return;
      this.#streamFlush = 'scheduled';
      this.driver.deferStreamFlush(this.#flushStream);

      return;
    }

    if (this.#writeCount !== this.#settledWriteCount && this.#settleRounds < SETTLE_ROUNDS) {
      this.#settledWriteCount = this.#writeCount;
      this.#settleRounds++;
      queueMicrotask(this.#flushTask);

      return;
    }

    this.flush();
  }

  #openReceiver(): void {
    if (this.#endReason !== undefined) return;
    this.#closeReceiver ??= this.driver.open({
      receive: (batch) => this.#receive(batch),
      receiveReusable: (batch) => this.#receive(batch, true),
      handleDisconnect: () => this.#end(ErrorCode.ConnectionLoss)
    });
  }

  #routeBatch(batch: Uint8Array, reusable = false): boolean {
    const hub = this.#hub;

    hub.beginEvent();
    try {
      const released = this.#endpoints.routeBatch(batch, reusable);

      hub.processAfterBatch(this.#workQueue);

      return released;
    } finally {
      hub.endEvent();
    }
  }

  #receive(bytes: Uint8Array, reusable = false): boolean {
    const guard = this.#security;

    if (!guard.hasSecureSession) return this.#routeBatch(bytes, reusable);

    const outcome = guard.unseal(bytes);

    switch (outcome.kind) {
      case ReceiveOutcomeKind.Batch:
        this.#routeBatch(outcome.batch);

        return false;
      case ReceiveOutcomeKind.Reply:
        this.driver.send(outcome.reply);
        break;
      case ReceiveOutcomeKind.Failure:
        this.#end(ErrorCode.Insecure);

        return false;
      case ReceiveOutcomeKind.NoOutput:
        break;
    }

    this.flushAll();

    return false;
  }

  #end(reason: ErrorCode): void {
    if (this.#endReason !== undefined) return;
    this.#endReason = reason;
    this.#hasPendingFlush = false;
    this.#streamFlush = undefined;
    this.#endpoints.clearAliases();
    this.#egress.clear();
    this.#workQueue.clear();
    this.#closeReceiver?.();
    this.#closeReceiver = undefined;
    for (const endpoint of this.#endpoints.toArray()) {
      if (reason === ErrorCode.ConnectionLoss) endpoint.handleDisconnect();
      else endpoint.close(reason);
    }
  }
}
