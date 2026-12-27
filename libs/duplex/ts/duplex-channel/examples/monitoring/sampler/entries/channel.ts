import { SampleState } from '@typeport/duplex-transport/observation';
import type { ChannelMetricsReader } from '@typeport/duplex-metrics-channel';

import type { DetachedChannelSample } from '../../batch/channel-sample.js';
import type { Registration } from '../registration.js';
import type { SampledEntry } from './entry.js';

export class ChannelEntry implements SampledEntry<DetachedChannelSample> {
  readonly registration: Registration;
  readonly unreadEvents = 0;
  readonly #reader: ChannelMetricsReader;
  readonly #isDetailed: boolean;
  #lastSampleTimeMs: number | undefined;
  #isFinalSampling = false;
  #hasFinalSample = false;
  #isRetired = false;

  constructor(registration: Registration, reader: ChannelMetricsReader, isDetailed: boolean) {
    this.registration = registration;
    this.#reader = reader;
    this.#isDetailed = isDetailed;
  }

  get isPending(): boolean {
    return !this.#hasFinalSample;
  }

  get isRetired(): boolean {
    return this.#isRetired;
  }

  get hasFinalSample(): boolean {
    return this.#hasFinalSample;
  }

  beginFinalSampling(): void {
    this.#isFinalSampling = true;
  }

  capture(sampleTimeMs: number): DetachedChannelSample {
    const sampleAgeMs = Math.max(0, sampleTimeMs - (this.#lastSampleTimeMs ?? sampleTimeMs));
    const metrics = this.#isDetailed ? this.#reader.readDetailed() : this.#reader.read();

    this.#lastSampleTimeMs = sampleTimeMs;
    this.#hasFinalSample = this.#isFinalSampling;
    this.#isRetired = metrics.state === SampleState.End || metrics.state === SampleState.Detached;

    return { localId: this.registration.localId, sampleAgeMs, metrics };
  }
}
