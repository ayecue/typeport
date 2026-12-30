import { HandshakeState } from '@typeport/duplex-transport';
import type { ConnectionInit, PayloadCodec } from '@typeport/duplex-channel';
import { type ErrorCode, Role, type Protocol } from '@typeport/duplex-core';
import {
  FrameKind,
  HandshakePayload,
  VersionTable,
  type ConnectionRole,
  type HandshakeInput,
  type HandshakeScope,
  type SessionScope
} from '@typeport/duplex-channel/endpoint';
import { HandshakeRequest } from './handshake/request.js';
import { ClientInit } from './connection/init.js';
import { ClientActivation } from './connection/activation.js';
import { HandshakeFailure, type ConnectionFailure } from './connection/failure.js';

export class ClientRole implements ConnectionRole {
  readonly role = Role.Client;
  readonly handshakeState = HandshakeState.InFlight;
  readonly hasPendingOutput = false;
  readonly #init: ClientInit;
  readonly #activation: ClientActivation;

  constructor(
    protocol: Protocol,
    codec: PayloadCodec,
    random: Uint8Array,
    open: unknown,
    closeThreshold: number | undefined
  ) {
    const flavour = new VersionTable(protocol.version, protocol.versions);
    const hasHandshake = protocol.handshake !== undefined;
    const payload = new HandshakePayload(protocol.handshake, codec);

    this.#init = new ClientInit(new HandshakeRequest(flavour, payload, random, open), closeThreshold);
    this.#activation = new ClientActivation(flavour, payload, hasHandshake);
  }

  createInitialState(): ConnectionInit {
    return this.#init.createInitialState();
  }

  start(scope: HandshakeScope): void {
    this.#init.start(scope);
  }

  handleInput(input: HandshakeInput): void {
    switch (input.kind) {
      case FrameKind.Listen: {
        const { coreMajor } = input.control;
        const failure = coreMajor === undefined ? undefined : this.createCoreMismatchClosure(coreMajor);

        // A provider with a different core major cannot decode the `Open`.
        if (failure === undefined) this.#init.postOpen(input.scope);
        else input.scope.close(failure);

        return;
      }

      case FrameKind.Ack:
        if (input.control.id === this.#init.id) this.#activation.handleAck(input.control, input.scope);

        return;
      case FrameKind.Refuse:
        if (input.control.id === this.#init.id) this.#activation.handleRefuse(input.control, input.scope);

        return;
      default:
        return;
    }
  }

  createCoreMismatchClosure(peerCore: number): ConnectionFailure | undefined {
    return HandshakeFailure.createCoreMismatch(peerCore);
  }

  deferControl(): void {}

  takeDeferredControl(): undefined {
    return undefined;
  }

  handleHealthCheck(scope: HandshakeScope): void {
    this.#init.handleHealthCheck(scope);
  }

  handleSessionEnd(scope: SessionScope, reason: ErrorCode, notifyRemote: boolean): void {
    scope.close(reason, notifyRemote);
  }

  resumeOutput(): void {}

  handlePhaseExit(): void {}
}
