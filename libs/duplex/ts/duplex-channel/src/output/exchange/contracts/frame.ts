import type { FrameEncoder } from '@typeport/duplex-transport/endpoint';
import type { ExchangeFrameQueue } from '../queue.js';
import type { FrameLifetime } from './lifetime.js';

export interface DeferrableFrame {
  readonly lifetime?: FrameLifetime;
  readonly isStream: boolean;
  write(frames: FrameEncoder): void;
  defer(queue: ExchangeFrameQueue): boolean;
}
