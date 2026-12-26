import type { OutgoingFlow } from '../flow.js';
import { ResponsePendingState } from '../states/response.js';

/** The driver can receive the request and deliver its response before the sender finishes the dispatch. */
export class CommitState extends ResponsePendingState {
  override finishDispatch(flow: OutgoingFlow): void {
    flow.beginResponse();
  }
}
