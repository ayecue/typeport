import {
  Downstream,
  BATCHES_CONTENT_TYPE,
  Events,
  EVENTS_CONTENT_TYPE,
  RecordReader,
  Records
} from '@typeport/duplex-transport-http';

import type { HttpSettings } from '../../options.js';
import type { Session } from '../../session.js';
import type { Reply } from '../reply.js';
import { Status } from '../status.js';

interface StreamFormat {
  readonly contentType: string;
  readonly cacheControl: string;
  readonly preamble?: Uint8Array;
  readonly heartbeat: Uint8Array;
  readonly encode: (records: Uint8Array) => Uint8Array | string;
}

const EVENT_FORMAT: StreamFormat = {
  contentType: EVENTS_CONTENT_TYPE,
  cacheControl: 'no-cache',
  preamble: Events.PREAMBLE,
  heartbeat: Events.HEARTBEAT,
  encode: (records) => {
    const reader = new RecordReader(Records.MAX_LENGTH, false);
    let events = '';

    reader.process(records, (sequence, batch) => {
      events += Events.format(sequence, batch);
    });

    return events;
  }
};

const BINARY_FORMAT: StreamFormat = {
  contentType: BATCHES_CONTENT_TYPE,
  cacheControl: 'no-cache, no-transform',
  heartbeat: Records.HEARTBEAT,
  encode: (records) => records
};

/** Responds to GET requests with the records after the client's sequence. */
export class DownstreamRoute {
  readonly #settings: HttpSettings;

  constructor(settings: HttpSettings) {
    this.#settings = settings;
  }

  async handle(session: Session, lastBatch: bigint, reply: Reply): Promise<void> {
    switch (this.#settings.downstream) {
      case Downstream.LongPoll:
        return this.#poll(session, lastBatch, reply);
      case Downstream.Events:
        return this.#stream(session, lastBatch, reply, EVENT_FORMAT);
      case Downstream.Stream:
        return this.#stream(session, lastBatch, reply, BINARY_FORMAT);
    }
  }

  async #poll(session: Session, lastBatch: bigint, reply: Reply): Promise<void> {
    const sequence = await session.waitForPoll(lastBatch, this.#settings.pollTimeout, reply.closeSignal);

    if (reply.closeSignal.aborted) return;

    const collection = session.isEnded ? undefined : session.backlog.collect(sequence);

    if (collection !== undefined) session.recordHandoff(collection.last);
    // Returning capacity can synchronously cause a submission that ends the transport.
    if (session.isEnded) reply.sendStatus(Status.ServiceUnavailable);
    else if (collection === undefined) reply.sendStatus(Status.NoContent);
    else reply.sendRecords(collection.records, BATCHES_CONTENT_TYPE);
  }

  async #stream(session: Session, lastBatch: bigint, reply: Reply, format: StreamFormat): Promise<void> {
    const { heartbeat } = this.#settings;
    let sequence = lastBatch;

    reply.startStream(format.contentType, format.cacheControl);
    if (format.preamble !== undefined) await reply.write(format.preamble, reply.closeSignal);

    let nextHeartbeat = performance.now() + heartbeat;

    while (!reply.closeSignal.aborted) {
      // An ended session still has the batches that preceded its end.
      const collection = session.backlog.collect(sequence);

      if (collection !== undefined) {
        await reply.write(format.encode(collection.records), reply.closeSignal);
        if (reply.closeSignal.aborted) return;
        sequence = collection.last;
        session.recordHandoff(sequence);
        continue;
      }

      if (session.isEnded || session.shouldReleaseStream(sequence)) return reply.end();

      const delay = nextHeartbeat - performance.now();

      if (delay > 0) {
        await session.waitForRecords(sequence, delay, reply.closeSignal);
        continue;
      }

      await reply.write(format.heartbeat, reply.closeSignal);
      nextHeartbeat = performance.now() + heartbeat;
    }
  }
}
