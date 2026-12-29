import { createServer, STATUS_CODES, type IncomingMessage, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';

import { WebSocketServer, type WebSocket } from 'ws';
import { TransportSettings } from '@typeport/duplex-transport-websocket';
import { handleError } from '@typeport/handle-error';

import { Connection } from './connection.js';
import { resolveLimits, type WebSocketListenerOptions } from '../options.js';

export class WebSocketListener {
  readonly #options: WebSocketListenerOptions;
  readonly #upgrades: WebSocketServer;
  readonly #connections = new Set<Connection>();
  #server: Server | undefined;
  #disposed = false;

  constructor(options: WebSocketListenerOptions) {
    if (arguments.length > 1) throw new TypeError('Expected the transport options in options.transport');

    const transport = TransportSettings.read(options);
    const { maxPayload, maxPendingBytes } = resolveLimits(options);
    const { path, origin, maxConnections, configure, onError } = options;

    if (typeof path !== 'string' || !path.startsWith('/') || /[?#]/.test(path))
      throw new TypeError('Expected a WebSocket path without query or fragment');
    if (
      typeof origin !== 'string' ||
      (origin !== '*' && (!/^https?:\/\//.test(origin) || new URL(origin).origin !== origin))
    )
      throw new TypeError('Expected an HTTP origin or *');
    if (!Number.isSafeInteger(maxConnections) || maxConnections < 1)
      throw new RangeError('Invalid WebSocket maxConnections');
    if (typeof configure !== 'function' || (onError !== undefined && typeof onError !== 'function'))
      throw new TypeError('Invalid WebSocket listener callback');
    this.#options = Object.freeze({
      maxPayload,
      maxPendingBytes,
      transport,
      path,
      origin,
      maxConnections,
      configure,
      onError
    });
    this.#upgrades = new WebSocketServer({
      noServer: true,
      clientTracking: false,
      maxPayload,
      path,
      perMessageDeflate: false
    });
  }

  async listen(port: number, host: string): Promise<AddressInfo> {
    if (this.#disposed || this.#server) throw new Error('WebSocket listener already bound or disposed');
    if (typeof host !== 'string' || !host || !Number.isInteger(port) || port < 0 || port > 65535)
      throw new TypeError('Expected a host and TCP port');

    const server = createServer((_request, response) => {
      response.writeHead(426, { Connection: 'close', Upgrade: 'websocket' });
      response.end();
    });

    this.#server = server;
    server.on('upgrade', this.handleUpgrade);
    try {
      await new Promise<void>((resolve, reject) => {
        const cancel = () => reject(new Error('WebSocket listener disposed during bind'));

        server.once('close', cancel);
        server.once('error', reject);
        server.listen(port, host, () => {
          server.off('close', cancel);
          server.off('error', reject);
          resolve();
        });
      });
      if (this.#disposed) throw new Error('WebSocket listener disposed during bind');
      server.on('error', this.#reportError);

      return server.address() as AddressInfo;
    } catch (error) {
      server.close();
      this.#server = undefined;
      throw error;
    }
  }

  readonly handleUpgrade = (request: IncomingMessage, socket: Duplex, head: Buffer): void => {
    const { origin, maxConnections } = this.#options;

    if (this.#disposed) return this.#reject(socket, 503);
    if (!this.#upgrades.shouldHandle(request)) return this.#reject(socket, 404);
    if (request.headers['sec-websocket-version'] !== '13') return this.#reject(socket, 400);
    if (request.headers.origin !== undefined && origin !== '*' && request.headers.origin !== origin)
      return this.#reject(socket, 403);
    if (this.#connections.size >= maxConnections) return this.#reject(socket, 503);
    this.#upgrades.handleUpgrade(request, socket, head, (webSocket) => this.#accept(webSocket, request));
  };

  #reject(socket: Duplex, status: number): void {
    socket.once('error', () => socket.destroy());
    socket.end(`HTTP/1.1 ${status} ${STATUS_CODES[status]}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`, () =>
      socket.destroy()
    );
  }

  #accept(socket: WebSocket, request: IncomingMessage): void {
    const connection = new Connection(socket, this.#reportError);

    this.#connections.add(connection);
    try {
      connection.start(this.#options, request, () => this.#release(connection));
    } catch (error) {
      this.#connections.delete(connection);
      this.#reportErrors([error, ...connection.dispose()]);
    }
  }

  #release(connection: Connection): void {
    this.#connections.delete(connection);
    this.#reportErrors(connection.dispose());
  }

  #reportErrors(errors: readonly unknown[]): void {
    for (const error of errors) this.#reportError(error);
  }

  /** Runs in event callbacks and promise reactions, where an error of the callback would be uncaught. */
  readonly #reportError = (error: unknown): void => {
    const { onError } = this.#options;

    if (!onError) return handleError(error, this);
    try {
      Promise.resolve(onError(error) as unknown).catch((failure) => handleError(failure, this));
    } catch (failure) {
      handleError(failure, this);
    }
  };

  dispose(): void {
    if (this.#disposed) return;
    this.#disposed = true;
    this.#server?.close();
    this.#server?.closeAllConnections();
    this.#upgrades.close();

    const connections = [...this.#connections];

    this.#connections.clear();
    this.#reportErrors(connections.flatMap((connection) => connection.dispose()));
  }
}
