import { MessageSegment } from '@typeport/duplex-core';
import type { ItemWriter } from '../output/items.js';
import type { ItemSink } from '../output/sink.js';

export interface ResponseWriter<S, I> {
  start(value: S): void;
  send(item: I): Promise<void>;
  sendAll(items: Iterable<I>): Promise<void>;
  finish(): Promise<void>;
}

export class ResponseStreamWriter<S, I> implements ResponseWriter<S, I> {
  readonly #sink: ItemSink;
  readonly #items: ItemWriter;
  readonly #hasStart: boolean;
  #startState = false;

  constructor(sink: ItemSink, items: ItemWriter, declaresStart: boolean) {
    this.#sink = sink;
    this.#items = items;
    this.#hasStart = declaresStart;
  }

  start(value: S): void {
    if (this.#startState) throw new RangeError('the response started already');
    this.#startState = true;
    this.#sink.writeSegment(MessageSegment.ResponseStart, value);
  }

  send(item: I): Promise<void> {
    try {
      this.#startWithoutValue();
    } catch (error) {
      return Promise.reject(error as Error);
    }

    return this.#items.send(item);
  }

  sendAll(items: Iterable<I>): Promise<void> {
    try {
      this.#startWithoutValue();
    } catch (error) {
      return Promise.reject(error as Error);
    }

    return this.#items.sendAll(items);
  }

  finish(): Promise<void> {
    try {
      this.#startWithoutValue();
    } catch (error) {
      return Promise.reject(error as Error);
    }

    return this.#items.end();
  }

  #startWithoutValue(): void {
    if (this.#startState) return;
    if (this.#hasStart) throw new RangeError('the response sends its start first');
    this.start(undefined as S);
  }
}
