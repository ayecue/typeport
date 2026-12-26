import type { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { OutgoingFlow } from '../flow.js';
import type { OutgoingState } from '../state.js';

export class DispatchState implements OutgoingState {
  readonly isAwaitingResponse = false;

  startDispatch(): void {}

  finishDispatch(flow: OutgoingFlow): void {
    flow.beginResponse();
  }

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  settleDelivery(): void {}

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}
