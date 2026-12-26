import {
  BATCHES_CONTENT_TYPE,
  RECEIVED_HEADER,
  RequestHeaders,
  TRANSPORT_HEADER
} from '@typeport/duplex-transport-http';

import type { HttpSettings } from '../options.js';
import { ResponseError } from './failure.js';

const OK = 200;
const NO_CONTENT = 204;

/** Issues the requests of one transport and cancels them together. */
export class RequestClient {
  readonly #settings: HttpSettings;
  readonly #controller = new AbortController();
  #transportId: string | undefined;

  constructor(settings: HttpSettings) {
    this.#settings = settings;
  }

  get isClosed(): boolean {
    return this.#controller.signal.aborted;
  }

  get hasTransport(): boolean {
    return this.#transportId !== undefined;
  }

  close(): void {
    this.#controller.abort();
  }

  post(
    received: bigint,
    body: Uint8Array<ArrayBuffer>,
    read: (body: ReadableStream<Uint8Array> | undefined, response: Response) => Promise<void>
  ): Promise<void> {
    const headers = { ...this.#createHeaders(received), 'content-type': BATCHES_CONTENT_TYPE };

    return this.#send(this.#settings.postUrl, { method: 'POST', headers, body }, (response) => {
      this.#readTransportId(response);

      return read(RequestClient.#getBody(response), response);
    });
  }

  get(
    received: bigint,
    read: (body: ReadableStream<Uint8Array> | undefined, response: Response) => Promise<void>
  ): Promise<void> {
    // Chrome bypasses the CORS preflight cache for a no-store POST, so only GETs disable caching.
    const init: RequestInit = { headers: this.#createHeaders(received), cache: 'no-store' };

    return this.#send(this.#settings.downstreamUrl, init, (response) =>
      read(RequestClient.#getBody(response), response)
    );
  }

  async #send(url: string, init: RequestInit, read: (response: Response) => Promise<void>): Promise<void> {
    const { signal } = this.#controller;

    signal.throwIfAborted();

    // Fetch can keep listeners on its signal, so the signal of the connection must not collect them.
    const request = new AbortController();
    const abort = (): void => request.abort(signal.reason);

    signal.addEventListener('abort', abort, { once: true });
    try {
      // A followed redirect would repeat the POST and disclose the transport ID.
      const response = await this.#settings.fetch(url, { ...init, redirect: 'error', signal: request.signal });

      if (signal.aborted) return;
      if (response.status !== OK && response.status !== NO_CONTENT) throw new ResponseError(response.status);
      await read(response);
    } catch (error) {
      request.abort(error);
      throw error;
    } finally {
      signal.removeEventListener('abort', abort);
    }
  }

  #createHeaders(received: bigint): Record<string, string> {
    const headers: Record<string, string> = { [RECEIVED_HEADER]: String(received) };

    if (this.#transportId !== undefined) headers[TRANSPORT_HEADER] = this.#transportId;

    return headers;
  }

  #readTransportId(response: Response): void {
    const { hasTransport, transportId } = new RequestHeaders(
      response.headers.get(TRANSPORT_HEADER) ?? undefined,
      undefined
    );

    if (!hasTransport && this.#transportId !== undefined) return;
    if (transportId === undefined || (this.#transportId ?? transportId) !== transportId)
      throw new ResponseError(response.status);
    this.#transportId = transportId;
  }

  static #getBody(response: Response): ReadableStream<Uint8Array> | undefined {
    return response.status === NO_CONTENT ? undefined : (response.body ?? undefined);
  }
}
