import { ConnectionStateKind } from '@typeport/duplex-channel';
import type { ErrorCode } from '@typeport/duplex-core';
import type { VersionRefusal } from '../failure/refusal.js';

export interface ConnectionFailure<Refusal = unknown> {
  readonly kind: ConnectionStateKind.Failure;
  readonly reason: ErrorCode;
  readonly refusal: Refusal;
  readonly versionRefusal?: VersionRefusal;
}

export class HandshakeFailure {
  static create(reason: ErrorCode): ConnectionFailure {
    return { kind: ConnectionStateKind.Failure, reason, refusal: undefined };
  }
}
