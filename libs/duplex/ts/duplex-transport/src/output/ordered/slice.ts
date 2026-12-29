import type { Outbox } from './outbox.js';
import type { Route } from '../../frame/route.js';

export interface Run {
  readonly route: Route;
  readonly bundle: number;
  end: number;
  lastFrameStart: number;
}

export interface PlannedSlice {
  readonly outbox: Outbox;
  readonly route: Route;
  readonly start: number;
  readonly end: number;
  readonly lastFrameStart: number;
  readonly fragment?: {
    readonly contentStart: number;
    readonly endsInput: boolean;
    readonly endsMessage: boolean;
  };
}
