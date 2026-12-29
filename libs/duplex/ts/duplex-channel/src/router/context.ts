import type { IncomingStream } from '../streams/request/reader.js';
import type { ResponseWriter } from '../streams/response/writer.js';

interface RouteHandle {
  readonly signal: AbortSignal;
  respondWith?<T>(build: () => T): Promise<T>;
}

const DEFAULT_HANDLE: RouteHandle = {
  get signal(): AbortSignal {
    return new AbortController().signal;
  }
};

export interface RouteContext {
  readonly incomingStream: IncomingStream<unknown, unknown> | undefined;
  readonly responseWriter: ResponseWriter<unknown, unknown> | undefined;
  readonly signal: AbortSignal;
  /** Return this promise from the handler. The synchronous builder runs once capacity is available
   * and must not write to the same transport. */
  respondWith<T>(build: () => T): Promise<T>;
}

export class HandlerContext implements RouteContext {
  readonly incomingStream: IncomingStream<unknown, unknown> | undefined;
  readonly responseWriter: ResponseWriter<unknown, unknown> | undefined;
  readonly #handle: RouteHandle;

  constructor(
    incomingStream?: IncomingStream<unknown, unknown>,
    responseWriter?: ResponseWriter<unknown, unknown>,
    handle: RouteHandle = DEFAULT_HANDLE
  ) {
    this.incomingStream = incomingStream;
    this.responseWriter = responseWriter;
    this.#handle = handle;
  }

  get signal(): AbortSignal {
    return this.#handle.signal;
  }

  respondWith<T>(build: () => T): Promise<T> {
    if (this.#handle.respondWith === undefined) throw new TypeError('Only a request can have a response');

    return this.#handle.respondWith(build);
  }
}
