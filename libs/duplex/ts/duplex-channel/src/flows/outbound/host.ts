import type { ErrorCode, IMessage, MessageSegment } from '@typeport/duplex-core';
import type { FrameKind } from '@typeport/duplex-core/wire';
import type { ChannelObserver } from '../../monitoring/channel.js';

import type { FrameLifetime } from '../../output/exchange/contracts/lifetime.js';
import type { StreamWriteState } from '../../streams/output/sink.js';
import type { FlowSettings } from '../validation.js';
import type { OutgoingFlow } from './flow.js';

interface RequestOutput {
  readonly peerCloseReason: ErrorCode | undefined;
  writeMessageSegment(
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown,
    writeState: StreamWriteState
  ): void;
  writeMessageItems(
    exchangeId: number,
    type: IMessage,
    maxCount: number,
    writeState: StreamWriteState,
    peekItem: () => { hasItem: boolean; value: unknown },
    validateItem: (offset: number) => void,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } | undefined;
  writeCancel(exchangeId: number, lifetime: FrameLifetime): boolean;
  writeResponseCredit(exchangeId: number, count: number, lifetime: FrameLifetime): void;
  discardDeferredCredit(kind: FrameKind.ResponseCredit, exchangeId: number): void;
}

/** What a channel offers to the requests it sends. */
export interface OutgoingHost {
  readonly settings: FlowSettings;
  readonly messages: RequestOutput;
  readonly messageQueue: { withdraw(flow: OutgoingFlow): boolean };
  readonly activity: { remove(flow: OutgoingFlow): void };
  /** Returns false if no earlier work is queued, so the flow can settle immediately. */
  readonly dispatch: { deferSettlement(flow: OutgoingFlow): boolean };
  readonly metrics?: ChannelObserver;
}
