import type { IncomingFlow } from '../flow.js';
import type { IncomingState } from '../state.js';

/** The peer has its rejection already, but the handler can still return. */
export class CancellationState implements IncomingState {
  proceed(): void {}

  handleSegment(): void {}

  handleCredit(): void {}

  cancel(): void {}

  end(flow: IncomingFlow): void {
    flow.complete();
  }

  handleReturn(flow: IncomingFlow): void {
    flow.complete();
  }

  handleReject(flow: IncomingFlow): void {
    flow.complete();
  }
}
