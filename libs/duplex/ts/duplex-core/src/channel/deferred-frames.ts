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

/**
 * Open exchanges bound the number of credits and cancellations. Rejections outlive their exchange,
 * so they need a limit.
 */
export class DeferredFrames {
  readonly #rejectionLimit: number;
  readonly #credits = {
    [FrameKind.ResponseCredit]: new Map<number, CreditFrame>(),
    [FrameKind.MessageCredit]: new Map<number, CreditFrame>()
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

  addCredit({ kind, exchangeId, count }: CreditFrame): void {
    const credits = this.#credits[kind];
    const deferredCount = credits.get(exchangeId)?.count ?? 0;

    credits.set(exchangeId, new CreditFrame(kind, exchangeId, deferredCount + count));
  }

  addCancellation(frame: CancelFrame): void {
    this.#cancellations.push(frame);
  }

  addRejection(frame: RejectionFrame): void {
    if (this.#rejections.size >= this.#rejectionLimit) return;
    this.#rejections.push(frame);
  }

  discardCredit(kind: CreditKind, exchangeId: number): void {
    this.#credits[kind].delete(exchangeId);
  }

  shift(): DeferrableFrame | undefined {
    return (
      this.#shiftCredit(FrameKind.ResponseCredit) ??
      this.#shiftCredit(FrameKind.MessageCredit) ??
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

  #shiftCredit(kind: CreditKind): CreditFrame | undefined {
    const credits = this.#credits[kind];

    for (const frame of credits.values()) {
      credits.delete(frame.exchangeId);

      return frame;
    }

    return undefined;
  }
}
