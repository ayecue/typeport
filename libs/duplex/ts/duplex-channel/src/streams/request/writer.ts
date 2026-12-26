import { ErrorCode, MessageSegment } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import type { ItemWriter } from '../output/items.js';
import type { StreamSink } from '../output/sink.js';

export interface StreamWriter<E, I> {
  send(item: I): Promise<void>;
  sendAll(items: Iterable<I>): Promise<void>;
  end(value: E): Promise<void>;
  cancel(): void;
}

export class RequestStreamWriter<E, I> implements StreamWriter<E, I> {
  readonly #sink: StreamSink;
  readonly #items: ItemWriter;
  #endState = false;

  constructor(sink: StreamSink, items: ItemWriter) {
    this.#sink = sink;
    this.#items = items;
  }

  send(item: I): Promise<void> {
    if (this.#endState) return Promise.reject(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    return this.#items.send(item);
  }

  sendAll(items: Iterable<I>): Promise<void> {
    if (this.#endState) return Promise.reject(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    return this.#items.sendAll(items);
  }

  async end(value: E): Promise<void> {
    if (this.#endState) throw ChannelError.createChannelEnd(ErrorCode.ClosedChannel);
    this.#endState = true;
    await this.#items.end();

    const error = this.#items.error;

    if (error !== undefined) throw error;
    this.#sink.writeSegment(MessageSegment.MessageEnd, value);
  }

  cancel(): void {
    if (this.#endState) return;
    this.#endState = true;
    this.#sink.cancel();
  }
}
