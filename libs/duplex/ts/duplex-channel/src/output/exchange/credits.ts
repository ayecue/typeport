import { CreditFrame } from './credit.js';

interface PendingCredit {
  frame: CreditFrame;
  previous: PendingCredit | undefined;
  next: PendingCredit | undefined;
}

// The links give FIFO order. A new Map iterator would scan deleted entries on each shift, and a retained iterator would
// prevent the release of old tables across retries.
export class CreditQueue {
  readonly #grants = new Map<number, PendingCredit>();
  #first: PendingCredit | undefined;
  #last: PendingCredit | undefined;

  get size(): number {
    return this.#grants.size;
  }

  add(frame: CreditFrame): void {
    const { exchangeId, kind, count, lifetime } = frame;
    const grant = this.#grants.get(exchangeId);

    if (grant !== undefined) {
      grant.frame =
        grant.frame.lifetime === lifetime
          ? new CreditFrame(kind, exchangeId, grant.frame.count + count, lifetime)
          : frame;

      return;
    }

    const entry = { frame, previous: this.#last, next: undefined };

    if (this.#last === undefined) this.#first = entry;
    else this.#last.next = entry;
    this.#last = entry;
    this.#grants.set(exchangeId, entry);
  }

  discard(exchangeId: number): void {
    const entry = this.#grants.get(exchangeId);

    if (entry === undefined) return;
    this.#remove(entry);
  }

  shift(): CreditFrame | undefined {
    return this.#first === undefined ? undefined : this.#remove(this.#first);
  }

  #remove({ frame, previous, next }: PendingCredit): CreditFrame {
    if (previous === undefined) this.#first = next;
    else previous.next = next;
    if (next === undefined) this.#last = previous;
    else next.previous = previous;
    this.#grants.delete(frame.exchangeId);

    return frame;
  }

  clear(): void {
    this.#grants.clear();
    this.#first = undefined;
    this.#last = undefined;
  }
}
