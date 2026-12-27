import type { ErrorCode, Role } from '@typeport/duplex-core';
import type { ObservationFactory } from './factory.js';

export enum FailureCategory {
  Read,
  Write,
  Flush,
  Framing,
  Security
}

export enum HandshakeState {
  Idle,
  InFlight,
  Validating,
  Processing,
  Success
}

export interface RouteEventSink {
  recordSessionActivation(coreMajor: number, coreMinor: number, protocolMajor: number, protocolMinor: number): void;
  recordSessionEnd(reason: ErrorCode): void;
  recordChannelClosure(reason: ErrorCode, isLocalOverload: boolean): void;
  recordHandshakeFailure(handshakeState: HandshakeState, reason: ErrorCode): void;
  recordHandshakeRefusal(handshakeState: HandshakeState, reason: ErrorCode): void;
  recordHealthDegradation(): void;
  recordHealthRecovery(): void;
}

export interface TransportEventSink {
  createRoute(channel: string, role: Role): RouteEventSink;
  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined): void;
  finishEnd(): void;
}

export type EventLogFactory = ObservationFactory<'events', (owner: object, transport: string) => TransportEventSink>;
