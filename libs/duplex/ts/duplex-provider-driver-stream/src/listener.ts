import { once } from 'node:events';
import { createServer, type AddressInfo, type Socket } from 'node:net';

import type { Transport } from '@typeport/duplex-transport';
import { StreamDriver, type StreamAttachment } from '@typeport/duplex-transport-stream';

import type { ConnectionScope, ListenOptions } from './options.js';

export class StreamListener {
  readonly #server = createServer({ pauseOnConnect: true, allowHalfOpen: true }, (socket) => this.#accept(socket));
  readonly #connections = new Set<() => void>();
  readonly #options: ListenOptions;
  readonly #attachments: readonly StreamAttachment[];
  #disposed = false;

  private constructor(options: ListenOptions, attachments: readonly StreamAttachment[]) {
    this.#options = options;
    this.#attachments = attachments;
    this.#server.maxConnections = options.maxConnections;
  }

  static async listen(options: ListenOptions, attachments: readonly StreamAttachment[]): Promise<StreamListener> {
    const { host, port, backlog, maxConnections, idleTimeoutMs, configure, onError, transport, signal } = options;

    signal?.throwIfAborted();
    if (typeof host !== 'string' || !host.trim()) throw new TypeError('Expected a TCP host');
    if (!Number.isInteger(port) || port < 0 || port > 65535) throw new RangeError('Invalid TCP port');
    if (!Number.isInteger(backlog) || backlog < 1 || backlog > 0x7fff_ffff) throw new RangeError('Invalid backlog');
    if (!Number.isSafeInteger(maxConnections) || maxConnections < 1) throw new RangeError('Invalid connection limit');
    if (!Number.isInteger(idleTimeoutMs) || idleTimeoutMs < 0 || idleTimeoutMs > 0x7fff_ffff)
      throw new RangeError('Invalid idle timeout');
    if (typeof configure !== 'function' || typeof onError !== 'function')
      throw new TypeError('Expected listener callbacks');

    const listener = new StreamListener(
      { host, port, backlog, maxConnections, idleTimeoutMs, configure, onError, transport: { ...transport } },
      attachments
    );
    const server = listener.#server;

    try {
      signal?.throwIfAborted();
      server.listen({ host, port, backlog });
      await once(server, 'listening', { signal });
      signal?.throwIfAborted();
      server.on('error', listener.#reportError);

      return listener;
    } catch (error) {
      // A pending host lookup can fail after cancellation has removed the once listener.
      server.on('error', listener.#reportError);
      listener.dispose();
      throw error;
    }
  }

  get address(): AddressInfo | null {
    const address = this.#server.address();

    return typeof address === 'string' ? null : address;
  }

  readonly #reportError = (error: unknown): void => {
    try {
      void Promise.resolve(this.#options.onError(error)).catch(() => {});
    } catch {
      // A failing diagnostic callback must not escape a Node event or replace its cause.
    }
  };

  #release(dispose: () => void): void {
    try {
      void Promise.resolve(dispose()).catch(this.#reportError);
    } catch (error) {
      this.#reportError(error);
    }
  }

  #accept(socket: Socket): void {
    const { maxConnections, configure, idleTimeoutMs, transport } = this.#options;

    if (this.#disposed || this.#connections.size >= maxConnections) {
      this.#release(() => socket.destroy());

      return;
    }

    let owner: ReturnType<typeof Transport.prepare> | undefined;
    let scope: ConnectionScope | undefined;
    const expire = (): void => {
      this.#release(() => socket.destroy());
    };

    const stop = (): void => {
      if (!this.#connections.delete(stop)) return;
      socket.off('close', stop);
      socket.off('timeout', expire);
      this.#release(() => owner?.dispose());
      this.#release(() => scope?.dispose());
      this.#release(() => socket.destroy());
    };

    this.#connections.add(stop);
    try {
      socket.setTimeout(idleTimeoutMs, expire);
      owner = StreamDriver.createFromTcp(socket, this.#attachments, true).prepare(transport);
      if (this.#disposed) return this.#release(() => owner?.dispose());

      const handles = configure(owner.transport);

      if (handles && typeof Reflect.get(handles, 'then') === 'function') {
        // The TypeError already reports a rejected asynchronous function, but its scope can still arrive.
        void Promise.resolve(handles as Partial<ConnectionScope> | undefined)
          .then(
            (late) => late?.dispose?.(),
            () => {}
          )
          .catch(this.#reportError);
        throw new TypeError('Expected synchronous listener configuration');
      }

      if (typeof handles?.dispose !== 'function') throw new TypeError('Expected a synchronous connection scope');
      if (this.#disposed) return this.#release(() => handles.dispose());
      scope = handles;
      owner.start();
      // The stream receiver must record a physical disconnect before owner.dispose() runs.
      if (this.#disposed || socket.closed || owner.transport.endReason !== undefined) stop();
      else socket.once('close', stop);
    } catch (error) {
      this.#reportError(error);
      stop();
    }
  }

  dispose(): void {
    if (this.#disposed) return;
    this.#disposed = true;
    this.#release(() => this.#server.close());
    for (const stop of this.#connections) stop();
  }
}
