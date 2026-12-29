import { ErrorCode } from '@typeport/duplex-core';
import type { RelayTarget, RelayRegistration } from '@typeport/duplex-transport/relay';

import type { RelayPort } from './port.js';

export class RelayShutdown {
  readonly #registration: RelayRegistration;
  readonly #port: RelayPort;
  #target: RelayTarget | undefined;
  #reason: ErrorCode | undefined;
  #closed = false;

  constructor(registration: RelayRegistration, port: RelayPort) {
    this.#registration = registration;
    this.#port = port;
  }

  get isClosing(): boolean {
    return this.#closed || this.#reason !== undefined;
  }

  updateTarget(target: RelayTarget | undefined): void {
    this.#target = target;
  }

  request(reason: ErrorCode, forwarding: boolean): void {
    if (this.isClosing) return;
    if (!Number.isInteger(reason) || !Object.hasOwn(ErrorCode, reason)) throw new TypeError('Invalid relay close');
    this.#reason = reason;
    try {
      this.#port.disconnect(reason);
    } finally {
      // The port may release a shared reader immediately. Retain the route until its last write completes.
      if (!forwarding) this.finish();
    }
  }

  finish(): void {
    if (this.#closed || this.#reason === undefined) return;
    this.#closed = true;
    if (!this.#target) this.#registration.detach();
    else this.#target.close(this.#reason);
  }

  disconnect(reason: ErrorCode): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#port.disconnect(reason);
  }
}
