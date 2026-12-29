import type { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import type { IncomingFlow } from '../flow.js';
import type { IncomingState } from '../state.js';

export class ReadyState implements IncomingState {
  proceed(flow: IncomingFlow): void {
    if (!flow.tryHandle()) return flow.rejectBeforeDispatch(ErrorCode.Overload);
    flow.readMessage();
  }

  handleSegment(flow: IncomingFlow, segment: MessageSegment, body: BinaryReader): void {
    flow.refreshDeadline();
    flow.storeEarlySegment(segment, body);
  }

  handleCredit(flow: IncomingFlow, count: number): void {
    flow.itemWriter?.grant(count);
  }

  cancel(flow: IncomingFlow): void {
    flow.rejectBeforeDispatch(ErrorCode.Cancellation);
  }

  end(flow: IncomingFlow, reason: ErrorCode): void {
    flow.complete();
    flow.abort(ChannelError.createChannelEnd(reason));
  }

  handleReturn(): void {}

  handleReject(): void {}
}
