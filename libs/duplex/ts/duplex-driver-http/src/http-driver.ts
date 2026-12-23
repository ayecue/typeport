import { Capabilities, Driver, type Receiver } from '@typeport/duplex-core';
import { LengthEnvelope } from '@typeport/typecast-binary';

import { BATCHES_CONTENT_TYPE, NO_CONTENT, RECEIVED_HEADER, TRANSPORT_HEADER } from './const.js';
import { downstreamReaderFactories, type DownstreamReader } from './downstream/index.js';
import { ServerError } from './errors.js';
import { HTTP_STREAM_WINDOW, type HttpOptions } from './options.js';
import { RecordReader } from './records.js';

export class HttpDriver extends Driver {
  readonly transport: string;
  readonly capabilities = Capabilities.CLIENT | Capabilities.PERSISTENT;
  readonly streamWindow = HTTP_STREAM_WINDOW;
  readonly #options: HttpOptions;
  readonly #maxPostBytes: number;
  #connection: HttpConnection | undefined;

  constructor(options: HttpOptions) {
    super();
    this.#options = options;
    this.#maxPostBytes = options.maxPostBytes ?? 16 * 1024 * 1024;
    if (!Number.isSafeInteger(this.#maxPostBytes) || this.#maxPostBytes <= 0)
      throw new RangeError('maxPostBytes must be a positive integer');
    this.transport = downstreamReaderFactories[options.downstream]().transport;
  }

  open(receiver: Receiver): () => void {
    this.#connection?.close();

    const connection = new HttpConnection(this.#options, this.#maxPostBytes, receiver);

    this.#connection = connection;

    return () => {
      if (this.#connection === connection) this.#connection = undefined;
      connection.close();
    };
  }

  send(batch: Uint8Array): void {
    this.#connection?.send(batch);
  }

  override getQueuedBytes(): number {
    return this.#connection?.queuedBytes ?? 0;
  }
}

class HttpConnection {
  readonly #controller = new AbortController();
  readonly #downstream: DownstreamReader;
  readonly #fetch: typeof fetch;
  readonly #url: string;
  #transportId: string | undefined;
  #lastBatch = 0;
  #posting = false;
  #queue: { parts: Uint8Array[]; size: number }[] = [];
  queuedBytes = 0;

  constructor(
    options: HttpOptions,
    readonly maxPostBytes: number,
    readonly receiver: Receiver
  ) {
    this.#url = options.url;
    this.#downstream = downstreamReaderFactories[options.downstream]();
    this.#fetch = options.fetch ?? globalThis.fetch.bind(globalThis);
  }

  close(): void {
    this.#queue = [];
    this.queuedBytes = 0;
    this.#controller.abort();
  }

  send(batch: Uint8Array): void {
    if (this.#controller.signal.aborted) return;

    const header = LengthEnvelope.instance.createHeader(batch.byteLength);
    const size = header.byteLength + batch.byteLength;

    if (size > this.maxPostBytes) return this.#disconnect();

    let post = this.#queue.at(-1);

    if (post === undefined || post.size + size > this.maxPostBytes) {
      post = { parts: [], size: 0 };
      this.#queue.push(post);
    }

    post.parts.push(header, batch);
    post.size += size;
    this.queuedBytes += size;
    if (this.#posting) return;
    this.#posting = true;
    queueMicrotask(() => void this.#post());
  }

  async #post(): Promise<void> {
    try {
      for (let post = this.#queue.shift(); post !== undefined; post = this.#queue.shift()) {
        const headers: Record<string, string> = {
          [RECEIVED_HEADER]: String(this.#lastBatch),
          'content-type': BATCHES_CONTENT_TYPE
        };

        if (this.#transportId !== undefined) headers[TRANSPORT_HEADER] = this.#transportId;

        const init: RequestInit = { method: 'POST', headers, body: HttpConnection.#concat(post.parts, post.size) };

        await this.#fetchWith(this.#url, init, async (response) => {
          ServerError.ensureOk(response);
          if (this.#transportId === undefined) {
            this.#transportId = ServerError.readTransportId(response, TRANSPORT_HEADER);
            void this.#readDownstream(this.#transportId);
          }

          if (response.status === NO_CONTENT) return;
          RecordReader.read(new Uint8Array(await response.arrayBuffer()), this.#handleBatch);
        });
        if (this.#controller.signal.aborted) return;
        this.queuedBytes -= post.size;
      }
    } catch {
      this.#disconnect();
    } finally {
      this.#posting = false;
    }
  }

  async #readDownstream(transportId: string): Promise<void> {
    try {
      while (!this.#controller.signal.aborted) {
        const { url, init } = this.#downstream.buildRequest(this.#url, transportId, this.#lastBatch);

        await this.#fetchWith(url, init, (response) => this.#downstream.read(response, this.#handleBatch));
      }
    } catch {
      this.#disconnect();
    }
  }

  async #fetchWith(
    url: string,
    init: RequestInit,
    handleResponse: (response: Response) => Promise<void>
  ): Promise<void> {
    const controller = this.#controller;

    if (controller.signal.aborted) throw controller.signal.reason;

    const requestController = new AbortController();
    const abortRequest = () => requestController.abort(controller.signal.reason);

    controller.signal.addEventListener('abort', abortRequest, { once: true });
    try {
      const response = await this.#fetch(url, { ...init, signal: requestController.signal });

      if (!controller.signal.aborted) await handleResponse(response);
    } finally {
      controller.signal.removeEventListener('abort', abortRequest);
    }
  }

  readonly #handleBatch = (sequence: number, batch: Uint8Array): void => {
    if (this.#controller.signal.aborted || sequence !== this.#lastBatch + 1) return;
    this.#lastBatch = sequence;
    this.receiver.receive(batch);
  };

  #disconnect(): void {
    if (this.#controller.signal.aborted) return;
    this.close();
    this.receiver.handleDisconnect();
  }

  static #concat(parts: Uint8Array[], size: number): Uint8Array<ArrayBuffer> {
    const concatenation = new Uint8Array(size);
    let offset = 0;

    for (const part of parts) {
      concatenation.set(part, offset);
      offset += part.byteLength;
    }

    return concatenation;
  }
}
