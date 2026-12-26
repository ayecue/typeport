import type { BinaryReader } from '@typeport/typecast-binary';

import type { ErrorCode, Violation, MessageSegment } from '@typeport/duplex-core';
import type { Session } from '../../session/identity.js';

import type { OutgoingFlow } from './flow.js';
import { DeliveryPendingState } from './settlement/delivery.js';
import { CommitState } from './settlement/commit.js';
import { DispatchState } from './states/dispatch.js';
import { OutcomeState } from './states/outcome.js';
import { QueueState } from './states/queue.js';
import { ResponsePendingState } from './states/response.js';

export interface OutgoingState {
  readonly isAwaitingResponse?: boolean;
  startDispatch(flow: OutgoingFlow): void;
  finishDispatch(flow: OutgoingFlow): void;
  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void;
  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void;
  handleCredit(flow: OutgoingFlow, count: number): void;
  settleDelivery?(): void;
  cancel(flow: OutgoingFlow, code: ErrorCode): void;
  end(flow: OutgoingFlow, error: Error): void;
}

export const OUTGOING_STATES = {
  queue: new QueueState() as OutgoingState,
  dispatch: new DispatchState() as OutgoingState,
  commit: new CommitState() as OutgoingState,
  responsePending: new ResponsePendingState() as OutgoingState,
  outcome: new OutcomeState() as OutgoingState,

  createDeliveryPending(delivery?: () => void): OutgoingState {
    return new DeliveryPendingState(delivery);
  }
} as const;
