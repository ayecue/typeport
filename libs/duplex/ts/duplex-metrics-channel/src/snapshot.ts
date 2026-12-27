import type { SampleState } from '@typeport/duplex-transport/observation';
import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { Health } from '@typeport/duplex-channel';
import type { HandshakeState } from '@typeport/duplex-transport';

export { SampleState } from '@typeport/duplex-transport/observation';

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
  readonly handshakeState: HandshakeState | undefined;
  readonly health: Health | undefined;
  readonly preconnectionMessages: number | undefined;
  readonly outboundRequests: number | undefined;
  readonly inboundRequests: number | undefined;
  readonly awaitingCredit: number | undefined;
}
