import type * as Endpoint from '../../index.js';
import type { AttemptScope, HandshakeControl, OpenControl } from '../../index.js';
import type { ConnectionClosure } from '../../../connection/state.js';

export interface HandshakeAccess {
  readonly pendingControl: HandshakeControl | undefined;
  postControl(control: HandshakeControl): boolean;
  cancelControl(): void;
  beginAttempt(open: OpenControl): AttemptScope | undefined;
  closeHandshake(state: ConnectionClosure): void;
}

export class HandshakeScope implements Endpoint.HandshakeScope {
  readonly session = undefined;
  #access: HandshakeAccess | undefined;

  constructor(access: HandshakeAccess) {
    this.#access = access;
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

  cancelControl(): boolean {
    const access = this.#access;

    if (access === undefined) return false;
    access.cancelControl();

    return true;
  }

  beginAttempt(open: OpenControl): AttemptScope | undefined {
    return this.#access?.beginAttempt(open);
  }

  close(state: ConnectionClosure): boolean {
    const access = this.#access;

    if (access === undefined) return false;
    access.closeHandshake(state);

    return true;
  }

  revoke(): void {
    this.#access = undefined;
  }
}
