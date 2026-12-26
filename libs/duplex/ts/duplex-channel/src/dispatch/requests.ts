import type { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Role, type Protocol, type IMessage } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../session/identity.js';

import type { DispatchAccess } from '@typeport/duplex-transport/endpoint';
import type { IncomingHost } from '../flows/inbound/host.js';
import { IncomingFlow } from '../flows/inbound/flow.js';
import type { IncomingFlowTable } from '../flows/inbound/table.js';
import type { InputBudget } from './budget.js';

export class RequestReceiver {
  readonly #messages: Protocol['messages'];
  readonly #role: Role;
  readonly #timeout: number | undefined;
  readonly #inputBudget: InputBudget;
  readonly #dispatch: DispatchAccess;
  readonly #flows: IncomingFlowTable;
  readonly #host: IncomingHost;

  constructor(
    messages: Protocol['messages'],
    role: Role,
    timeout: number | undefined,
    inputBudget: InputBudget,
    dispatch: DispatchAccess,
    flows: IncomingFlowTable,
    host: IncomingHost
  ) {
    this.#messages = messages;
    this.#role = role;
    this.#timeout = timeout;
    this.#inputBudget = inputBudget;
    this.#dispatch = dispatch;
    this.#flows = flows;
    this.#host = host;
  }

  receive(session: Session, typeId: number, exchangeId: number, body: BinaryReader): void {
    const { responses } = this.#host;

    if (this.#flows.get(exchangeId) !== undefined) return;
    if (this.#inputBudget.isFull) return responses.writeRejection(session, exchangeId, ErrorCode.Overload);

    let remoteType: IMessage;
    let type: IMessage;

    try {
      remoteType = session.getRemoteType(this.#messages, this.#role, typeId);
      type = session.getLocalType(remoteType);
    } catch (error) {
      if (!(error instanceof ChannelError))
        return responses.writeRejection(session, exchangeId, ErrorCode.MalformedMessage);

      return responses.writeRejection(session, exchangeId, error.code ?? ErrorCode.MalformedMessage, error.violation);
    }

    if (!type.hasResponse) return responses.writeRejection(session, exchangeId, ErrorCode.UnhandledMessage);

    const timeout = type.timeout ?? this.#timeout;
    const flow = new IncomingFlow(
      this.#host,
      session,
      exchangeId,
      type,
      remoteType,
      timeout,
      body.getRemainderReader()
    );

    this.#flows.add(flow);
    this.#inputBudget.reserveInput();
    this.#dispatch.enqueue(flow);
  }
}
