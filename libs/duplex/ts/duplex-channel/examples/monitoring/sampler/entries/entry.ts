import type { Registration } from '../registration.js';

export interface SampledEntry<Sample> {
  readonly registration: Registration;
  /** Final sampling still has data to export for this entry. Always true before it begins. */
  readonly isPending: boolean;
  /** The source has ended and everything it recorded was captured. */
  readonly isRetired: boolean;
  readonly hasFinalSample: boolean;
  readonly unreadEvents: number;
  beginFinalSampling(): void;
  capture(sampleTimeMs: number): Sample;
}
