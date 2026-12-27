import type { ErrorCode, VersionNumber } from '@typeport/duplex-core';
import type { Control } from '@typeport/duplex-transport/endpoint';
import type { HandshakeState } from '@typeport/duplex-transport';

import type { HandshakeControl } from '../endpoint/transition/control.js';
import type { Session } from '../session/identity.js';
import type { Health } from '../session/health.js';

export enum ConnectionStateKind {
  Init,
  Active,
  Failure,
  End
}

export interface Deprecation {
  readonly version: VersionNumber;
  readonly note: string;
}

export interface ConnectionInit {
  readonly kind: ConnectionStateKind.Init;
  readonly id: number;
  readonly reason: undefined;
}

export interface ConnectionActive<Ack = unknown> {
  readonly kind: ConnectionStateKind.Active;
  readonly id: number;
  readonly openId: number;
  readonly version: VersionNumber;
  readonly ack: Ack;
  readonly deprecation: Deprecation | undefined;
  readonly reason: undefined;
}

export interface ConnectionEnd {
  readonly kind: ConnectionStateKind.End;
  readonly reason: ErrorCode;
}

/** The last state of a connection. Each role adds its own details. */
export interface ConnectionClosure {
  readonly kind: ConnectionStateKind.Failure | ConnectionStateKind.End;
  readonly reason: ErrorCode;
}

export type ConnectionState = ConnectionInit | ConnectionActive | ConnectionClosure;

export interface ConnectionListener {
  readonly transportEndReason?: ErrorCode;
  handleControlOut(control: Control, connection: number | undefined): void;
  handleConnect(): void;
  handleEnd(connection: number | undefined, reason: ErrorCode): void;
  handleClose(reason: ErrorCode): void;
  handleEndBegin(reason: ErrorCode): void;
  handleEndFinish(): void;
  getHandshakeState(): HandshakeState;
  handleEnter(state: ConnectionState): void;
  handleHealth(health: Health): void;
}

/** A change of phase that a control announces. */
export interface ControlTransition {
  isCurrent(): boolean;
  apply(): void;
}

export interface ControlHost {
  readonly hasCapacity: boolean;
  readonly pendingHandshake: HandshakeControl | undefined;
  requestCapacity(): void;
  createRandomBytes(): Uint8Array;
  cancelHandshake(): void;
  /** Schedules a continuation on the owner of the channel. */
  defer(task: () => void): void;
  /**
   * Applies the transition once the control is committed, and before the driver can receive the control and reply to it.
   * Returns false without capacity, or if the capacity check ended what the transition replaces.
   */
  tryCommitControl(
    control: Control,
    connection: number | undefined,
    transition: ControlTransition,
    minor?: number
  ): boolean;
}

export interface ActiveRoute {
  readonly connection: number;
  readonly session: Session;
}
