import type { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { HandshakeState } from '@typeport/duplex-transport';
import type { AckControl, Control, OpenControl, RefuseControl } from '@typeport/duplex-transport/endpoint';
import type { RouteEventSink } from '@typeport/duplex-transport/observation';
import type { ConnectionActive, ConnectionClosure, ConnectionListener, ControlHost } from '../../connection/state.js';
import type { ActiveState } from '../../connection/states/active.js';
import type { InitState } from '../../connection/states/init.js';
import { HandshakePolicy, type ConnectionRole } from '../policy.js';
import type { HandshakeControl } from './control.js';
import { AckScope, type AckAccess } from './input/ack.js';
import { AttemptScope, type AttemptAccess } from './input/attempt.js';
import type { HandshakeAccess } from './input/handshake.js';
import type { SessionDefinition } from './scope.js';
import type { SessionAccess } from './session.js';

export interface TransitionHost {
  readonly role: Role;
  readonly activeState: ConnectionActive | undefined;
  tryCommitSession(ack: AckControl, definition: SessionDefinition, isCurrent: () => boolean): boolean;
  initSession(definition: SessionDefinition, connection: number): void;
  closeHandshake(closure: ConnectionClosure, connection?: number): void;
  closeSession(reason: ErrorCode, notifyRemote: boolean): void;
  restartSession(reason: ErrorCode, notifyRemote: boolean): void;
}

export class HandshakeController implements HandshakeAccess, SessionAccess, AckAccess, AttemptAccess {
  readonly #host: TransitionHost;
  readonly #connectionRole: ConnectionRole;
  readonly #listener: ConnectionListener;
  readonly #controls: ControlHost;
  readonly #log: RouteEventSink | undefined;
  #attempt: AttemptScope | undefined;
  #ackScope: AckScope | undefined;

  constructor(
    host: TransitionHost,
    role: ConnectionRole,
    listener: ConnectionListener,
    controls: ControlHost,
    log?: RouteEventSink
  ) {
    this.#host = host;
    this.#connectionRole = role;
    this.#listener = listener;
    this.#controls = controls;
    this.#log = log;
  }

  getHandshakeState(hasPendingHandshake: boolean): HandshakeState {
    if (this.#attempt?.hasPendingDecision) return HandshakeState.Validating;
    if (this.#attempt !== undefined || hasPendingHandshake) return HandshakeState.Processing;

    return this.#connectionRole.handshakeState;
  }

  get hasCapacity(): boolean {
    return this.#controls.hasCapacity;
  }

  get pendingControl(): HandshakeControl | undefined {
    return this.#controls.pendingHandshake;
  }

  requestCapacity(): void {
    this.#controls.requestCapacity();
  }

  createRandomBytes(): Uint8Array {
    return this.#controls.createRandomBytes();
  }

  defer(task: () => void): void {
    this.#controls.defer(task);
  }

  postControl(control: HandshakeControl): boolean {
    if (!HandshakePolicy.canPost(this.#host.role, control.kind, this.#host.activeState !== undefined)) return false;
    // Only the attempt can refuse its own Open, so that each attempt has a single outcome.
    if (control.kind === FrameKind.Refuse && this.#attempt?.openId === control.id) return false;
    if (control.kind === FrameKind.Ack && !this.#matchesActive(control)) return false;
    this.#listener.handleControlOut(control, undefined);

    return true;
  }

  cancelControl(): void {
    this.#controls.cancelHandshake();
  }

  beginAttempt(open: OpenControl): AttemptScope | undefined {
    if (this.#attempt !== undefined || !HandshakePolicy.canReceive(this.#host.role, open.kind)) return undefined;

    const attempt = new AttemptScope(this, open.id);

    this.#attempt = attempt;

    return attempt;
  }

  finishAttempt(refuse: RefuseControl): void {
    this.#log?.recordHandshakeRefusal(this.#listener.getHandshakeState(), refuse.reason);
    this.#endAttempt();
    this.#listener.handleControlOut(refuse, undefined);
  }

  tryCommitSession(attempt: AttemptScope, ack: AckControl, definition: SessionDefinition): boolean {
    return this.#host.tryCommitSession(ack, definition, () => this.#attempt === attempt);
  }

  isCurrentAck(scope: AckScope): boolean {
    return this.#ackScope === scope;
  }

  initSession(definition: SessionDefinition, connection: number): void {
    this.#host.initSession(definition, connection);
  }

  closeHandshake(closure: ConnectionClosure, connection?: number): void {
    this.#host.closeHandshake(closure, connection);
  }

  closeSession(reason: ErrorCode, notifyRemote: boolean): void {
    this.#host.closeSession(reason, notifyRemote);
  }

  restartSession(reason: ErrorCode, notifyRemote: boolean): void {
    this.#host.restartSession(reason, notifyRemote);
  }

  revoke(): void {
    this.#ackScope = undefined;
    this.#endAttempt();
  }

  #endAttempt(): void {
    this.#attempt?.revoke();
    this.#attempt = undefined;
  }

  #matchesActive(ack: AckControl): boolean {
    const state = this.#host.activeState;

    return state?.id === ack.connection && state.openId === ack.id;
  }

  handleInitControl(phase: InitState, control: Control): void {
    if (!HandshakePolicy.canReceive(this.#host.role, control.kind)) return;

    const { scope } = phase;

    switch (control.kind) {
      case FrameKind.Listen:
        return this.#connectionRole.handleInput({ kind: control.kind, control, scope });
      case FrameKind.Open:
        return this.#connectionRole.handleInput({ kind: control.kind, control, scope });
      case FrameKind.Refuse:
        return this.#connectionRole.handleInput({ kind: control.kind, control, scope });
      case FrameKind.Ack:
        return this.#handleAck(control);
      default:
        return;
    }
  }

  #handleAck(control: AckControl): void {
    const previous = this.#ackScope;
    const scope = new AckScope(this, control.connection);

    this.#ackScope = scope;
    try {
      this.#connectionRole.handleInput({ kind: control.kind, control, scope });
    } finally {
      scope.revoke();
      // A codec can receive an unrelated Ack while decoding the current one.
      // A phase transition clears the scope, so an enclosing Ack stays invalid.
      if (this.#ackScope === scope) this.#ackScope = previous;
    }
  }

  handleActiveControl(phase: ActiveState, control: Control, connection: number | undefined): void {
    const isCurrent = connection === phase.state.id;

    switch (control.kind) {
      case FrameKind.Pong:
        if (isCurrent) phase.health.recordActivity();

        return;
      case FrameKind.Ping:
        if (!isCurrent) return;
        phase.health.recordActivity();
        this.#listener.handleControlOut({ kind: FrameKind.Pong }, connection);

        return;
      case FrameKind.Close:
        if (!isCurrent) return;
        this.#connectionRole.handleSessionEnd(phase.scope, control.reason, false);

        return;
      case FrameKind.Open:
        if (!HandshakePolicy.canReceive(this.#host.role, control.kind)) return;
        this.#connectionRole.handleInput({ kind: control.kind, control, scope: phase.scope });

        return;
      default:
        return;
    }
  }
}
