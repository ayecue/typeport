import { ErrorCode, type Role, type HealthCheck } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError, HandshakeState } from '@typeport/duplex-transport';
import type { AckControl, Control } from '@typeport/duplex-transport/endpoint';
import type { ChannelObserver } from '../monitoring/channel.js';
import type { RouteEventSink } from '@typeport/duplex-transport/observation';
import type { PayloadCodec } from '../codec/payload.js';

import type { ConnectionRole, HandshakeControl, SessionDefinition } from '../endpoint/index.js';
import { Session } from '../session/identity.js';
import { Health } from '../session/health.js';
import { HandshakePolicy } from '../endpoint/policy.js';
import { HandshakeController, type TransitionHost } from '../endpoint/transition/handshake.js';
import { HandshakeScope } from '../endpoint/transition/input/handshake.js';
import { SessionScope } from '../endpoint/transition/session.js';
import {
  ConnectionStateKind,
  type ActiveRoute,
  type ConnectionActive,
  type ConnectionClosure,
  type ConnectionEnd,
  type ConnectionListener,
  type ConnectionState,
  type ControlHost,
  type ControlTransition
} from './state.js';
import { ActiveState } from './states/active.js';
import { EndState } from './states/end.js';
import { InitState } from './states/init.js';

type ConnectionPhase = InitState | ActiveState | EndState;

export class Connection implements TransitionHost {
  readonly role: Role;
  readonly #connectionRole: ConnectionRole;
  readonly #codec: PayloadCodec;
  readonly #healthCheck: HealthCheck | undefined;
  readonly #listener: ConnectionListener;
  readonly #controls: ControlHost;
  readonly #metrics: ChannelObserver | undefined;
  readonly #log: RouteEventSink | undefined;
  readonly #handshake: HandshakeController;
  #phase: ConnectionPhase;
  #active: ActiveState | undefined;
  /** How the last session ended, if the connection didn't end with it. */
  #sessionEnd: ConnectionEnd | undefined;
  readonly #unpublishedEnds: ConnectionEnd[] = [];
  readonly #endReasons = new WeakMap<Session, ErrorCode>();
  #reportedHealth = Health.Healthy;

  constructor(
    role: ConnectionRole,
    codec: PayloadCodec,
    healthCheck: HealthCheck | undefined,
    listener: ConnectionListener,
    controls: ControlHost,
    metrics?: ChannelObserver,
    log?: RouteEventSink
  ) {
    this.role = role.role;
    this.#connectionRole = role;
    this.#codec = codec;
    this.#healthCheck = healthCheck;
    this.#listener = listener;
    this.#controls = controls;
    this.#metrics = metrics;
    this.#log = log;
    this.#handshake = new HandshakeController(this, role, listener, controls, log);
    this.#phase = this.#createInitialPhase();
  }

  get state(): ConnectionState {
    return this.#phase.state;
  }

  getHandshakeState(hasPendingHandshake: boolean): HandshakeState {
    const { kind } = this.#phase.state;

    if (kind === ConnectionStateKind.Active) return HandshakeState.Success;
    if (this.#phase instanceof EndState) return HandshakeState.Idle;

    return this.#handshake.getHandshakeState(hasPendingHandshake);
  }

  get activeState(): ConnectionActive | undefined {
    return this.#active?.state;
  }

  get activeId(): number | undefined {
    return this.#active?.route.connection;
  }

  get session(): Session | undefined {
    return this.#active?.route.session;
  }

  get reason(): ErrorCode | undefined {
    return this.state.reason;
  }

  /** An earlier endpoint's close callback can send before this connection receives the transport's end event. */
  get writeFailure(): ErrorCode | undefined {
    return this.reason ?? this.#listener.transportEndReason;
  }

  get hasPendingRoleOutput(): boolean {
    return this.#connectionRole.hasPendingOutput;
  }

  get health(): Health {
    return this.#active?.health.getStatus(this.#healthCheck) ?? Health.Healthy;
  }

  findSession(connection: number): Session | undefined {
    const route = this.#active?.route;

    return route?.connection === connection ? route.session : undefined;
  }

  isCurrent(state: ConnectionState): boolean {
    return this.state === state;
  }

  resumeRoleOutput(): void {
    if (!(this.#phase instanceof InitState)) return;
    this.#connectionRole.resumeOutput();
    this.#reportHealth();
  }

  /** The connection ID alone can't identify a session, since a later one can reuse it. */
  isActive(session: Session): boolean {
    return this.session === session;
  }

  /** A later session or the transport can end before a write observes the end of its own session. */
  createSessionEnd(session?: Session): ChannelError {
    const reason = session === undefined ? undefined : this.#endReasons.get(session);

    return ChannelError.createChannelEnd(
      reason ?? this.writeFailure ?? this.#sessionEnd?.reason ?? ErrorCode.ClosedChannel
    );
  }

  getActiveRoute(): ActiveRoute | undefined {
    const reason = this.writeFailure;

    if (reason !== undefined) throw ChannelError.createChannelEnd(reason);

    return this.#active?.route;
  }

  start(): void {
    const phase = this.#phase;

    // An early session can already have ended and restarted before deferred activation.
    if (!(phase instanceof InitState) || phase.started) return;
    phase.started = true;
    this.#connectionRole.start(phase.scope);
    if (this.#phase !== phase) return;
    this.#listener.handleEnter(phase.state);
  }

  handleControl(control: Control, connection: number | undefined): void {
    const phase = this.#phase;

    if (phase instanceof InitState) this.#handshake.handleInitControl(phase, control);
    else if (phase instanceof ActiveState) this.#handshake.handleActiveControl(phase, control, connection);
    this.#reportHealth();
  }

  deferControl(control: HandshakeControl): void {
    if (this.#active === undefined || !HandshakePolicy.canReceive(this.role, control.kind)) return;
    this.#connectionRole.deferControl(control);
  }

  takeDeferredControl(): HandshakeControl | undefined {
    return this.#connectionRole.takeDeferredControl();
  }

  runHealthCheck(): void {
    if (this.#listener.transportEndReason !== undefined) return;

    const phase = this.#phase;

    if (phase instanceof InitState) this.#connectionRole.handleHealthCheck(phase.scope);
    else if (phase instanceof ActiveState)
      phase.health.runCheck(this.#healthCheck, phase, this.#listener, this.#connectionRole);

    this.#reportHealth();
  }

  close(reason: ErrorCode, notifyRemote = true): void {
    const phase = this.#phase;

    if (phase instanceof InitState) this.#enterEnd(undefined, reason, false);
    else if (phase instanceof ActiveState)
      this.#enterEnd(phase.state.id, reason, notifyRemote && this.#listener.transportEndReason === undefined);
    this.#reportHealth();
  }

  handleTransportEnd(reason: ErrorCode, peerCore: number | undefined): void {
    const closure =
      this.#phase instanceof InitState && reason === ErrorCode.VersionMismatch && peerCore !== undefined
        ? this.#connectionRole.createCoreMismatchClosure?.(peerCore)
        : undefined;

    if (closure === undefined) return this.close(reason, false);
    this.closeHandshake(closure);
    this.#reportHealth();
  }

  recordActivity(): void {
    if (!this.#active?.health.recordActivity()) return;
    this.#reportHealth();
  }

  tryCommitSession(ack: AckControl, definition: SessionDefinition, isCurrent: () => boolean): boolean {
    const active = this.#createActivePhase(definition, ack.connection);
    const transition: ControlTransition = {
      isCurrent,
      apply: () => this.#enter(active)
    };

    if (!this.#controls.tryCommitControl(ack, undefined, transition, definition.core.minor)) return false;
    this.#publishActive(active);

    return true;
  }

  initSession(definition: SessionDefinition, connection: number): void {
    const active = this.#createActivePhase(definition, connection);

    this.#enter(active);
    this.#publishActive(active);
  }

  closeHandshake(closure: ConnectionClosure, connection?: number): void {
    const state = Object.freeze({ ...closure });
    const { reason } = state;

    this.#listener.handleEndBegin(reason);
    try {
      this.#log?.recordHandshakeFailure(this.#listener.getHandshakeState(), reason);
      this.#enter(new EndState(state));
      if (connection !== undefined) this.#listener.handleControlOut({ kind: FrameKind.Close, reason }, connection);
      this.#listener.handleEnd(undefined, reason);
      this.#listener.handleClose(reason);
      this.#listener.handleEnter(state);
    } finally {
      this.#listener.handleEndFinish();
    }
  }

  closeSession(reason: ErrorCode, notifyRemote: boolean): void {
    this.#enterEnd(this.activeId, reason, notifyRemote, notifyRemote);
  }

  restartSession(reason: ErrorCode, notifyRemote: boolean): void {
    const previous = this.#phase;

    if (!(previous instanceof ActiveState)) return;

    const connection = previous.state.id;
    const next = this.#createInitialPhase();
    const isCurrent = (): boolean => this.#phase === previous;
    const endSession = (): void => {
      this.#endReasons.set(previous.route.session, reason);
      this.#enter(next);
      this.#sessionEnd = Connection.#createEnd(reason);
      this.#unpublishedEnds.push(this.#sessionEnd);
      this.#reportedHealth = Health.Healthy;
      this.#metrics?.recordSessionEnd();
      this.#log?.recordSessionEnd(reason);
      this.#listener.handleEnd(connection, reason);
    };

    const hasCommitted =
      notifyRemote &&
      this.#controls.tryCommitControl({ kind: FrameKind.Close, reason }, connection, { isCurrent, apply: endSession });

    // The driver can end the session itself while it reports its capacity.
    if (!hasCommitted && isCurrent()) endSession();

    const endReason = this.#listener.transportEndReason;

    if (endReason !== undefined && this.#phase === next) return this.close(endReason, false);
    this.#publishSessionEnds();
    if (this.#phase !== next) return;
    this.start();
  }

  #createInitialPhase(): InitState {
    return new InitState(
      Object.freeze({ ...this.#connectionRole.createInitialState() }),
      new HandshakeScope(this.#handshake)
    );
  }

  #createActivePhase(definition: SessionDefinition, connection: number): ActiveState {
    const session = new Session(definition.core, definition.protocol, this.#codec, definition.catalog);

    return new ActiveState(connection, session, new SessionScope(this.#handshake, definition));
  }

  static #createEnd(reason: ErrorCode): ConnectionEnd {
    return Object.freeze({ kind: ConnectionStateKind.End, reason });
  }

  #enterEnd(connection: number | undefined, reason: ErrorCode, notifyRemote: boolean, isLocal = true): void {
    this.#listener.handleEndBegin(reason);
    try {
      const isLocalOverload = isLocal && reason === ErrorCode.Overload;

      if (connection !== undefined) this.#metrics?.recordSessionEnd();
      if (isLocalOverload) this.#metrics?.recordOverloadClose();
      this.#log?.recordChannelClosure(reason, isLocalOverload);

      const state = Connection.#createEnd(reason);
      const { session } = this;

      if (session !== undefined) this.#endReasons.set(session, reason);
      this.#enter(new EndState(state));
      if (notifyRemote) this.#listener.handleControlOut({ kind: FrameKind.Close, reason }, connection);
      this.#listener.handleEnd(connection, reason);
      this.#listener.handleClose(reason);
      this.#publishSessionEnds();
      this.#listener.handleEnter(state);
    } finally {
      this.#listener.handleEndFinish();
    }
  }

  #enter(phase: ConnectionPhase): void {
    const previous = this.#phase;

    if (!(previous instanceof EndState)) previous.scope.revoke();
    this.#handshake.revoke();
    this.#connectionRole.handlePhaseExit(phase instanceof ActiveState ? phase.scope.session : undefined);
    this.#phase = phase;
    this.#active = phase instanceof ActiveState ? phase : undefined;
    this.#recordActivation();
  }

  #recordActivation(): void {
    const { session } = this;

    if (session === undefined) return;
    this.#metrics?.recordSessionStart();

    const { core, protocol } = session;

    this.#log?.recordSessionActivation(core.major, core.minor, protocol.major, protocol.minor);
  }

  /** Each step can run user code that ends the session. */
  #publishActive(active: ActiveState): void {
    this.#publishSessionEnds();
    if (this.#phase !== active) return;
    this.#listener.handleConnect();
    if (this.#phase !== active) return;
    this.#listener.handleEnter(active.state);
  }

  /** Teardown can run user code that causes the next transition, which listeners must see after the end. */
  #publishSessionEnds(): void {
    const ends = this.#unpublishedEnds;

    for (let end = ends.shift(); end !== undefined; end = ends.shift()) this.#listener.handleEnter(end);
  }

  #reportHealth(): void {
    const health = this.health;

    if (health === this.#reportedHealth) return;
    this.#reportedHealth = health;
    if (this.activeId === undefined) return;
    this.#metrics?.recordHealth(health);
    if (health === Health.Unhealthy) this.#log?.recordHealthDegradation();
    else this.#log?.recordHealthRecovery();
    this.#listener.handleHealth(health);
  }
}
