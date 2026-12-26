import type { ErrorCode, VersionNumber } from '@typeport/duplex-core';
import type { ConnectionClosure, Deprecation } from '../../connection/state.js';
import type { MessageCatalog } from '../../session/catalog.js';

import type { AckControl, HandshakeControl, OpenControl, RefuseControl } from './control.js';

/** What a role negotiated for a session. The object also identifies the session, unlike its reusable numeric IDs. */
export interface SessionDefinition {
  readonly openId: number;
  readonly core: VersionNumber;
  readonly protocol: VersionNumber;
  readonly ack: unknown;
  readonly deprecation: Deprecation | undefined;
  /** Absent if both peers use the native major. */
  readonly catalog?: MessageCatalog;
}

/** Every operation of a scope returns false once its phase ended. */
export interface OpeningScope {
  readonly session: undefined;
  readonly isCurrent: boolean;
  readonly pendingControl: HandshakeControl | undefined;
  postControl(control: HandshakeControl): boolean;
  cancelControl(): boolean;
  /** Returns undefined if another attempt is active. */
  beginAttempt(open: OpenControl): AttemptScope | undefined;
  close(state: ConnectionClosure): boolean;
}

export interface SessionScope {
  readonly session: SessionDefinition;
  readonly isCurrent: boolean;
  readonly pendingControl: HandshakeControl | undefined;
  postControl(control: HandshakeControl): boolean;
  close(reason: ErrorCode, notifyRemote: boolean): boolean;
  /** Ends the session and enters the role's initial state again. */
  restart(reason: ErrorCode, notifyRemote: boolean): boolean;
}

/** Permits a single transition while the Ack that carried it is handled. */
export interface AckScope {
  readonly isCurrent: boolean;
  install(session: SessionDefinition): boolean;
  close(state: ConnectionClosure): boolean;
}

export interface AttemptCompletion<T> {
  readonly isCurrent: boolean;
  complete(outcome: T): void;
}

export interface AttemptScope {
  readonly isCurrent: boolean;
  readonly hasCapacity: boolean;
  requestCapacity(): void;
  createRandomBytes(): Uint8Array;
  createCompletion<T>(onComplete: (outcome: T) => void): AttemptCompletion<T> | undefined;
  /** Returns false without capacity, which leaves the attempt current, or once the attempt ended. */
  tryInstall(ack: AckControl, session: SessionDefinition): boolean;
  finish(refuse: RefuseControl): boolean;
}
