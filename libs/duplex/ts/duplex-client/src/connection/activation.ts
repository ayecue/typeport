import { ConnectionStateKind } from '@typeport/duplex-channel';
import type {
  AckControl,
  AckScope,
  HandshakePayload,
  HandshakeScope,
  RefuseControl,
  VersionTable
} from '@typeport/duplex-channel/endpoint';
import { ErrorCode, HandshakeValue } from '@typeport/duplex-core';
import { AckVerifier } from '../handshake/verification.js';
import { VersionClassifier } from '../failure/classifier.js';
import { HandshakeFailure, type ConnectionFailure } from './failure.js';

export class ClientActivation {
  readonly #flavour: VersionTable;
  readonly #payload: HandshakePayload;
  readonly #hasHandshake: boolean;

  constructor(flavour: VersionTable, payload: HandshakePayload, hasHandshake: boolean) {
    this.#flavour = flavour;
    this.#payload = payload;
    this.#hasHandshake = hasHandshake;
  }

  handleAck(ack: AckControl, scope: AckScope): void {
    let reason = AckVerifier.isCompatible(ack, this.#flavour) ? undefined : ErrorCode.VersionMismatch;
    let value: unknown;

    if (reason === undefined && this.#hasHandshake) {
      try {
        value = this.#payload.decode(HandshakeValue.Ack, ack.payload);
      } catch {
        reason = ErrorCode.MalformedMessage;
      }

      if (!scope.isCurrent) return;
    }

    if (reason !== undefined) {
      scope.close(HandshakeFailure.create(reason));

      return;
    }

    const deprecation =
      ack.deprecation === null ? undefined : { version: this.#flavour.version, note: ack.deprecation };

    scope.install({ openId: ack.id, core: ack.core, protocol: ack.protocol, ack: value, deprecation });
  }

  handleRefuse(refuse: RefuseControl, scope: HandshakeScope): void {
    let refusal: unknown;

    if (refuse.reason === ErrorCode.Denial && this.#hasHandshake) {
      try {
        refusal = this.#payload.decode(HandshakeValue.Refusal, refuse.payload);
      } catch {
        refusal = undefined;
      }

      if (!scope.isCurrent) return;
    }

    const failure: ConnectionFailure = {
      kind: ConnectionStateKind.Failure,
      reason: refuse.reason,
      refusal,
      versionRefusal: VersionClassifier.classify(refuse, this.#flavour.version)
    };

    scope.close(failure);
  }
}
