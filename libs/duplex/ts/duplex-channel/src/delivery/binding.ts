import type { DeliverySender, DeliveryStatus, KeyedType, StrategyType } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { ErrorCode, type Role, type AnyMessage, type IMessage } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { FrameEncoder, type DeliveryAccess } from '@typeport/duplex-transport/endpoint';
import type { ChannelObserver } from '../monitoring/channel.js';

import type { Connection } from '../connection/lifecycle.js';
import type { ChannelSettings } from '../configuration/settings.js';
import type { DeliveryRoute } from './route.js';

/** Hands keyed notifications to the delivery strategies of the transport. */
export class DeliveryBinding {
  readonly #settings: ChannelSettings;
  readonly #connection: Connection;
  readonly #delivery: DeliveryAccess;
  readonly #route: DeliveryRoute;
  readonly #metrics: ChannelObserver | undefined;

  constructor(
    settings: ChannelSettings,
    connection: Connection,
    delivery: DeliveryAccess,
    route: DeliveryRoute,
    metrics?: ChannelObserver
  ) {
    this.#settings = settings;
    this.#connection = connection;
    this.#delivery = delivery;
    this.#route = route;
    this.#metrics = metrics;
  }

  capture<R extends Role, T extends IMessage & KeyedType>(role: R): DeliverySender<T> & { readonly role: R } {
    const session = this.#connection.session;

    if (!session || role !== this.#connection.role) throw ChannelError.createUnavailable();
    this.#route.require(session);

    const sender: DeliverySender<T> & { readonly role: R } = {
      role,
      version: session.sendSession,
      connection: this.#connection.activeId!,
      maxMessage: this.#settings.maxMessage,
      bind: (type, strategy, options) => this.bind(type, strategy, options, session),
      submit: (message) => this.submit(message, session),
      invalidate: (type, key) => this.invalidate(type, key, session),
      flush: () => this.flush(session)
    };

    return Object.freeze(sender);
  }

  bind<O>(type: IMessage, strategy: StrategyType<O>, options: NoInfer<O>, session = this.#connection.session): void {
    const id = type.id;
    const route = this.#route.require(session, type);

    this.#delivery.bindDelivery(route, id, this.#settings.bundle, strategy, options);
    this.#route.require(session);
  }

  submit(message: AnyMessage, session = this.#connection.session): DeliveryStatus {
    if (!session) throw ChannelError.createUnavailable();

    const type = message.constructor as IMessage;
    const id = type.id;
    const route = this.#route.require(session, type);

    if (Object.getPrototypeOf(message) !== type.prototype) throw ChannelError.createUnavailable();

    const key = type.getSnapshotKey!(message);

    this.#route.require(session, type);

    const limit = this.#delivery.getDeliveryLimit(route, id, key);

    this.#route.require(session, type);

    const bound = Math.min(limit, this.#settings.maxMessage);
    const frame =
      bound > 0 &&
      BinaryWriter.encodeBounded(bound, (writer) => {
        const frames = new FrameEncoder(writer);

        frames.minor = session.minor;
        frames.validate(true, this.#settings.getBodyLimit(type));
        session.writeMessage(frames, message, undefined, type);
      });

    if (!frame) {
      this.#metrics?.recordOverloadReturn();
      throw ChannelError.reject(ErrorCode.Overload);
    }

    this.#route.require(session, type);

    try {
      return this.#delivery.submitDelivery(route, id, key, frame);
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#metrics?.recordOverloadReturn();
      throw error;
    }
  }

  invalidate(type: IMessage, key: number, session = this.#connection.session): boolean {
    if (!Number.isInteger(key) || key < 0 || key > 0xffff_ffff) throw new RangeError('Invalid delivery key');

    const id = type.id;
    const route = this.#route.find(session, type);

    return route !== undefined && this.#delivery.invalidateDelivery(route, id, key);
  }

  flush(session = this.#connection.session): void {
    const route = this.#route.find(session);

    if (route === undefined) return;
    this.#delivery.flushDelivery(route);
  }
}
