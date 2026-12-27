import { HandshakeState } from '@typeport/duplex-transport';
import { Connection } from '../../src/connection/lifecycle.js';
import { ConnectionStateKind, type ConnectionInit, type ControlHost } from '../../src/connection/state.js';
import { BinaryPayloadCodec } from '../../src/index.js';
import { CORE, Role, type ErrorCode } from '@typeport/duplex-core';
import {
  FrameKind,
  type AckControl,
  type ConnectionRole,
  type HandshakeControl,
  type HandshakeInput,
  type OpenControl,
  type HandshakeScope,
  type RefuseControl,
  type SessionDefinition,
  type SessionScope
} from '../../src/endpoint/index.js';

import { createConnectionMocks } from './role-tests.js';

const VERSION = { major: 1, minor: 0 };
const NO_BYTES = new Uint8Array(0);

/** Records the scopes that a connection issues, so that tests can use them after their phase. */
export class RecordingRole implements ConnectionRole {
  readonly handshakeState = HandshakeState.InFlight;
  readonly hasPendingOutput = false;
  readonly handshakeScopes: HandshakeScope[] = [];
  readonly inputs: HandshakeInput[] = [];
  onInput: ((input: HandshakeInput) => void) | undefined;
  #sessionScope: SessionScope | undefined;

  constructor(readonly role: Role) {}

  get sessionScope(): SessionScope {
    if (this.#sessionScope === undefined) throw new Error('expected a session');

    return this.#sessionScope;
  }

  createInitialState(): ConnectionInit {
    return { kind: ConnectionStateKind.Init, id: 0, reason: undefined };
  }

  start(scope: HandshakeScope): void {
    this.handshakeScopes.push(scope);
  }

  handleInput(input: HandshakeInput): void {
    this.inputs.push(input);
    if (input.kind === FrameKind.Open && input.scope.session !== undefined) this.#sessionScope = input.scope;
    this.onInput?.(input);
  }

  deferControl(): void {}

  takeDeferredControl(): HandshakeControl | undefined {
    return undefined;
  }

  handleHealthCheck(): void {}

  handleSessionEnd(scope: SessionScope, reason: ErrorCode, notifyRemote: boolean): void {
    scope.restart(reason, notifyRemote);
  }

  resumeOutput(): void {}

  handlePhaseExit(): void {}
}

export class RoleFixture {
  readonly role: RecordingRole;
  readonly connection: Connection;
  readonly listener: ReturnType<typeof createConnectionMocks>['listener'];
  readonly deferredTasks: (() => void)[] = [];

  constructor(role: Role, controls: Partial<ControlHost> = {}) {
    const mocks = createConnectionMocks();

    this.role = new RecordingRole(role);
    this.listener = mocks.listener;
    this.connection = new Connection(this.role, BinaryPayloadCodec.INSTANCE, undefined, mocks.listener, {
      ...mocks.controls,
      defer: (task) => void this.deferredTasks.push(task),
      ...controls
    });
    this.connection.start();
  }

  get handshakeScope(): HandshakeScope {
    return this.role.handshakeScopes.at(-1)!;
  }

  runDeferred(): void {
    for (const task of this.deferredTasks.splice(0)) task();
  }

  static createOpen(id: number): OpenControl {
    return { kind: FrameKind.Open, id, core: CORE, protocol: VERSION, fingerprint: 1, payload: NO_BYTES };
  }

  static createAck(id: number, connection: number): AckControl {
    return {
      kind: FrameKind.Ack,
      id,
      connection,
      core: CORE,
      protocol: VERSION,
      fingerprint: 1,
      deprecation: null,
      payload: NO_BYTES
    };
  }

  static createRefuse(id: number, reason: ErrorCode): RefuseControl {
    return { kind: FrameKind.Refuse, id, reason, core: CORE, protocol: VERSION, majors: [1], payload: NO_BYTES };
  }

  static createSession(openId: number): SessionDefinition {
    return { openId, core: CORE, protocol: VERSION, ack: undefined, deprecation: undefined };
  }
}
