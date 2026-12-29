import type { BinaryReader } from '@typeport/typecast-binary';

import type { ErrorCode, Violation, MessageSegment } from '@typeport/duplex-core';
import type { Session } from '../../session/identity.js';

import type { IncomingFlow } from './flow.js';
import { BusyState } from './states/busy.js';
import { CancellationState } from './states/cancellation.js';
import { CompleteState } from './states/complete.js';
import { ReadyState } from './states/ready.js';

export interface IncomingState {
  proceed(flow: IncomingFlow): void;
  handleSegment(flow: IncomingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void;
  handleCredit(flow: IncomingFlow, count: number): void;
  cancel(flow: IncomingFlow): void;
  end(flow: IncomingFlow, reason: ErrorCode): void;
  handleReturn(flow: IncomingFlow, segment: MessageSegment, value: unknown): void;
  handleReject(flow: IncomingFlow, code: ErrorCode, violation?: Violation): void;
}

export const INCOMING_STATES = {
  ready: new ReadyState() as IncomingState,
  busy: new BusyState() as IncomingState,
  cancellation: new CancellationState() as IncomingState,
  complete: new CompleteState() as IncomingState
} as const;
