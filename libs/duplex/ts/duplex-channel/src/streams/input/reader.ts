import { FinalEventKind, NOTHING, type FinalEvent, type Inbox } from './inbox.js';
import type { ItemSource } from './source.js';

export const ITERATOR_END: IteratorResult<never> = { done: true, value: undefined };

const FINAL_EVENT_MARKER: unique symbol = Symbol('final event');

export class ItemReader {
  readonly inbox: Inbox;
  readonly #source: ItemSource;
  #finalEvent: FinalEvent | undefined;

  constructor(source: ItemSource, inbox: Inbox) {
    this.#source = source;
    this.inbox = inbox;
  }

  get finalEvent(): FinalEvent | undefined {
    return this.#finalEvent;
  }

  readNextEntry(): unknown {
    if (this.#finalEvent !== undefined) return FINAL_EVENT_MARKER;

    const inbox = this.inbox;
    const item = inbox.takeNextItem();

    if (item !== NOTHING) {
      this.#source.ackItem();

      return item;
    }

    const finalEvent = inbox.finalEvent;

    if (finalEvent === undefined) return NOTHING;
    this.#finalEvent = finalEvent;

    return FINAL_EVENT_MARKER;
  }

  async next(): Promise<IteratorResult<unknown>> {
    for (;;) {
      const entry = this.readNextEntry();

      if (entry === NOTHING) await this.inbox.wait();
      else if (entry !== FINAL_EVENT_MARKER) return { done: false, value: entry };
      else if (this.#finalEvent!.kind === FinalEventKind.Error) throw (this.#finalEvent as { error: Error }).error;
      else return ITERATOR_END;
    }
  }

  async drain(): Promise<FinalEvent> {
    for (;;) {
      const entry = this.readNextEntry();

      if (entry === FINAL_EVENT_MARKER) return this.#finalEvent!;
      if (entry !== NOTHING) continue;
      await this.inbox.wait();
    }
  }

  endWith(finalEvent: FinalEvent): void {
    this.#finalEvent ??= finalEvent;
  }
}
