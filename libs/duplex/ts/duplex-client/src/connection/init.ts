import { ConnectionStateKind, type ConnectionInit } from '@typeport/duplex-channel';
import type { HandshakeScope } from '@typeport/duplex-channel/endpoint';
import { ErrorCode } from '@typeport/duplex-core';
import type { HandshakeRequest } from '../handshake/request.js';
import { HandshakeRetry } from '../handshake/retry.js';
import { HandshakeFailure } from './failure.js';

export class ClientInit {
  readonly #request: HandshakeRequest;
  readonly #retry: HandshakeRetry;
  #hasStartedHandshake = false;

  constructor(request: HandshakeRequest, closeThreshold: number | undefined) {
    this.#request = request;
    this.#retry = new HandshakeRetry(closeThreshold);
  }

  get id(): number {
    return this.#request.id;
  }

  createInitialState(): ConnectionInit {
    return { kind: ConnectionStateKind.Init, id: this.#request.id, reason: undefined };
  }

  start(scope: HandshakeScope): void {
    if (this.#hasStartedHandshake) return;
    this.#retry.reset();
    this.postOpen(scope);
  }

  postOpen(scope: HandshakeScope): void {
    this.#hasStartedHandshake = true;
    scope.postControl(this.#request.control);
  }

  handleHealthCheck(scope: HandshakeScope): void {
    if (!this.#retry.isEnabled) return;
    if (this.#retry.recordCheck()) this.postOpen(scope);
    else scope.close(HandshakeFailure.create(ErrorCode.Timeout));
  }
}
