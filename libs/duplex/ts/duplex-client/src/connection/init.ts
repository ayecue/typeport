import { ConnectionStateKind, type ConnectionInit } from '@typeport/duplex-channel';
import type { OpeningScope } from '@typeport/duplex-channel/endpoint';
import { ErrorCode } from '@typeport/duplex-core';
import type { OpenRequest } from '../handshake/request.js';
import { OpenRetry } from '../handshake/retry.js';
import { OpenFailure } from './failure.js';

export class ClientInit {
  readonly #request: OpenRequest;
  readonly #retry: OpenRetry;
  #hasOpened = false;

  constructor(request: OpenRequest, closeThreshold: number | undefined) {
    this.#request = request;
    this.#retry = new OpenRetry(closeThreshold);
  }

  get id(): number {
    return this.#request.id;
  }

  createInitialState(): ConnectionInit {
    return { kind: ConnectionStateKind.Init, id: this.#request.id, reason: undefined };
  }

  start(scope: OpeningScope): void {
    if (this.#hasOpened) return;
    this.#retry.reset();
    this.postOpen(scope);
  }

  postOpen(scope: OpeningScope): void {
    this.#hasOpened = true;
    scope.postControl(this.#request.control);
  }

  handleHealthCheck(scope: OpeningScope): void {
    if (!this.#retry.isEnabled) return;
    if (this.#retry.recordCheck()) this.postOpen(scope);
    else scope.close(OpenFailure.create(ErrorCode.Timeout));
  }
}
