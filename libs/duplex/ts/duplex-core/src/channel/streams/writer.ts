import { ErrorCode } from '../../definition.generated.js';
import { ChannelError } from '../../errors.js';
import { MessageSegment } from '../../protocol/message.js';
import type { ItemSink, Outbox } from './outbox.js';

export interface StreamSink extends ItemSink {
  cancel(): void;
}

export class StreamWriter<E, I> {
  readonly #sink: StreamSink;
  readonly #outbox: Outbox;
  #endState = false;

  constructor(sink: StreamSink, outbox: Outbox) {
    this.#sink = sink;
    this.#outbox = outbox;
  }

  send(item: I): Promise<void> {
    if (this.#endState) return Promise.reject(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    return this.#outbox.send(item);
  }

  sendAll(items: Iterable<I>): Promise<void> {
    if (this.#endState) return Promise.reject(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    return this.#outbox.sendAll(items);
  }

  async end(value: E): Promise<void> {
    if (this.#endState) throw ChannelError.createChannelEnd(ErrorCode.ClosedChannel);
    this.#endState = true;
    await this.#outbox.end();

    const error = this.#outbox.error;

    if (error !== undefined) throw error;
    this.#sink.writeSegment(MessageSegment.MessageEnd, value);
  }

  cancel(): void {
    if (this.#endState) return;
    this.#endState = true;
    this.#sink.cancel();
  }
}

export class ResponseWriter<S, I> {
  readonly #sink: ItemSink;
  readonly #outbox: Outbox;
  readonly #hasStart: boolean;
  #startState = false;

  constructor(sink: ItemSink, outbox: Outbox, declaresStart: boolean) {
    this.#sink = sink;
    this.#outbox = outbox;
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

    return this.#outbox.send(item);
  }

  sendAll(items: Iterable<I>): Promise<void> {
    try {
      this.#startWithoutValue();
    } catch (error) {
      return Promise.reject(error as Error);
    }

    return this.#outbox.sendAll(items);
  }

  finish(): Promise<void> {
    try {
      this.#startWithoutValue();
    } catch (error) {
      return Promise.reject(error as Error);
    }

    return this.#outbox.end();
  }

  #startWithoutValue(): void {
    if (this.#startState) return;
    if (this.#hasStart) throw new RangeError('the response sends its start first');
    this.start(undefined as S);
  }
}
