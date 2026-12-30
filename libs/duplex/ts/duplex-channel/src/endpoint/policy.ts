import { FrameKind } from '@typeport/duplex-core/wire';
import { type ErrorCode, Role } from '@typeport/duplex-core';
import type { ConnectionClosure, ConnectionInit } from '../connection/state.js';
import type { HandshakeState } from '@typeport/duplex-transport';
import type { HandshakeControl, HandshakeInput } from './transition/control.js';
import type { HandshakeScope, SessionDefinition, SessionScope } from './transition/scope.js';

export interface ConnectionRole {
  readonly role: Role;
  readonly handshakeState: HandshakeState;
  readonly hasPendingOutput: boolean;
  createInitialState(): ConnectionInit;
  start(scope: HandshakeScope): void;
  handleInput(input: HandshakeInput): void;
  /** Stores a control that arrived after a Close whose earlier work is still queued. */
  deferControl(control: HandshakeControl): void;
  takeDeferredControl(): HandshakeControl | undefined;
  handleHealthCheck(scope: HandshakeScope): void;
  createCoreMismatchClosure?(peerCore: number): ConnectionClosure | undefined;
  handleSessionEnd(scope: SessionScope, reason: ErrorCode, notifyRemote: boolean): void;
  resumeOutput(): void;
  /** Runs before the next phase is current. The session is present if that phase is active. */
  handlePhaseExit(session: SessionDefinition | undefined): void;
}

const ALL_RECEIVABLE_FRAMES: Readonly<Record<Role, readonly FrameKind[]>> = {
  [Role.Client]: [FrameKind.Listen, FrameKind.Ack, FrameKind.Refuse],
  [Role.Provider]: [FrameKind.Open]
};
const POSTABLE_FRAMES_DURING_HANDSHAKE: Readonly<Record<Role, readonly FrameKind[]>> = {
  [Role.Client]: [FrameKind.Open],
  [Role.Provider]: [FrameKind.Listen, FrameKind.Refuse]
};
const POSTABLE_FRAMES_WHILE_ACTIVE: Readonly<Record<Role, readonly FrameKind[]>> = {
  [Role.Client]: [],
  [Role.Provider]: [FrameKind.Ack, FrameKind.Refuse]
};

/** The handshake controls each role exchanges, checked at runtime since plain JavaScript can bypass the types. */
export class HandshakePolicy {
  static canReceive(role: Role, kind: FrameKind): boolean {
    return ALL_RECEIVABLE_FRAMES[role].includes(kind);
  }

  static canPost(role: Role, kind: FrameKind, isActive: boolean): boolean {
    return (isActive ? POSTABLE_FRAMES_WHILE_ACTIVE : POSTABLE_FRAMES_DURING_HANDSHAKE)[role].includes(kind);
  }
}
