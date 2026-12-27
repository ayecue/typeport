import type { Health } from '../session/health.js';
import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { HandshakeState } from '@typeport/duplex-transport';
import type { ObservationFactory } from '@typeport/duplex-transport/observation';

export interface ChannelGauges {
  readonly handshakeState: HandshakeState;
  readonly preconnectionMessages: number;
  readonly outboundRequests: number;
  readonly inboundRequests: number;
  readonly awaitingCredit: number | undefined;
}

export interface ChannelGaugeSource {
  readGauges(includeExchangeScan: boolean): ChannelGauges;
}

export interface ChannelObserver {
  recordSessionStart(): void;
  recordSessionEnd(): void;
  recordHealth(health: Health): void;
  recordOverloadReturn(): void;
  recordOverloadClose(): void;
  recordInvalidNotification(): void;
  beginEnd(reason: ErrorCode, gauges: ChannelGauges): void;
  finishEnd(): void;
}

export type ChannelMetricsFactory = ObservationFactory<
  'channel',
  (owner: object, source: ChannelGaugeSource, channel: string, role: Role) => ChannelObserver
>;
