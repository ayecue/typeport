import { FrameKind } from '@typeport/duplex-core/wire';
import { Fifo } from '@typeport/duplex-transport/endpoint';
import type { CancelFrame } from './cancel.js';
import type { DeferrableFrame } from './contracts/frame.js';
import type { CreditFrame, CreditKind } from './credit.js';
import { CreditQueue } from './credits.js';
import type { RejectionFrame } from './rejection.js';

/**
 * Open exchanges bound the number of credits and cancellations. Rejections outlive their exchange,
 * so they need a limit.
 */
export class ExchangeFrameQueue {
  readonly #rejectionLimit: number;
  readonly #credits = {
    [FrameKind.ResponseCredit]: new CreditQueue(),
    [FrameKind.MessageCredit]: new CreditQueue()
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

  addRejection(frame: RejectionFrame): boolean {
    if (this.#rejections.size >= this.#rejectionLimit) return false;
    this.#rejections.push(frame);

    return true;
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
