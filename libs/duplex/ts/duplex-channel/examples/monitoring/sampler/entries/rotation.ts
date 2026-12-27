import type { Registration } from '../registration.js';
import type { SampledEntry } from './entry.js';

/** Captures a bounded group of entries at a time and continues after them in the next one. */
export class SampleRotation<Sample> {
  readonly #capacity: number;
  readonly #groupLimit: number;
  readonly #entries: SampledEntry<Sample>[] = [];
  #cursor = 0;

  constructor(capacity: number, groupLimit: number) {
    this.#capacity = capacity;
    this.#groupLimit = groupLimit;
  }

  get size(): number {
    return this.#entries.length;
  }

  get isFull(): boolean {
    return this.#entries.length >= this.#capacity;
  }

  get hasPending(): boolean {
    return this.#entries.some((entry) => entry.isPending);
  }

  get omittedSamples(): number {
    return this.#entries.filter((entry) => !entry.hasFinalSample).length;
  }

  get unreadEvents(): number {
    return this.#entries.reduce((sum, entry) => sum + entry.unreadEvents, 0);
  }

  add(entry: SampledEntry<Sample>): void {
    this.#entries.push(entry);
  }

  retire(registration: Registration): void {
    const index = this.#entries.findIndex((entry) => entry.registration === registration);

    if (index < 0) return;
    this.#entries.splice(index, 1);
    registration.retire();
    if (this.#cursor <= index) return;
    this.#cursor--;
  }

  disableAll(): void {
    for (const entry of this.#entries) entry.registration.disable();
    this.#entries.length = 0;
  }

  beginFinalSampling(): void {
    for (const entry of this.#entries) entry.beginFinalSampling();
  }

  capture(sampleTimeMs: number): Sample[] {
    const samples: Sample[] = [];

    for (
      let remainingEntries = this.#entries.length;
      remainingEntries > 0 && samples.length < this.#groupLimit;
      remainingEntries--
    ) {
      if (this.#cursor >= this.#entries.length) this.#cursor = 0;

      const entry = this.#entries[this.#cursor++]!;

      if (!entry.isPending) continue;
      samples.push(entry.capture(sampleTimeMs));
      if (!entry.isRetired) continue;
      this.retire(entry.registration);
    }

    return samples;
  }
}
