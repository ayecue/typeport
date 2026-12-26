import type { FrameEncoder } from '@typeport/duplex-transport/endpoint';
import type { DeferrableFrame } from './contracts/frame.js';
import type { FrameLifetime } from './contracts/lifetime.js';
import type { ExchangeFrameQueue } from './queue.js';

export class CancelFrame implements DeferrableFrame {
  readonly isStream = false;

  constructor(
    readonly exchangeId: number,
    readonly lifetime: FrameLifetime
  ) {}

  write(frames: FrameEncoder): void {
    frames.cancel(this.exchangeId);
  }

  defer(queue: ExchangeFrameQueue): boolean {
    queue.addCancellation(this);

    return true;
  }
}
