import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';

import type { HttpOptions } from '../options.js';
import { HttpHandler } from './handler.js';

export interface ListenAddress {
  /** Defaults to `127.0.0.1`. */
  readonly host?: string;
  /** Defaults to an unused port. */
  readonly port?: number;
}

/** Serves transports over HTTP/1.1. Terminate HTTPS at a proxy, or use `HttpHandler` with an HTTPS server. */
export class HttpServer {
  readonly #server: Server;
  readonly #handler: HttpHandler;
  #closePromise: Promise<void> | undefined;

  private constructor(server: Server, handler: HttpHandler) {
    this.#server = server;
    this.#handler = handler;
  }

  static async listen(options: HttpOptions, { host = '127.0.0.1', port = 0 }: ListenAddress = {}): Promise<HttpServer> {
    const handler = new HttpHandler(options);
    const server = createServer(handler.handle);

    // A connection that closes as the client reuses it fails a POST, which the client can't repeat.
    server.keepAliveTimeout = 0;
    await new Promise<void>((resolve, reject) => {
      server.once('error', reject);
      server.listen(port, host, () => {
        server.off('error', reject);
        resolve();
      });
    });

    return new HttpServer(server, handler);
  }

  get address(): AddressInfo {
    return this.#server.address() as AddressInfo;
  }

  /** The number of open transports. */
  get size(): number {
    return this.#handler.size;
  }

  /** Disconnects every transport and connection. */
  close(): Promise<void> {
    this.#closePromise ??= new Promise((resolve) => {
      this.#server.close(() => resolve());
      this.#handler.close();
      this.#server.closeAllConnections();
    });

    return this.#closePromise;
  }
}
