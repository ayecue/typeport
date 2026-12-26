import type { IncomingMessage } from 'node:http';

import type { WebSocket } from 'ws';
import { Transport } from '@typeport/duplex-transport';
import { isNativeSocket, TransportSettings, WebSocketDriver } from '@typeport/duplex-transport-websocket';

import { webSocketProviderAttachment } from '../attachment.js';
import {
  resolveLimits,
  type ConnectionScope,
  type WebSocketListenerOptions,
  type WebSocketProviderOptions
} from '../options.js';

export class Connection {
  readonly #socket: WebSocket;
  readonly #reportError: (error: unknown) => void;
  #owner: ReturnType<typeof Transport.prepare> | undefined;
  #scope: ConnectionScope | undefined;
  #disposed = false;

  constructor(socket: WebSocket, reportError: (error: unknown) => void) {
    this.#socket = socket;
    this.#reportError = reportError;
  }

  static prepare(
    socket: WebSocket,
    options: WebSocketProviderOptions,
    release?: () => void
  ): ReturnType<typeof Transport.prepare> {
    const transport = TransportSettings.read(options);
    const limits = resolveLimits(options);

    if (socket.readyState !== socket.OPEN || !isNativeSocket(socket)) throw new TypeError('Expected an open ws socket');

    const driver = new WebSocketDriver(socket, [webSocketProviderAttachment], limits, release);

    try {
      return Transport.prepare(driver, transport);
    } catch (error) {
      driver.dispose();
      throw error;
    }
  }

  start(options: WebSocketListenerOptions, request: IncomingMessage, release: () => void): void {
    const owner = Connection.prepare(this.#socket, options, release);

    if (this.#disposed) return owner.dispose();
    this.#owner = owner;

    const scope = options.configure(owner.transport, request);

    if (typeof scope?.dispose !== 'function') {
      this.#disposeLateScope(scope);
      throw new TypeError('configure must synchronously return a disposable scope');
    }

    if (this.#disposed) return this.#disposeScope(scope);
    this.#scope = scope;
    owner.start();
  }

  /** Returns the errors in the order they occurred, so that one failed step can't prevent the next. */
  dispose(): unknown[] {
    if (this.#disposed) return [];
    this.#disposed = true;

    const errors: unknown[] = [];
    const steps = [
      () => this.#owner?.dispose(),
      () => this.#scope && this.#disposeScope(this.#scope),
      () => this.#terminate()
    ];

    for (const step of steps) {
      try {
        step();
      } catch (error) {
        errors.push(error);
      }
    }

    return errors;
  }

  #terminate(): void {
    if (this.#socket.readyState === this.#socket.CLOSED) return;
    this.#socket.terminate();
  }

  /** An async dispose method also satisfies ConnectionScope. */
  #disposeScope(scope: ConnectionScope): void {
    Promise.resolve(scope.dispose() as unknown).catch(this.#reportError);
  }

  /** The TypeError of start already reports a rejected async factory, but its scope can still arrive. */
  #disposeLateScope(scope: unknown): void {
    if (typeof scope !== 'object' || scope === null || !('then' in scope)) return;
    Promise.resolve(scope as PromiseLike<Partial<ConnectionScope> | undefined>)
      .then(
        (late) => late?.dispose?.(),
        () => {}
      )
      .catch(this.#reportError);
  }
}
