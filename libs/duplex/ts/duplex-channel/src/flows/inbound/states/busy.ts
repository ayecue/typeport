import type { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Violation, type MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../../../session/identity.js';

import type { IncomingFlow } from '../flow.js';
import type { IncomingState } from '../state.js';

export class BusyState implements IncomingState {
  proceed(): void {}

  handleSegment(flow: IncomingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    flow.refreshDeadline();
    flow.readSegment(segment, body, session);
  }

  handleCredit(flow: IncomingFlow, count: number): void {
    flow.itemWriter?.grant(count);
  }

  cancel(flow: IncomingFlow): void {
    flow.rejectAndCancel(ErrorCode.Cancellation);
  }

  end(flow: IncomingFlow, reason: ErrorCode): void {
    flow.complete();
    flow.abort(ChannelError.createChannelEnd(reason));
  }

  handleReturn(flow: IncomingFlow, segment: MessageSegment, value: unknown): void {
    if (flow.deferResponseWrite(segment, value)) return;
    flow.complete();
    flow.finish();
    flow.respond(segment, value);
  }

  handleReject(flow: IncomingFlow, code: ErrorCode, violation?: Violation): void {
    flow.complete();
    flow.finish();
    flow.reject(code, violation);
  }
}
