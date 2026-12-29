import type { ErrorCode, Role, VersionNumber } from '@typeport/duplex-core';
import type { FailureCategory, HandshakeState } from '@typeport/duplex-transport';

export enum LogLevel {
  Information,
  Warning
}

export enum LogEventKind {
  SessionActivation,
  SessionEnd,
  ChannelClosure,
  ChannelClosureForOverload,
  HandshakeFailure,
  HandshakeRefusal,
  HealthDegradation,
  HealthRecovery,
  TransportEnd,
  TransportError
}

export interface TransportEnd {
  readonly reason: ErrorCode;
  readonly failureCategory: FailureCategory | undefined;
}

export interface LogEvent {
  readonly sequence: number;
  readonly level: LogLevel;
  readonly kind: LogEventKind;
  readonly transport: string | undefined;
  readonly channel: string | undefined;
  readonly role: Role | undefined;
  readonly sessionSequence: number | undefined;
  readonly handshakeState: HandshakeState | undefined;
  readonly reason: ErrorCode | undefined;
  readonly failureCategory: FailureCategory | undefined;
  readonly coreVersion: VersionNumber | undefined;
  readonly protocolVersion: VersionNumber | undefined;
}
