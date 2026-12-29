import type { ServerResponse } from 'node:http';

import { TRANSPORT_HEADER } from '@typeport/duplex-transport-http';

import type { HttpSettings } from '../options.js';
import { Status } from './status.js';

const ALLOWED_METHODS = 'GET, POST, OPTIONS';
const ALLOWED_HEADERS = 'duplex-transport, duplex-received, content-type';

/** Writes one response with the CORS and cache headers of the provider. */
export class Reply {
  readonly #settings: HttpSettings;
  readonly #response: ServerResponse;
  readonly #closeController = new AbortController();

  constructor(settings: HttpSettings, response: ServerResponse) {
    this.#settings = settings;
    this.#response = response;
    // A response without a listener would throw write errors of a closed connection.
    response.on('error', () => this.#closeController.abort());
    response.once('close', () => this.#closeController.abort());
    if (!response.destroyed) return;
    this.#closeController.abort();
  }

  /** Aborts once the connection closes or the response is complete. */
  get closeSignal(): AbortSignal {
    return this.#closeController.signal;
  }

  get wasDelivered(): boolean {
    return this.#response.writableFinished;
  }

  sendPreflight(): void {
    const { allowOrigin, preflightMaxAge } = this.#settings;

    if (allowOrigin !== undefined) {
      this.#response.setHeader('access-control-allow-headers', ALLOWED_HEADERS);
      this.#response.setHeader('access-control-allow-methods', ALLOWED_METHODS);
      if (preflightMaxAge !== null) this.#response.setHeader('access-control-max-age', preflightMaxAge);
    }

    this.sendStatus(Status.NoContent);
  }

  sendStatus(status: Status, transportId?: string): void {
    if (status !== Status.NoContent) this.#response.setHeader('content-length', 0);
    this.#writeHead(status, transportId);
    this.#response.end();
  }

  sendRecords(records: Uint8Array, contentType: string, transportId?: string): void {
    this.#response.setHeader('content-type', contentType);
    this.#response.setHeader('content-length', records.byteLength);
    this.#writeHead(Status.Ok, transportId);
    this.#response.end(records);
  }

  startStream(contentType: string, cacheControl: string): void {
    this.#response.setHeader('content-type', contentType);
    this.#response.setHeader('cache-control', cacheControl);
    this.#writeHead(Status.Ok);
    this.#response.flushHeaders();
  }

  /** Resolves once the connection can take more. */
  async write(chunk: Uint8Array | string, cancellation: AbortSignal): Promise<void> {
    if (cancellation.aborted || this.#response.write(chunk)) return;
    await new Promise<void>((resolve) => {
      const resume = (): void => {
        this.#response.off('drain', resume);
        cancellation.removeEventListener('abort', resume);
        resolve();
      };

      this.#response.once('drain', resume);
      cancellation.addEventListener('abort', resume, { once: true });
    });
  }

  end(): void {
    this.#response.end();
  }

  #writeHead(status: Status, transportId?: string): void {
    const response = this.#response;
    const { allowOrigin } = this.#settings;

    if (!response.hasHeader('cache-control')) response.setHeader('cache-control', 'no-store, no-transform');
    if (transportId !== undefined) response.setHeader(TRANSPORT_HEADER, transportId);
    if (allowOrigin !== undefined) {
      response.setHeader('access-control-allow-origin', allowOrigin);
      if (transportId !== undefined) response.setHeader('access-control-expose-headers', TRANSPORT_HEADER);
    }

    response.writeHead(status);
  }
}
