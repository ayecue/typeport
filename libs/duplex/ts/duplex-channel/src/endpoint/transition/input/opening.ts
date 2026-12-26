import type { AttemptScope, HandshakeControl, OpenControl, OpeningScope as IOpeningScope } from '../../index.js';
import type { ConnectionClosure } from '../../../connection/state.js';

export interface OpeningAccess {
  readonly pendingControl: HandshakeControl | undefined;
  postControl(control: HandshakeControl): boolean;
  cancelControl(): void;
  beginAttempt(open: OpenControl): AttemptScope | undefined;
  closeOpening(state: ConnectionClosure): void;
}

export class OpeningScope implements IOpeningScope {
  readonly session = undefined;
  #access: OpeningAccess | undefined;

  constructor(access: OpeningAccess) {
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
    access.closeOpening(state);

    return true;
  }

  revoke(): void {
    this.#access = undefined;
  }
}
