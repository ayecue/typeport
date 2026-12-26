import type { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { OutgoingFlow } from '../flow.js';
import type { OutgoingState } from '../state.js';

/** The request can still be withdrawn from the queue. */
export class QueueState implements OutgoingState {
  readonly isAwaitingResponse = false;

  startDispatch(flow: OutgoingFlow): void {
    flow.beginDispatch();
  }

  finishDispatch(flow: OutgoingFlow): void {
    flow.beginResponse();
  }

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  settleDelivery(): void {}

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.withdraw();
    flow.failWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}
