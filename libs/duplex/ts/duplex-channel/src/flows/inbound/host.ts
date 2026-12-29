import type { ErrorCode, Violation, AnyMessage, IMessage, MessageSegment } from '@typeport/duplex-core';
import type { FrameKind } from '@typeport/duplex-core/wire';
import type { ChannelObserver } from '../../monitoring/channel.js';
import type { Session } from '../../session/identity.js';

import type { FrameLifetime } from '../../output/exchange/contracts/lifetime.js';
import type { RouteContext } from '../../router/context.js';
import type { StreamWriteState } from '../../streams/output/sink.js';
import type { FlowSettings } from '../validation.js';
import type { IncomingFlow } from './flow.js';

export interface RequestRouter {
  route(typeId: number, message: AnyMessage, context: RouteContext): unknown;
}

interface ResponseOutput {
  writeResponseSegment(
    session: Session,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown,
    writeState: StreamWriteState | undefined
  ): void;
  writeResponseItems(
    session: Session,
    exchangeId: number,
    type: IMessage,
    maxCount: number,
    writeState: StreamWriteState,
    peekItem: () => { hasItem: boolean; value: unknown },
    validateItem: (offset: number) => void,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } | undefined;
  writeRejection(session: Session, exchangeId: number, code: ErrorCode, violation?: Violation): void;
  writeMessageCredit(session: Session, exchangeId: number, count: number, lifetime: FrameLifetime): void;
  discardDeferredCredit(kind: FrameKind.MessageCredit, exchangeId: number): void;
}

interface ResponseCapacity {
  prepareResponseWrite(): boolean;
  requestCapacity(): void;
  tryAcquireBuildSlot(): boolean;
  releaseBuildSlot(): void;
  requestBuildSlot(): void;
}

/** What a channel offers to the requests it receives. */
export interface IncomingHost {
  readonly settings: FlowSettings;
  readonly sessions: { isActive(session: Session): boolean };
  readonly deadlines: { getTime(): number; scheduleDeadline(at: number): void };
  readonly router: RequestRouter;
  readonly inputBudget: { releaseInput(): void };
  readonly activity: { canHandle(): boolean; handleBusy(flow: IncomingFlow): void; remove(flow: IncomingFlow): void };
  readonly dispatch: { resumeDispatch(): void };
  readonly responses: ResponseOutput;
  readonly capacity: ResponseCapacity;
  readonly metrics?: ChannelObserver;
}
