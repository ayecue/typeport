import type { OutgoingState } from '../state.js';

export class OutcomeState implements OutgoingState {
  readonly isAwaitingResponse = false;

  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  settleDelivery(): void {}

  cancel(): void {}

  end(): void {}
}
