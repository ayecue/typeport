import type { FrameKind } from '@typeport/duplex-core/wire';
import type { FrameEncoder } from '@typeport/duplex-transport/endpoint';
import type { DeferrableFrame } from './contracts/frame.js';
import type { FrameLifetime } from './contracts/lifetime.js';
import type { ExchangeFrameQueue } from './queue.js';

export type CreditKind = FrameKind.ResponseCredit | FrameKind.MessageCredit;

export class CreditFrame implements DeferrableFrame {
  readonly isStream = true;

  constructor(
    readonly kind: CreditKind,
    readonly exchangeId: number,
    readonly count: number,
    readonly lifetime: FrameLifetime
  ) {}

  write(frames: FrameEncoder): void {
    frames.writeCredit(this.kind, this.exchangeId, this.count);
  }

  defer(queue: ExchangeFrameQueue): boolean {
    queue.addCredit(this);

    return true;
  }
}
