import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { ObservationFactory } from './factory.js';

export type FailureCategory = 'read' | 'write' | 'flush' | 'framing' | 'security';

export type OpeningState =
  'opening' | 'listening' | 'pendingDecision' | 'preparedControl' | 'active' | 'failed' | 'ended';

export interface RouteEventSink {
  recordSessionActivated(coreMajor: number, coreMinor: number, protocolMajor: number, protocolMinor: number): void;
  recordSessionEnded(reason: ErrorCode): void;
  recordChannelClosed(reason: ErrorCode, isLocalOverload: boolean): void;
  recordOpeningFailed(openingState: OpeningState, reason: ErrorCode): void;
  recordHandshakeRefused(openingState: OpeningState, reason: ErrorCode): void;
  recordHealthUnhealthy(): void;
  recordHealthRecovered(): void;
}

export interface TransportEventSink {
  createRoute(channel: string, role: Role): RouteEventSink;
  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined): void;
  finishEnd(): void;
}

export type EventLogFactory = ObservationFactory<'events', (owner: object, transport: string) => TransportEventSink>;
