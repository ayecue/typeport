import { MessageSegment } from '@typeport/duplex-core';
import type { OutgoingFlow } from '../flow.js';
import type { OutgoingState } from '../state.js';

/** The caller has its error already, but the exchange ID stays in use until the peer responds. */
export class CancelPendingState implements OutgoingState {
  readonly isAwaitingResponse = false;
  #active = true;

  get isActive(): boolean {
    return this.#active;
  }

  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment): void {
    if (segment !== MessageSegment.ResponseEnd && segment !== MessageSegment.Failure) return;
    this.handleRejection(flow);
  }

  handleRejection(flow: OutgoingFlow): void {
    this.#active = false;
    flow.receiveFinal(() => flow.finishCancellation());
  }

  handleCredit(): void {}

  settleDelivery(): void {}

  cancel(): void {}

  end(flow: OutgoingFlow): void {
    this.#active = false;
    flow.finishCancellation();
  }
}
