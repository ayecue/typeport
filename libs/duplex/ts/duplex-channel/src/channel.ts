import type { DeliverySender, DeliveryStatus, KeyedType, SendPolicy, StrategyType } from '@typeport/duplex-strategy';
import type { Callback, Disposable } from '@typeport/emitter';

import {
  ErrorCode,
  type Role,
  Capabilities,
  type Exchange,
  type NoResponse,
  type StreamExchange,
  type StreamResponse,
  type ValueResponse,
  type MessageOf,
  type PeerOf,
  type Protocol,
  type ExchangeOf,
  type IMessage,
  type Message,
  CORE,
  type VersionNumber
} from '@typeport/duplex-core';

import type { ConnectionRole } from './endpoint/index.js';
import type { Transport } from '@typeport/duplex-transport';
import type { Health } from './session/health.js';
import { ConnectionStateKind, type ConnectionState } from './connection/state.js';
import { ChannelEndpoint } from './endpoint/registration.js';
import { ChannelEmitter } from './endpoint/events.js';
import type { SendOptions } from './endpoint/options.js';
import { RouterChain } from './router/chain.js';
import type { MessageRouter } from './router/handler.js';
import type { ChannelSettings } from './configuration/settings.js';
import type { StreamWriter } from './streams/request/writer.js';
import type { ResponseStream } from './streams/response/reader.js';

export type HandleOf<X> =
  X extends ValueResponse<infer R, unknown>
    ? Promise<R>
    : X extends StreamResponse<infer S, infer E, infer I, unknown>
      ? ResponseStream<S, E, I>
      : X extends StreamExchange<infer E, infer I, infer Y>
        ? { readonly stream: StreamWriter<E, I>; readonly response: HandleOf<Y> }
        : void;

export type Handle<M> = HandleOf<ExchangeOf<M>>;

type SnapshotType<P extends Protocol, L extends PeerOf<P>> = Extract<
  P['messages'][number][number],
  IMessage<Message<L, object, NoResponse>> & { getSnapshotKey(message: never): number }
>;

type StateOf<State, Kind> = Extract<State, { readonly kind: Kind }>;

export abstract class Channel<
  P extends Protocol,
  L extends PeerOf<P>,
  State extends ConnectionState = ConnectionState
> {
  readonly closeEvent: Promise<ErrorCode>;
  readonly #routerChain = new RouterChain<P, L>();
  readonly #events = new ChannelEmitter<State>();
  readonly #endpoint: ChannelEndpoint<P, L>;

  protected constructor(
    transport: Transport,
    protocol: P,
    peer: L,
    connectionRole: ConnectionRole,
    settings: ChannelSettings,
    policy: SendPolicy<IMessage>,
    routers: readonly MessageRouter<P, L>[] = []
  ) {
    const localRole: Role = peer;

    if (connectionRole.role !== localRole)
      throw new TypeError(`role mismatch for "${protocol.channel}": expected ${localRole}, got ${connectionRole.role}`);
    Channel.checkSupport(transport.driver, protocol, localRole);
    if (routers.length > 0) this.#routerChain.add(routers);

    this.closeEvent = this.#events.closeEvent;
    this.#endpoint = new ChannelEndpoint(
      this,
      protocol,
      localRole,
      transport,
      settings,
      policy,
      connectionRole,
      this.#routerChain,
      this.#events as ChannelEmitter
    );
    this.#endpoint.attach();
  }

  protected static checkSupport(driver: Transport['driver'], protocol: Protocol, role: Role): void {
    const { channel, core, peers, requiredCapabilities = Capabilities.NONE } = protocol;

    if (!peers.includes(role)) throw new TypeError(`${role} isn't a peer of the protocol "${channel}"`);
    if (core.major !== CORE.major || core.minor > CORE.minor) {
      throw new TypeError(
        `"${channel}" builds on the core ${core.major}.${core.minor}, which this duplex-core doesn't support`
      );
    }

    if (Capabilities.supports(driver.capabilities, role, requiredCapabilities)) return;
    throw new TypeError(`the transports of "${driver.transport}" can't carry the channels of "${channel}"`);
  }

  get state(): State {
    return this.#endpoint.connection.state as State;
  }

  get connection(): number | undefined {
    return this.#endpoint.connection.activeId;
  }

  get version(): VersionNumber | undefined {
    return this.#endpoint.connection.session?.protocol;
  }

  get health(): Health {
    return this.#endpoint.connection.health;
  }

  get closeReason(): ErrorCode | undefined {
    return this.#endpoint.connection.reason;
  }

  use(...routers: MessageRouter<P, L>[]): this {
    this.#routerChain.add(routers);

    return this;
  }

  subscribeHandshake(hook: Callback<[StateOf<State, ConnectionStateKind.Init>]>): Disposable {
    return this.#events.subscribeState(ConnectionStateKind.Init, hook);
  }

  subscribeAck(hook: Callback<[StateOf<State, ConnectionStateKind.Active>]>): Disposable {
    return this.#events.subscribeState(ConnectionStateKind.Active, hook);
  }

  subscribeClose(hook: Callback<[StateOf<State, ConnectionStateKind.End>]>): Disposable {
    return this.#events.subscribeState(ConnectionStateKind.End, hook);
  }

  protected subscribeState<Kind extends ConnectionStateKind>(
    kind: Kind,
    hook: Callback<[StateOf<State, Kind>]>
  ): Disposable {
    return this.#events.subscribeState(kind, hook);
  }

  subscribeHealth(hook: Callback<[Health]>): Disposable {
    return this.#events.subscribeHealth(hook);
  }

  close(reason = ErrorCode.ClosedChannel): void {
    this.#endpoint.connection.close(reason);
  }

  runHealthCheck(): void {
    this.#endpoint.runHealthCheck();
  }

  send<M extends MessageOf<P> & Message<L, object, Exchange>>(message: M, options: SendOptions = {}): Handle<M> {
    return this.#endpoint.sender.send(message, options) as Handle<M>;
  }

  sendPrompt<M extends MessageOf<P> & Message<L, object, Exchange>>(message: M, options?: SendOptions): Handle<M> {
    return this.#endpoint.sender.send(message, options ?? {}, true) as Handle<M>;
  }

  protected getDeliverySender<R extends Role, T extends IMessage & KeyedType>(
    role: R
  ): DeliverySender<T> & { readonly role: R } {
    return this.#endpoint.delivery.capture(role);
  }

  bindDelivery<O>(type: SnapshotType<P, L>, strategy: StrategyType<O>, options: NoInfer<O>): void {
    this.#endpoint.delivery.bind(type, strategy, options);
  }

  submitDelivery(message: InstanceType<SnapshotType<P, L>>): DeliveryStatus {
    return this.#endpoint.delivery.submit(message);
  }

  invalidateDelivery(type: SnapshotType<P, L>, key: number): boolean {
    return this.#endpoint.delivery.invalidate(type, key);
  }

  flushDelivery(): void {
    this.#endpoint.delivery.flush();
  }
}
