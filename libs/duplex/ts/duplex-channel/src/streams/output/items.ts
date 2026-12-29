import { Emitter } from '@typeport/emitter';

import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { Fifo } from '@typeport/duplex-transport/endpoint';
import type { ChannelObserver } from '../../monitoring/channel.js';
import type { ItemBatchCursor, ItemTarget } from './sink.js';

const MAX_PENDING_ITEMS = 4096;

interface PendingItem {
  readonly item: unknown;
  resolve(): void;
  reject(error: unknown): void;
}

const RESOLVED_WRITE: Promise<void> = Promise.resolve();

enum WriterState {
  Pending,
  Open,
  Closed
}

export class ItemWriter {
  readonly #target: ItemTarget;
  readonly #metrics: ChannelObserver | undefined;
  #credit = 0;
  #state = WriterState.Pending;
  #error: ChannelError | undefined;
  #pendingItems: Fifo<PendingItem> | undefined;
  #drainWaiters: Emitter<() => void> | undefined;

  constructor(target: ItemTarget, metrics?: ChannelObserver) {
    this.#target = target;
    this.#metrics = metrics;
  }

  get #isClosed(): boolean {
    return this.#state === WriterState.Closed;
  }

  get error(): ChannelError | undefined {
    if (this.#error === undefined && this.#isClosed)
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
    if (this.#isClosed || this.#error !== undefined) throw this.error;

    const iterator = items[Symbol.iterator]();
    let hasBuffered = false;
    let bufferedValue: unknown;

    const cursor: ItemBatchCursor = {
      peek: () => {
        if (!hasBuffered) {
          const step = iterator.next();

          if (step.done) return { hasItem: false, value: undefined };
          bufferedValue = step.value;
          hasBuffered = true;
        }

        return { hasItem: true, value: bufferedValue };
      },
      advance: () => {
        hasBuffered = false;
        bufferedValue = undefined;
      }
    };

    for (;;) {
      if (this.#isClosed || this.#error !== undefined) throw this.error;
      if (this.#credit > 0 && this.isEmpty && this.#target.writeItems !== undefined) {
        if (!cursor.peek().hasItem) return;

        const written = this.#target.writeItems(cursor, this.#credit);

        if (written !== undefined && written > 0) {
          this.#credit -= written;
          continue;
        }
      }

      const next = cursor.peek();

      if (!next.hasItem) return;
      cursor.advance();

      const writePromise = this.#writeOrQueue(next.value);

      if (writePromise === undefined) continue;
      await writePromise;
    }
  }

  #writeOrQueue(item: unknown): Promise<void> | undefined {
    if (this.#isClosed || this.#error !== undefined) throw this.error;
    if (this.#credit === 0 || !this.isEmpty) {
      const pendingItems = (this.#pendingItems ??= new Fifo());

      if (pendingItems.size >= MAX_PENDING_ITEMS) {
        this.#metrics?.recordOverloadReturn();
        throw ChannelError.reject(ErrorCode.Overload);
      }

      return new Promise((resolve, reject) => pendingItems.push({ item, resolve, reject }));
    }

    this.#credit--;
    this.#target.writeItem(item);

    return undefined;
  }

  end(): Promise<void> {
    if (this.#isClosed || this.#error !== undefined || (this.#state === WriterState.Open && this.isEmpty))
      return RESOLVED_WRITE;

    return new Promise((resolve) => (this.#drainWaiters ??= new Emitter()).emitter.add(resolve));
  }

  grant(count: number): void {
    this.#credit += count;
    if (count > 0 && this.#state === WriterState.Pending) this.#state = WriterState.Open;

    const pendingItems = this.#pendingItems;

    if (pendingItems === undefined) return this.#wakeDrainWaiters();

    while (this.#credit > 0 && pendingItems.size > 0) {
      const pendingItem = pendingItems.shift()!;

      this.#credit--;
      try {
        this.#target.writeItem(pendingItem.item);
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
    this.#state = WriterState.Closed;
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
