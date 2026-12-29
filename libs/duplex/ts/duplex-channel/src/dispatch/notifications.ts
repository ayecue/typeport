import type { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Role, type Protocol, type AnyMessage, type IMessage } from '@typeport/duplex-core';
import type { ChannelObserver } from '../monitoring/channel.js';
import type { Session } from '../session/identity.js';

import type { DispatchAccess, FragmentMark } from '@typeport/duplex-transport/endpoint';

import type { Connection } from '../connection/lifecycle.js';
import { RequestBody } from '../flows/inbound/request/body.js';
import { HandlerContext, type RouteContext } from '../router/context.js';
import type { ChannelSettings } from '../configuration/settings.js';
import type { InputBudget } from './budget.js';
import { NotificationWork } from './work/notification.js';

const NOTIFICATION_CONTEXT = new HandlerContext();

interface NotificationRouter {
  notify(typeId: number, message: AnyMessage, context: RouteContext): void;
}

export class NotificationReceiver {
  readonly #messages: Protocol['messages'];
  readonly #role: Role;
  readonly #settings: ChannelSettings;
  readonly #connection: Connection;
  readonly #inputBudget: InputBudget;
  readonly #dispatch: DispatchAccess;
  readonly #router: NotificationRouter;
  readonly #metrics: ChannelObserver | undefined;

  constructor(
    messages: Protocol['messages'],
    role: Role,
    settings: ChannelSettings,
    connection: Connection,
    inputBudget: InputBudget,
    dispatch: DispatchAccess,
    router: NotificationRouter,
    metrics?: ChannelObserver
  ) {
    this.#messages = messages;
    this.#role = role;
    this.#settings = settings;
    this.#connection = connection;
    this.#inputBudget = inputBudget;
    this.#dispatch = dispatch;
    this.#router = router;
    this.#metrics = metrics;
  }

  receive(session: Session, typeId: number, body: BinaryReader, mark?: FragmentMark): void {
    let remoteType: IMessage;

    try {
      remoteType = session.getRemoteType(this.#messages, this.#role, typeId);
    } catch {
      return;
    }

    if (this.#inputBudget.isFull) return this.#connection.close(ErrorCode.Overload);
    this.#inputBudget.reserveInput();
    this.#dispatch.enqueue(new NotificationWork(this, session, remoteType, body.getRemainderReader()), mark);
  }

  handle(session: Session, remoteType: IMessage, body: BinaryReader): void {
    this.#inputBudget.releaseInput();
    if (!this.#connection.isActive(session)) return;

    let message: AnyMessage;

    if (session.isNative) {
      try {
        message = RequestBody.readMessage(session, remoteType, body, this.#settings.validatesInput);
      } catch {
        this.#metrics?.recordInvalidNotification();

        return;
      }
    } else {
      const migrated = this.#readMigratedNotification(session, remoteType, body);

      if (migrated === undefined) return;
      message = migrated;
    }

    if (!this.#connection.isActive(session)) return;

    const type = message.constructor as IMessage;

    if (type.hasResponse) return;
    this.#router.notify(type.id, message, NOTIFICATION_CONTEXT);
  }

  #readMigratedNotification(session: Session, remoteType: IMessage, body: BinaryReader): AnyMessage | undefined {
    let rawMessage: AnyMessage;

    try {
      rawMessage = RequestBody.decodeRawMessage(session, remoteType, body, this.#settings.validatesInput);
    } catch {
      this.#metrics?.recordInvalidNotification();

      return undefined;
    }

    if (!this.#connection.isActive(session)) return undefined;
    if (session.interceptInboundMessage(remoteType, rawMessage).kind !== 'pass') return undefined;

    try {
      return session.convertInboundMessage(remoteType, rawMessage);
    } catch {
      this.#metrics?.recordInvalidNotification();

      return undefined;
    }
  }
}
