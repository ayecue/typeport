import type { IncomingMessage } from 'node:http';
import { setImmediate } from 'node:timers/promises';

import {
  Downstream,
  BATCHES_CONTENT_TYPE,
  CodecError,
  Records,
  type RequestHeaders
} from '@typeport/duplex-transport-http';

import type { HttpSettings } from '../../options.js';
import type { Session } from '../../session.js';
import type { SessionRegistry } from '../../session/registry.js';
import type { Reply } from '../reply.js';
import { Status } from '../status.js';
import { readBody } from './body.js';

/** Event-loop turns in which the transport can respond within the POST that caused the response. */
const RESPONSE_TURNS = 4;

export class PostRoute {
  readonly #settings: HttpSettings;
  readonly #sessions: SessionRegistry;

  constructor(settings: HttpSettings, sessions: SessionRegistry) {
    this.#settings = settings;
    this.#sessions = sessions;
  }

  async handleInitial(request: IncomingMessage, reply: Reply): Promise<void> {
    const body = await readBody(request, this.#settings.maxBody);

    if (typeof body === 'number') return reply.sendStatus(body);
    if (reply.closeSignal.aborted) return;
    if (!PostRoute.#isValid(body)) return reply.sendStatus(Status.BadRequest);

    const entry = this.#sessions.open();

    if (entry === undefined) return reply.sendStatus(Status.ServiceUnavailable);

    const { id, session } = entry;

    // Without this response the client doesn't know the ID, so it can't use or end the transport.
    const discard = (): void => {
      if (reply.wasDelivered) return;
      session.disconnect();
    };

    reply.closeSignal.addEventListener('abort', discard, { once: true });
    if (await this.#deliver(session, body, 0n, reply, id)) return;
    session.disconnect();
  }

  async handle(session: Session, request: IncomingMessage, headers: RequestHeaders, reply: Reply): Promise<void> {
    const body = await readBody(request, this.#settings.maxBody);

    if (typeof body === 'number') return reply.sendStatus(body);
    await this.#deliver(session, body, headers.lastBatch, reply);
  }

  /** Returns true if the transport received the entire body. */
  async #deliver(
    session: Session,
    body: Uint8Array,
    lastBatch: bigint,
    reply: Reply,
    transportId?: string
  ): Promise<boolean> {
    const endPost = session.beginPost(lastBatch);

    try {
      const previous = session.backlog.lastSequence;
      const failure = await PostRoute.#receive(session, body, reply.closeSignal);

      if (reply.closeSignal.aborted) return false;

      if (failure !== undefined) {
        reply.sendStatus(failure);

        return false;
      }

      if (this.#settings.downstream !== Downstream.LongPoll) {
        reply.sendStatus(Status.NoContent, transportId);

        return true;
      }

      for (let turn = 0; turn < RESPONSE_TURNS && !session.isEnded; turn++) {
        if (session.backlog.lastSequence > previous) break;
        await setImmediate();
      }

      if (reply.closeSignal.aborted) return false;

      const records = session.isEnded ? undefined : session.takeResponse(lastBatch);

      // Returning capacity can synchronously cause a submission that ends the transport.
      if (session.isEnded) reply.sendStatus(Status.ServiceUnavailable);
      else if (records === undefined) reply.sendStatus(Status.NoContent, transportId);
      else reply.sendRecords(records, BATCHES_CONTENT_TYPE, transportId);

      return !session.isEnded;
    } finally {
      endPost();
    }
  }

  static async #receive(session: Session, body: Uint8Array, closeSignal: AbortSignal): Promise<Status | undefined> {
    try {
      if (session.isEnded) return Status.ServiceUnavailable;

      // A body without batches only acknowledges records, so it doesn't wait.
      for (const batch of Records.split(body)) {
        await session.next(closeSignal);
        if (closeSignal.aborted) return undefined;
        if (!session.isEnded) session.receive(batch);
        if (session.isEnded) return Status.ServiceUnavailable;
      }

      return undefined;
    } catch (error) {
      if (error instanceof CodecError) return Status.BadRequest;
      throw error;
    }
  }

  static #isValid(body: Uint8Array): boolean {
    try {
      for (const _ of Records.split(body));

      return body.byteLength > 0;
    } catch (error) {
      if (error instanceof CodecError) return false;
      throw error;
    }
  }
}
