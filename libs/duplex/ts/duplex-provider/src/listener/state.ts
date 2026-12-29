import { HandshakeState } from '@typeport/duplex-transport';
import type { ConnectionInit, PayloadCodec } from '@typeport/duplex-channel';
import { ErrorCode, HandshakeValue, Role, type Protocol } from '@typeport/duplex-core';
import {
  FrameKind,
  HandshakePayload,
  VersionTable,
  type ConnectionRole,
  type HandshakeControl,
  type HandshakeInput,
  type OpenControl,
  type HandshakeScope,
  type SessionDefinition,
  type SessionScope
} from '@typeport/duplex-channel/endpoint';
import { HandshakeAcceptance } from '../connection/acceptance.js';
import { ProviderInit } from '../connection/init.js';
import type { HandshakeCandidate } from '../handshake/candidate.js';
import type { HandshakeHandlerChain } from '../handshake/chain.js';
import { HandshakeDecision, type HandshakeOutcome } from '../handshake/decision.js';
import { Negotiation } from '../handshake/negotiation.js';
import { DeferredOpen } from './deferral.js';
import { RefusalFactory } from './refusal.js';
import { AckReplay } from './replay.js';
import type { MigrationEntry } from '../migration/step.js';
import { MigrationTable } from '../migration/table.js';

export class ProviderListener implements ConnectionRole {
  readonly role = Role.Provider;
  readonly handshakeState = HandshakeState.Idle;
  readonly #hasHandshake: boolean;
  readonly #codec: PayloadCodec;
  readonly #payload: HandshakePayload;
  readonly #negotiation: Negotiation;
  readonly #refusals: RefusalFactory;
  readonly #handshakeHandlers: HandshakeHandlerChain;
  readonly #acceptance: HandshakeAcceptance;
  readonly #replay = new AckReplay();
  readonly #deferredOpen = new DeferredOpen();
  readonly #init = new ProviderInit();

  constructor(
    protocol: Protocol,
    codec: PayloadCodec,
    handshakeHandlers: HandshakeHandlerChain,
    migrations: readonly MigrationEntry[] = []
  ) {
    const { version, versions } = protocol;
    const table = new MigrationTable(protocol, Role.Provider, migrations);

    this.#hasHandshake = protocol.handshake !== undefined;
    this.#codec = codec;
    this.#payload = new HandshakePayload(protocol.handshake, codec);
    this.#negotiation = new Negotiation(new VersionTable(version, versions), table);
    this.#refusals = new RefusalFactory(version, table.getReachableMajors(version.major));
    this.#handshakeHandlers = handshakeHandlers;
    this.#acceptance = new HandshakeAcceptance(this.#payload, this.#codec, this.#refusals);
  }

  get hasPendingOutput(): boolean {
    return this.#acceptance.isBlocked || this.#init.hasPendingOutput;
  }

  createInitialState(): ConnectionInit {
    return this.#init.createInitialState();
  }

  start(scope: HandshakeScope): void {
    if (this.#acceptance.candidate !== undefined) return;
    this.#init.start(scope);
  }

  handleInput(input: HandshakeInput): void {
    if (input.kind !== FrameKind.Open) return;
    this.#handleOpen(input.control, input.scope);
  }

  deferControl(control: HandshakeControl): void {
    this.#deferredOpen.store(control);
  }

  takeDeferredControl(): HandshakeControl | undefined {
    return this.#deferredOpen.take();
  }

  handleHealthCheck(): void {}

  handleSessionEnd(scope: SessionScope, reason: ErrorCode, notifyRemote: boolean): void {
    scope.restart(reason, notifyRemote);
  }

  resumeOutput(): void {
    const scope = this.#init.takePendingScope();

    if (scope !== undefined) return this.start(scope);
    this.#acceptance.resumeOutput();
  }

  handlePhaseExit(session: SessionDefinition | undefined): void {
    this.#init.clear();
    this.#replay.update(session, this.#acceptance.preparedAck);
    this.#acceptance.clear();
    this.#deferredOpen.clear();
  }

  #handleOpen(open: OpenControl, scope: HandshakeScope | SessionScope): void {
    const acceptance = this.#acceptance;

    // A repeated Open ID belongs to an attempt in progress, and each attempt must have a single outcome.
    if (acceptance.candidate?.id === open.id || ProviderListener.#isRefusing(open, scope)) return;

    const versions = this.#negotiation.resolveVersions(open);

    if (versions.refusalReason !== undefined) {
      this.#refuseInvalid(scope, open.id, versions.refusalReason);

      return;
    }

    if (scope.session !== undefined) {
      this.#handleActiveOpen(open, scope);

      return;
    }

    if (acceptance.candidate !== undefined) return;

    const candidate = this.#negotiation.createCandidate(open, versions);
    let value: unknown;

    acceptance.begin(candidate);

    try {
      if (candidate.catalog === undefined) {
        value = this.#payload.decode(HandshakeValue.Open, open.payload);
      } else {
        const olderPayload = new HandshakePayload(candidate.catalog.oldestProtocol.handshake, this.#codec);
        const olderOpen = olderPayload.decode(HandshakeValue.Open, open.payload);

        value = candidate.catalog.migrateOpen(olderOpen);
      }
    } catch {
      if (!acceptance.isCurrent(candidate)) return;
      acceptance.clear();
      this.#refuseInvalid(scope, open.id, ErrorCode.MalformedMessage);

      return;
    }

    if (!acceptance.isCurrent(candidate)) return;
    this.#beginAttempt(open, candidate, value, scope);
  }

  #refuseInvalid(scope: HandshakeScope | SessionScope, id: number, reason: ErrorCode): void {
    this.#init.deferListen(scope);
    scope.postControl(this.#refusals.createRefuse(id, reason));
    if (!this.#init.isWaiting(scope) || scope.pendingControl !== undefined) return;
    this.resumeOutput();
  }

  #handleActiveOpen(open: OpenControl, scope: SessionScope): void {
    if (scope.session.openId !== open.id) {
      scope.postControl(this.#refusals.createRefuse(open.id, ErrorCode.Busy));

      return;
    }

    const ack = this.#replay.findAck(scope.session);

    if (ack === undefined) return;
    scope.postControl(ack);
  }

  #beginAttempt(open: OpenControl, candidate: HandshakeCandidate, value: unknown, scope: HandshakeScope): void {
    const acceptance = this.#acceptance;
    const attempt = scope.beginAttempt(open);

    if (attempt === undefined) {
      acceptance.clear();

      return;
    }

    this.#init.clear();
    acceptance.storeAttempt(attempt);
    if (scope.pendingControl?.kind === FrameKind.Listen) scope.cancelControl();
    if (!acceptance.isCurrent(candidate)) return;
    if (!this.#hasHandshake) {
      acceptance.applyOutcome(candidate, attempt, HandshakeDecision.ACCEPTANCE);

      return;
    }

    const completion = attempt.createCompletion<HandshakeOutcome>((outcome) =>
      acceptance.applyOutcome(candidate, attempt, outcome)
    );

    if (completion === undefined) return;
    HandshakeDecision.complete(this.#handshakeHandlers.routeHandshake(value), completion);
  }

  static #isRefusing(open: OpenControl, { pendingControl }: HandshakeScope | SessionScope): boolean {
    return pendingControl?.kind === FrameKind.Refuse && pendingControl.id === open.id;
  }
}
