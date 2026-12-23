import type { ErrorCode, Violation } from '../definition.generated.js';
import { FrameKind } from '../definition.generated.js';
import type { FrameEncoder } from '../frame/encoder.js';
import { Fifo } from './streams/fifo.js';

export type CreditKind = FrameKind.ResponseCredit | FrameKind.MessageCredit;

/** The peer waits for these frames, so an overload defers them. */
export interface DeferrableFrame {
  readonly isStream: boolean;
  write(frames: FrameEncoder): void;
  defer(deferredFrames: DeferredFrames): void;
}

export class CreditFrame implements DeferrableFrame {
  readonly isStream = true;

  constructor(
    readonly kind: CreditKind,
    readonly exchangeId: number,
    readonly count: number
  ) {}

  write(frames: FrameEncoder): void {
    frames.writeCredit(this.kind, this.exchangeId, this.count);
  }

  defer(deferredFrames: DeferredFrames): void {
    deferredFrames.addCredit(this);
  }
}

export class CancelFrame implements DeferrableFrame {
  readonly isStream = false;

  constructor(readonly exchangeId: number) {}

  write(frames: FrameEncoder): void {
    frames.cancel(this.exchangeId);
  }

  defer(deferredFrames: DeferredFrames): void {
    deferredFrames.addCancellation(this);
  }
}

export class RejectionFrame implements DeferrableFrame {
  readonly isStream = false;

  constructor(
    readonly exchangeId: number,
    readonly code: ErrorCode,
    readonly violation: Violation | undefined
  ) {}

  write(frames: FrameEncoder): void {
    frames.writeRejection(this.exchangeId, this.code, this.violation);
  }

  defer(deferredFrames: DeferredFrames): void {
    deferredFrames.addRejection(this);
  }
}

interface PendingCredit {
  frame: CreditFrame;
  previous: PendingCredit | undefined;
  next: PendingCredit | undefined;
}

// Keep FIFO order without scanning deleted Map entries or retaining old tables across retries.
class DeferredCredits {
  readonly #grants = new Map<number, PendingCredit>();
  #first: PendingCredit | undefined;
  #last: PendingCredit | undefined;

  get size(): number {
    return this.#grants.size;
  }

  add(frame: CreditFrame): void {
    const { exchangeId, kind, count } = frame;
    const pending = this.#grants.get(exchangeId);

    if (pending !== undefined) {
      pending.frame = new CreditFrame(kind, exchangeId, pending.frame.count + count);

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

/**
 * Open exchanges bound the number of credits and cancellations. Rejections outlive their exchange,
 * so they need a limit.
 */
export class DeferredFrames {
  readonly #rejectionLimit: number;
  readonly #credits = {
    [FrameKind.ResponseCredit]: new DeferredCredits(),
    [FrameKind.MessageCredit]: new DeferredCredits()
  };

  readonly #cancellations = new Fifo<CancelFrame>();
  readonly #rejections = new Fifo<RejectionFrame>();

  constructor(rejectionLimit: number) {
    this.#rejectionLimit = rejectionLimit;
  }

  get size(): number {
    return (
      this.#credits[FrameKind.ResponseCredit].size +
      this.#credits[FrameKind.MessageCredit].size +
      this.#cancellations.size +
      this.#rejections.size
    );
  }

  addCredit(frame: CreditFrame): void {
    this.#credits[frame.kind].add(frame);
  }

  addCancellation(frame: CancelFrame): void {
    this.#cancellations.push(frame);
  }

  addRejection(frame: RejectionFrame): void {
    if (this.#rejections.size >= this.#rejectionLimit) return;
    this.#rejections.push(frame);
  }

  discardCredit(kind: CreditKind, exchangeId: number): void {
    this.#credits[kind].discard(exchangeId);
  }

  shift(): DeferrableFrame | undefined {
    return (
      this.#credits[FrameKind.ResponseCredit].shift() ??
      this.#credits[FrameKind.MessageCredit].shift() ??
      this.#cancellations.shift() ??
      this.#rejections.shift()
    );
  }

  clear(): void {
    this.#credits[FrameKind.ResponseCredit].clear();
    this.#credits[FrameKind.MessageCredit].clear();
    this.#cancellations.drain();
    this.#rejections.drain();
  }
}
