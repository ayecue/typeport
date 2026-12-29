import type { DispatchAccess, Work } from '@typeport/duplex-transport/endpoint';

import type { OutgoingFlow } from '../../flows/outbound/flow.js';

export class SettlementWork implements Work {
  readonly #flow: OutgoingFlow;

  private constructor(flow: OutgoingFlow) {
    this.#flow = flow;
  }

  /** Returns false if no earlier work is queued. */
  static tryEnqueue(dispatch: DispatchAccess, flow: OutgoingFlow): boolean {
    if (!dispatch.hasQueuedWork) return false;
    dispatch.enqueue(new SettlementWork(flow));

    return true;
  }

  proceed(): void {
    this.#flow.settle();
  }
}
