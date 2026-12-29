import type { IncomingState } from '../state.js';

export class CompleteState implements IncomingState {
  proceed(): void {}

  handleSegment(): void {}

  handleCredit(): void {}

  cancel(): void {}

  end(): void {}

  handleReturn(): void {}

  handleReject(): void {}
}
