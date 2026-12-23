import { Emitter } from '@typeport/emitter';

import { MAX_PENDING_ITEMS } from '../../const.js';
import { ErrorCode } from '../../definition.generated.js';
import { ChannelError } from '../../errors.js';
import type { MessageSegment } from '../../protocol/message.js';
import { Fifo } from './fifo.js';

export interface ItemSink {
  writeSegment(segment: MessageSegment, value: unknown): void;
}

interface PendingItem {
  readonly item: unknown;
  resolve(): void;
  reject(error: unknown): void;
}

const RESOLVED_WRITE: Promise<void> = Promise.resolve();

export class Outbox {
  readonly #sink: ItemSink;
  readonly #segment: MessageSegment;
  #credit = 0;
  #openState = false;
  #closeState = false;
  #error: ChannelError | undefined;
  #pendingItems: Fifo<PendingItem> | undefined;
  #drainWaiters: Emitter<() => void> | undefined;

  constructor(sink: ItemSink, segment: MessageSegment) {
    this.#sink = sink;
    this.#segment = segment;
  }

  get error(): ChannelError | undefined {
    if (this.#error === undefined && this.#closeState)
      this.#error = ChannelError.createChannelEnd(ErrorCode.ClosedChannel);

    return this.#error;
  }

  get isWaitingForCredit(): boolean {
    return this.#credit === 0 && !this.isEmpty && this.#error === undefined;
  }

  get isEmpty(): boolean {
    return this.#pendingItems === undefined || this.#pendingItems.size === 0;
  }

  send(item: unknown): Promise<void> {
    try {
      return this.#writeOrQueue(item) ?? RESOLVED_WRITE;
    } catch (error) {
      return Promise.reject(error as Error);
    }
  }

  async sendAll(items: Iterable<unknown>): Promise<void> {
    if (this.#closeState || this.#error !== undefined) throw this.error;
    for (const item of items) {
      const pending = this.#writeOrQueue(item);

      if (pending === undefined) continue;
      await pending;
    }
  }

  #writeOrQueue(item: unknown): Promise<void> | undefined {
    if (this.#closeState || this.#error !== undefined) throw this.error;
    if (this.#credit === 0 || !this.isEmpty) {
      const pendingItems = (this.#pendingItems ??= new Fifo());

      if (pendingItems.size >= MAX_PENDING_ITEMS) throw ChannelError.reject(ErrorCode.Overload);

      return new Promise((resolve, reject) => pendingItems.push({ item, resolve, reject }));
    }

    this.#credit--;
    this.#sink.writeSegment(this.#segment, item);

    return undefined;
  }

  end(): Promise<void> {
    if (this.#closeState || this.#error !== undefined || (this.#openState && this.isEmpty)) return RESOLVED_WRITE;

    return new Promise((resolve) => (this.#drainWaiters ??= new Emitter()).emitter.add(resolve));
  }

  grant(count: number): void {
    this.#credit += count;
    if (count > 0) this.#openState = true;

    const pendingItems = this.#pendingItems;

    if (pendingItems === undefined) return this.#wakeDrainWaiters();

    while (this.#credit > 0 && pendingItems.size > 0) {
      const pendingItem = pendingItems.shift()!;

      this.#credit--;
      try {
        this.#sink.writeSegment(this.#segment, pendingItem.item);
        pendingItem.resolve();
      } catch (error) {
        pendingItem.reject(error);
      }
    }

    if (pendingItems.size > 0) return;
    this.#wakeDrainWaiters();
  }

  close(): void {
    if (!this.isEmpty) return this.fail(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    this.#closeState = true;
    this.#wakeDrainWaiters();
  }

  fail(error: ChannelError): void {
    this.#error = this.error ?? error;

    const pendingItems = this.#pendingItems;

    if (pendingItems !== undefined) for (const pendingItem of pendingItems.drain()) pendingItem.reject(this.#error);
    this.#wakeDrainWaiters();
  }

  #wakeDrainWaiters(): void {
    const waiters = this.#drainWaiters;

    if (waiters === undefined) return;
    this.#drainWaiters = undefined;
    waiters.emit();
  }
}
