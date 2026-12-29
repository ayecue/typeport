import type { IncomingMessage, ServerResponse } from 'node:http';

import { DOWNSTREAM_MODES, RECEIVED_HEADER, RequestHeaders, TRANSPORT_HEADER } from '@typeport/duplex-transport-http';
import { handleError } from '@typeport/handle-error';

import { HttpSettings, type HttpOptions } from '../options.js';
import type { Session } from '../session.js';
import { SessionRegistry } from '../session/registry.js';
import { Reply } from './reply.js';
import { DownstreamRoute } from './routes/downstream.js';
import { PostRoute } from './routes/post.js';
import { Status } from './status.js';

/** Serves transports on a Node HTTP or HTTPS server that the application owns. */
export class HttpHandler {
  readonly #settings: HttpSettings;
  readonly #sessions: SessionRegistry;
  readonly #posts: PostRoute;
  readonly #downstream: DownstreamRoute;
  readonly #downstreamPath: string;

  constructor(options: HttpOptions) {
    const settings = new HttpSettings(options);
    const { suffix } = DOWNSTREAM_MODES[settings.downstream];

    this.#settings = settings;
    this.#sessions = new SessionRegistry(settings, this);
    this.#posts = new PostRoute(settings, this.#sessions);
    this.#downstream = new DownstreamRoute(settings);
    this.#downstreamPath = suffix === '' ? settings.path : settings.path.replace(/\/+$/, '') + suffix;
  }

  /** The number of open transports. */
  get size(): number {
    return this.#sessions.size;
  }

  readonly handle = (request: IncomingMessage, response: ServerResponse): void => {
    this.#handle(request, response).catch((error: unknown) => {
      response.destroy();
      handleError(error, this);
    });
  };

  /** Disconnects every transport and refuses new ones. */
  close(): void {
    this.#sessions.close();
  }

  async #handle(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const reply = new Reply(this.#settings, response);

    if (request.method === 'OPTIONS') return reply.sendPreflight();

    const path = request.url?.split('?', 1)[0];
    const isPost = request.method === 'POST' && path === this.#settings.path;

    if (!isPost && !(request.method === 'GET' && path === this.#downstreamPath))
      return reply.sendStatus(Status.NotFound);

    const headers = new RequestHeaders(
      HttpHandler.#readHeader(request, TRANSPORT_HEADER),
      HttpHandler.#readHeader(request, RECEIVED_HEADER)
    );

    if (isPost && !headers.hasTransport && headers.lastBatch === 0n) return this.#posts.handleInitial(request, reply);

    const session = this.#findSession(headers);

    if (typeof session === 'number') return reply.sendStatus(session);

    const endRequest = session.beginRequest();

    try {
      if (isPost) await this.#posts.handle(session, request, headers, reply);
      else await this.#downstream.handle(session, headers.lastBatch, reply);
    } finally {
      endRequest();
    }
  }

  #findSession(headers: RequestHeaders): Session | Status {
    if (headers.transportId === undefined) return Status.BadRequest;

    const session = this.#sessions.find(headers.transportId);

    if (session === undefined) return Status.NotFound;

    if (headers.hasAcknowledgement) {
      if (headers.lastBatch > session.backlog.lastSequence) return Status.BadRequest;
      session.acknowledge(headers.lastBatch);
    }

    return session.isEnded ? Status.ServiceUnavailable : session;
  }

  static #readHeader(request: IncomingMessage, name: string): string | undefined {
    const value = request.headers[name];

    return Array.isArray(value) ? value.join(', ') : value;
  }
}
