import type { SendPolicy } from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';

import { ErrorCode, type Role, type PeerOf, type Protocol, type IMessage } from '@typeport/duplex-core';
import type { HandshakeState, Transport } from '@typeport/duplex-transport';
import {
  type Control,
  EndpointRegistration,
  type Endpoint,
  type InboundSlice
} from '@typeport/duplex-transport/endpoint';
import type { ChannelObserver, ChannelGauges, ChannelGaugeSource } from '../monitoring/channel.js';

import { ObservationFactory } from '@typeport/duplex-transport/observation';

import type { ConnectionRole, HandshakeControl } from './index.js';

import type { Health } from '../session/health.js';
import { Connection } from '../connection/lifecycle.js';
import type { ConnectionListener, ConnectionState, ControlHost, ControlTransition } from '../connection/state.js';
import { DeliveryBinding } from '../delivery/binding.js';
import { DeliveryRoute } from '../delivery/route.js';
import { ExchangePipeline } from '../flows/exchanges.js';
import { ControlWriter } from '../output/controls.js';
import { MessageQueue } from '../output/queue.js';
import type { MessageSender } from '../output/sender.js';
import type { RouterChain } from '../router/chain.js';
import type { ChannelEmitter } from './events.js';
import type { ChannelSettings } from '../configuration/settings.js';

/** A channel's attachment to its transport. It can outlive the channel until its last Close is written. */
export class ChannelEndpoint<P extends Protocol, L extends PeerOf<P>>
  implements Endpoint, ConnectionListener, ControlHost
{
  readonly connection: Connection;
  readonly sender: MessageSender;
  readonly delivery: DeliveryBinding;
  readonly #access: EndpointRegistration;
  readonly #settings: ChannelSettings;
  readonly #events: ChannelEmitter;
  readonly #metrics: ChannelObserver | undefined;
  readonly #gaugeSource: ChannelGaugeSource | undefined;
  readonly #exchanges: ExchangePipeline<P, L>;
  readonly #controls: ControlWriter;
  #started = false;
  #stopHealthChecks: (() => void) | undefined;

  constructor(
    owner: object,
    protocol: P,
    role: Role,
    transport: Transport,
    settings: ChannelSettings,
    policy: SendPolicy<IMessage>,
    connectionRole: ConnectionRole,
    routerChain: RouterChain<P, L>,
    events: ChannelEmitter
  ) {
    const { channel, messages } = protocol;
    const access = new EndpointRegistration(transport, protocol, role);
    const { scheduler, writer, dispatch, metrics: transportMetrics, log } = access;
    const { limits } = settings;
    const createMetrics = ObservationFactory.resolve('channel', settings.metrics);

    if (createMetrics !== undefined) {
      this.#gaugeSource = { readGauges: (includeScan) => this.#readGauges(includeScan) };
      this.#metrics = createMetrics(owner, this.#gaugeSource, channel, role);
    }

    const metrics = this.#metrics;

    this.#access = access;
    this.#settings = settings;
    this.#events = events;

    const messageQueue = new MessageQueue(settings, writer);
    const connection = new Connection(connectionRole, settings.codec, settings.healthCheck, this, this, metrics, log);
    const exchanges = new ExchangePipeline({
      scheduler,
      writer,
      dispatch,
      transportMetrics,
      settings,
      limits,
      messages,
      role,
      policy,
      routerChain,
      connection,
      messageQueue,
      metrics
    });

    this.connection = connection;
    this.sender = exchanges.sender;
    this.delivery = new DeliveryBinding(
      settings,
      connection,
      writer,
      new DeliveryRoute(policy.catalog, connection, exchanges.output),
      metrics
    );
    this.#exchanges = exchanges;
    this.#controls = new ControlWriter(writer, exchanges.output);
  }

  getHandshakeState(): HandshakeState {
    return this.connection.getHandshakeState(this.#controls.hasPendingHandshake);
  }

  handleEndBegin(reason: ErrorCode): void {
    this.#metrics?.beginEnd(reason, this.#readGauges(true));
  }

  handleEndFinish(): void {
    this.#metrics?.finishEnd();
  }

  #readGauges(includeExchangeScan: boolean): ChannelGauges {
    const handshakeState = this.getHandshakeState();

    return this.#exchanges.readGauges(handshakeState, includeExchangeScan);
  }

  get hasCapacity(): boolean {
    return this.#access.writer.hasCapacity;
  }

  get transportEndReason(): ErrorCode | undefined {
    return this.#access.endReason;
  }

  get pendingHandshake(): HandshakeControl | undefined {
    return this.#controls.pendingHandshake;
  }

  requestCapacity(): void {
    this.#access.writer.requestCapacity();
  }

  defer(task: () => void): void {
    this.#access.scheduler.defer(task);
  }

  createRandomBytes(): Uint8Array {
    return this.#access.createRandomBytes();
  }

  attach(): void {
    this.#access.attach(this);
  }

  activate(): void {
    if (!this.hasPendingStartup()) return;
    this.#access.scheduler.defer(() => this.#start());
  }

  hasPendingStartup(): boolean {
    return !this.#started && this.connection.reason === undefined;
  }

  runHealthCheck(): void {
    if (!this.#started) return;
    this.connection.runHealthCheck();
  }

  /** The driver can deliver an Open before startup fails, so end its session as well. */
  #abort(): void {
    this.#runTeardown(() => this.connection.close(ErrorCode.ClosedChannel));
    if (this.#controls.hasPendingClose) return;
    this.#runTeardown(this.#access.detach);
  }

  #start(): void {
    if (this.#started || this.connection.reason !== undefined) return;
    this.#started = true;

    const endReason = this.#access.startupFailure;

    if (this.#exchanges.hasPendingPeerClose && this.transportEndReason !== undefined) return;
    if (endReason !== undefined) return this.connection.handleTransportEnd(endReason, this.#access.peerCore);

    try {
      this.#startHealthChecks();
      this.connection.start();
      this.#access.writer.checkDrain();
    } catch (error) {
      this.#abort();
      throw error;
    }
  }

  #startHealthChecks(): void {
    const { healthCheck } = this.#settings;

    if (healthCheck === undefined) return;

    const stop = this.#access.scheduler.scheduleInterval(healthCheck.interval, () => this.connection.runHealthCheck());

    // A scheduler can run the task, which can close the channel, before it returns.
    if (this.connection.reason !== undefined) return stop();
    this.#stopHealthChecks = stop;
  }

  receive(inbound: InboundSlice): boolean {
    return this.#exchanges.input.receive(inbound);
  }

  receiveReusable(inbound: InboundSlice): boolean {
    return this.#exchanges.input.receive(inbound);
  }

  hasPendingOutput(): boolean {
    return (
      this.#controls.hasPendingClose ||
      this.connection.hasPendingRoleOutput ||
      this.#controls.hasPendingHandshake ||
      this.#exchanges.capacity.hasPendingOutput
    );
  }

  hasPendingClose(): boolean {
    return this.#controls.hasPendingClose;
  }

  hasPendingBuilder(): boolean {
    return this.#exchanges.hasPendingBuilder;
  }

  resumeBuilder(): boolean {
    return this.#exchanges.resumeBuilder();
  }

  resumeWrites(): void {
    const controls = this.#controls;
    const transport = this.#access.writer;

    if (controls.hasPendingHandshake) {
      if (!controls.resumeHandshake()) return transport.requestCapacity();
      if (this.connection.hasPendingRoleOutput || this.#exchanges.capacity.hasPendingOutput)
        transport.requestCapacity();

      return;
    }

    if (this.connection.hasPendingRoleOutput) return this.connection.resumeRoleOutput();
    if (!controls.hasPendingClose) return this.#exchanges.capacity.resumeWrites();
    if (!controls.resumeClose()) return transport.requestCapacity();
    this.#access.detach();
  }

  hasPendingPeerClose(): boolean {
    return this.#exchanges.hasPendingPeerClose;
  }

  handleDisconnect(): void {
    this.close(ErrorCode.ConnectionLoss);
  }

  close(reason: ErrorCode): void {
    if (this.transportEndReason === undefined) return this.connection.close(reason);
    this.connection.handleTransportEnd(reason, this.#access.peerCore);
    this.#controls.clearClose();
    this.#access.detach();
  }

  handleControlOut(control: Control, connection: number | undefined): void {
    const isFinal = this.connection.reason !== undefined;
    const write = (): void => this.#controls.write(control, connection, isFinal);

    if (isFinal) this.#runTeardown(write);
    else write();
  }

  cancelHandshake(): void {
    this.#controls.cancelHandshake();
  }

  tryCommitControl(
    control: Control,
    connection: number | undefined,
    transition: ControlTransition,
    minor?: number
  ): boolean {
    return this.#exchanges.output.writeControl(control, connection, transition, minor);
  }

  handleConnect(): void {
    this.#controls.cancelHandshake();
    this.sender.flushQueue();
  }

  handleEnd(connection: number | undefined, reason: ErrorCode): void {
    this.#exchanges.endSession(
      connection,
      reason,
      () => {
        this.#controls.clearHandshake();
        this.#events.clearHealth();
      },
      (step) => this.#runTeardown(step)
    );
    this.#runTeardown(() => this.#access.dispatch.resumeDispatch());
  }

  /** A driver, scheduler or delivery strategy that fails must not stop the teardown. */
  #runTeardown(step: () => void): void {
    try {
      step();
    } catch (error) {
      handleError(error, this);
    }
  }

  handleClose(reason: ErrorCode): void {
    const stopHealthChecks = this.#stopHealthChecks;

    this.#stopHealthChecks = undefined;
    this.#runTeardown(() => this.#access.writer.flushAll());
    if (stopHealthChecks !== undefined) this.#runTeardown(stopHealthChecks);
    if (!this.#controls.hasPendingClose) this.#runTeardown(this.#access.detach);
    this.#events.resolveClose(reason);
  }

  handleEnter(state: ConnectionState): void {
    this.#events.publishState(state, this.connection);
  }

  handleHealth(health: Health): void {
    this.#events.publishHealth(health);
  }
}
