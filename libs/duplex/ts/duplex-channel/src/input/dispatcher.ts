import { FrameKind } from '@typeport/duplex-core/wire';
import type { Frame, FragmentMark } from '@typeport/duplex-transport/endpoint';
import type { Session } from '../session/identity.js';
import { MessageSegment } from '@typeport/duplex-core';

import type { Connection } from '../connection/lifecycle.js';
import type { NotificationReceiver } from '../dispatch/notifications.js';
import type { RequestReceiver } from '../dispatch/requests.js';
import type { IncomingFlowTable } from '../flows/inbound/table.js';
import type { OutgoingFlowTable } from '../flows/outbound/table.js';
import type { RemoteClose } from './close.js';

/** Passes each frame to the connection, or to the exchange it belongs to. */
export class FrameDispatcher {
  readonly #connection: Connection;
  readonly #remoteClose: RemoteClose;
  readonly #notifications: NotificationReceiver;
  readonly #requests: RequestReceiver;
  readonly #incomingFlows: IncomingFlowTable;
  readonly #outgoingFlows: OutgoingFlowTable;

  constructor(
    connection: Connection,
    remoteClose: RemoteClose,
    notifications: NotificationReceiver,
    requests: RequestReceiver,
    incomingFlows: IncomingFlowTable,
    outgoingFlows: OutgoingFlowTable
  ) {
    this.#connection = connection;
    this.#remoteClose = remoteClose;
    this.#notifications = notifications;
    this.#requests = requests;
    this.#incomingFlows = incomingFlows;
    this.#outgoingFlows = outgoingFlows;
  }

  dispatch(connection: number | undefined, frame: Frame, mark?: FragmentMark): void {
    if (this.#remoteClose.isPending) {
      if (frame.kind === FrameKind.Open) this.#connection.deferControl(frame);

      return;
    }

    switch (frame.kind) {
      case FrameKind.Close:
        if (this.#remoteClose.tryDefer(frame, connection)) return;

        return this.#connection.handleControl(frame, connection);
      case FrameKind.Listen:
      case FrameKind.Open:
      case FrameKind.Ack:
      case FrameKind.Refuse:
      case FrameKind.Ping:
      case FrameKind.Pong:
        return this.#connection.handleControl(frame, connection);
      default:
        break;
    }

    const session = connection === undefined ? undefined : this.#connection.findSession(connection);

    if (session === undefined) return;
    this.#connection.recordActivity();
    // Activity can report a recovery, whose listeners can end the session.
    if (!this.#connection.isActive(session)) return;
    this.#dispatchData(session, frame, mark);
  }

  #dispatchData(session: Session, frame: Frame, mark: FragmentMark | undefined): void {
    switch (frame.kind) {
      case FrameKind.Message:
        if (frame.id === undefined) this.#notifications.receive(session, frame.typeId, frame.body, mark);
        else this.#requests.receive(session, frame.typeId, frame.id, frame.body);

        return;
      case FrameKind.ResponseStart:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseStart, frame.body, session);
      case FrameKind.ResponseItem:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseItem, frame.body, session);
      case FrameKind.ResponseItems:
        return this.#outgoingFlows.get(frame.id)?.handleResponseItems(frame.count, frame.body, session);
      case FrameKind.ResponseEnd:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseEnd, frame.body, session);
      case FrameKind.Failure:
        if (frame.code !== undefined)
          return this.#outgoingFlows.get(frame.id)?.handleRejection(frame.code, frame.violation);

        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.Failure, frame.body, session);
      case FrameKind.MessageItem:
        return this.#incomingFlows.get(frame.id)?.handleSegment(MessageSegment.MessageItem, frame.body, session);
      case FrameKind.MessageItems:
        return this.#incomingFlows.get(frame.id)?.handleMessageItems(frame.count, frame.body, session);
      case FrameKind.MessageEnd:
        return this.#incomingFlows.get(frame.id)?.handleSegment(MessageSegment.MessageEnd, frame.body, session);
      case FrameKind.ResponseCredit:
        return this.#incomingFlows.get(frame.id)?.handleCredit(frame.count);
      case FrameKind.MessageCredit:
        return this.#outgoingFlows.get(frame.id)?.handleCredit(frame.count);
      case FrameKind.Cancel:
        return this.#incomingFlows.get(frame.id)?.cancel();
      default:
        return;
    }
  }
}
