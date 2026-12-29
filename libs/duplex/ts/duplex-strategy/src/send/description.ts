import type { Bundle } from '../ordered/bundle.js';

export interface SendDescription {
  readonly messageId: number;
  readonly prompt: boolean;
  readonly bundle: Bundle;
  readonly bodyLimit: number;
}

export interface SendSession {
  readonly major: number;
  readonly minor: number;
  readonly native: boolean;
}
