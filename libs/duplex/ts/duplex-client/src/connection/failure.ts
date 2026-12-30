import { ConnectionStateKind } from '@typeport/duplex-channel';
import { ErrorCode } from '@typeport/duplex-core';
import { VersionClassifier } from '../failure/classifier.js';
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

  static createCoreMismatch(peerCore: number): ConnectionFailure | undefined {
    const versionRefusal = VersionClassifier.classifyCore(peerCore);

    return versionRefusal && { ...HandshakeFailure.create(ErrorCode.VersionMismatch), versionRefusal };
  }
}
