import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { FinalEventKind, NOTHING, type FinalEvent, type Inbox } from '../input/inbox.js';
import { ItemReader, ITERATOR_END } from '../input/reader.js';
import type { ResponseSource } from '../input/source.js';

const ERR_NO_START = 'the response ended without its start';
const ERR_RESPONSE_END = 'the response ended';

export interface ResponseStream<S, E, I> extends AsyncIterableIterator<I> {
  start(): Promise<S>;
  end(): Promise<E>;
  cancel(): void;
  next(): Promise<IteratorResult<I>>;
  return(): Promise<IteratorResult<I>>;
}

export class ResponseStreamReader<S, E, I> implements ResponseStream<S, E, I> {
  readonly #source: ResponseSource;
  readonly #reader: ItemReader;

  constructor(source: ResponseSource, inbox: Inbox) {
    this.#source = source;
    this.#reader = new ItemReader(source, inbox);
  }

  async start(): Promise<S> {
    const items = this.#reader;

    for (;;) {
      const finalEvent = items.finalEvent;

      if (finalEvent !== undefined) throw ResponseStreamReader.#getError(finalEvent, ERR_NO_START);

      const inbox = items.inbox;
      const start = inbox.takeStart();

      if (start !== NOTHING) return start as S;
      if (inbox.hasItems) throw ChannelError.reject(ErrorCode.MalformedMessage);
      if (items.readNextEntry() !== NOTHING) continue;
      await inbox.wait();
    }
  }

  async end(): Promise<E> {
    const finalEvent = await this.#reader.drain();

    if (finalEvent.kind === FinalEventKind.Value) return finalEvent.value as E;
    throw ResponseStreamReader.#getError(finalEvent, ERR_RESPONSE_END);
  }

  cancel(): void {
    if (this.#reader.finalEvent !== undefined) return;
    this.#reader.endWith({ kind: FinalEventKind.Error, error: ChannelError.reject(ErrorCode.Cancellation) });
    this.#source.cancel();
  }

  next(): Promise<IteratorResult<I>> {
    return this.#reader.next() as Promise<IteratorResult<I>>;
  }

  return(): Promise<IteratorResult<I>> {
    this.cancel();

    return Promise.resolve(ITERATOR_END);
  }

  [Symbol.asyncIterator](): AsyncIterableIterator<I> {
    return this;
  }

  static #getError(finalEvent: FinalEvent, message: string): Error {
    return finalEvent.kind === FinalEventKind.Error ? finalEvent.error : new RangeError(message);
  }
}
