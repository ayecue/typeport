import type { ErrorCode, Role, VersionNumber } from '@typeport/duplex-core';
import type { FailureCategory, OpeningState } from '@typeport/duplex-transport';
import type { LogLevel } from './factory.js';

export type LogEventKind =
  | 'sessionActivated'
  | 'sessionEnded'
  | 'channelClosed'
  | 'channelClosedForOverload'
  | 'openingFailed'
  | 'handshakeRefused'
  | 'healthUnhealthy'
  | 'healthRecovered'
  | 'transportEnded'
  | 'transportError';

export interface EndDetails {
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
  readonly openingState: OpeningState | undefined;
  readonly reason: ErrorCode | undefined;
  readonly failureCategory: FailureCategory | undefined;
  readonly coreVersion: VersionNumber | undefined;
  readonly protocolVersion: VersionNumber | undefined;
}
