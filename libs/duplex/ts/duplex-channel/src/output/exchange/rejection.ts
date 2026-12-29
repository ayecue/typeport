import type { ErrorCode, Violation } from '@typeport/duplex-core';
import type { FrameEncoder } from '@typeport/duplex-transport/endpoint';
import type { DeferrableFrame } from './contracts/frame.js';
import type { ExchangeFrameQueue } from './queue.js';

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

  defer(queue: ExchangeFrameQueue): boolean {
    return queue.addRejection(this);
  }
}
