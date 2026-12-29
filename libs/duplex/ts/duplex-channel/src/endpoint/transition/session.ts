import type { ErrorCode } from '@typeport/duplex-core';
import type { HandshakeControl, SessionDefinition, SessionScope as ISessionScope } from '../index.js';

export interface SessionAccess {
  readonly pendingControl: HandshakeControl | undefined;
  postControl(control: HandshakeControl): boolean;
  closeSession(reason: ErrorCode, notifyRemote: boolean): void;
  restartSession(reason: ErrorCode, notifyRemote: boolean): void;
}

export class SessionScope implements ISessionScope {
  readonly session: SessionDefinition;
  #access: SessionAccess | undefined;

  constructor(access: SessionAccess, session: SessionDefinition) {
    this.#access = access;
    this.session = session;
  }

  get isCurrent(): boolean {
    return this.#access !== undefined;
  }

  get pendingControl(): HandshakeControl | undefined {
    return this.#access?.pendingControl;
  }

  postControl(control: HandshakeControl): boolean {
    return this.#access?.postControl(control) ?? false;
  }

  close(reason: ErrorCode, notifyRemote: boolean): boolean {
    const access = this.#access;

    if (access === undefined) return false;
    access.closeSession(reason, notifyRemote);

    return true;
  }

  restart(reason: ErrorCode, notifyRemote: boolean): boolean {
    const access = this.#access;

    if (access === undefined) return false;
    access.restartSession(reason, notifyRemote);

    return true;
  }

  revoke(): void {
    this.#access = undefined;
  }
}
