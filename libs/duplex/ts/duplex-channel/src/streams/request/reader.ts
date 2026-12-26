import { FinalEventKind, type Inbox } from '../input/inbox.js';
import { ItemReader } from '../input/reader.js';
import type { ItemSource } from '../input/source.js';

export interface IncomingStream<E, I> extends AsyncIterableIterator<I> {
  end(): Promise<E>;
  next(): Promise<IteratorResult<I>>;
}

export class RequestStreamReader<E, I> implements IncomingStream<E, I> {
  readonly #reader: ItemReader;

  constructor(source: ItemSource, inbox: Inbox) {
    this.#reader = new ItemReader(source, inbox);
  }

  async end(): Promise<E> {
    const finalEvent = await this.#reader.drain();

    if (finalEvent.kind === FinalEventKind.Error) throw finalEvent.error;

    return finalEvent.value as E;
  }

  next(): Promise<IteratorResult<I>> {
    return this.#reader.next() as Promise<IteratorResult<I>>;
  }

  [Symbol.asyncIterator](): AsyncIterableIterator<I> {
    return this;
  }
}
