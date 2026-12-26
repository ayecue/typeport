import type { BinaryReader } from '@typeport/typecast-binary';

import type { ErrorCode, Violation, MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../../../session/identity.js';

import type { OutgoingFlow } from '../flow.js';
import { ResponseDecoder } from '../settlement/decoder.js';
import type { OutgoingState } from '../state.js';

export class ResponsePendingState implements OutgoingState {
  readonly isAwaitingResponse = true;

  startDispatch(): void {}

  finishDispatch(_flow: OutgoingFlow): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    ResponseDecoder.receiveSegment(flow, segment, body, session);
  }

  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void {
    ResponseDecoder.receiveRejection(flow, code, violation);
  }

  handleCredit(flow: OutgoingFlow, count: number): void {
    flow.outbox?.grant(count);
  }

  settleDelivery(): void {}

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}
