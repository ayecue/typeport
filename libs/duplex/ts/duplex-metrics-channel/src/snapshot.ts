import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { Health } from '@typeport/duplex-channel';
import type { OpeningState } from '@typeport/duplex-transport';

export type SampleState = 'live' | 'ending' | 'ended' | 'detached';

export interface ChannelMetrics {
  readonly channel: string;
  readonly role: Role;
  readonly state: SampleState;
  readonly gaugesAtTeardownStart: boolean;
  readonly closeReason: ErrorCode | undefined;
  readonly sessionSequence: number;
  readonly isSaturated: boolean;
  readonly sessionsStarted: number;
  readonly sessionsEnded: number;
  readonly overloadReturns: number;
  readonly overloadCloses: number;
  readonly invalidNotifications: number;
  readonly openingState: OpeningState | undefined;
  readonly health: Health | undefined;
  readonly preconnectionMessages: number | undefined;
  readonly outboundRequests: number | undefined;
  readonly inboundRequests: number | undefined;
  readonly waitingForCredit: number | undefined;
}
