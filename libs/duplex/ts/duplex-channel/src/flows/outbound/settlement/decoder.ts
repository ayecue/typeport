import type { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Violation, MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../../../session/identity.js';

import type { OutgoingFlow } from '../flow.js';

export class ResponseDecoder {
  static receiveSegment(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    let value: unknown;

    try {
      flow.validateSegment(segment, body);
      value = session.readSegment(segment, flow.type, body);
    } catch (error) {
      if (!flow.isAwaitingResponse) return;

      const failure = error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage);

      if (segment === MessageSegment.ResponseEnd || segment === MessageSegment.Failure)
        return flow.receiveFinal(() => flow.failWith(failure));

      return flow.receiveItemError(failure);
    }

    // The codec can run user code that ends the flow.
    if (!flow.isAwaitingResponse) return;
    switch (segment) {
      case MessageSegment.ResponseStart:
        return flow.inbox?.start(value);
      case MessageSegment.ResponseItem:
        return flow.receiveItem(value);
      case MessageSegment.Failure:
        return flow.receiveFinal(() => flow.failWith(ChannelError.fail(value)));
      default:
        return flow.receiveFinal(() => flow.completeWith(value));
    }
  }

  static receiveRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void {
    const error = violation === undefined ? ChannelError.reject(code) : ChannelError.createInvalid(violation);

    flow.receiveFinal(() => flow.failWith(error));
  }
}
