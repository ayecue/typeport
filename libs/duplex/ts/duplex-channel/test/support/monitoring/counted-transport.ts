import { collectTransportMetrics, getTransportMetrics, type MetricsReader } from '@typeport/duplex-metrics-transport';
import type { Transport } from '@typeport/duplex-transport';
import { defineObservation, ObservationFactory, type TransportObserver } from '@typeport/duplex-transport/observation';
import { ExportSetup } from '../export.js';

/** A live transport that also counts records which a test reports without delivering them. */
export class CountedTransport {
  readonly metrics: MetricsReader;
  readonly #transport: Transport;
  #observer!: TransportObserver;

  constructor(bytesReceived: number) {
    const createObserver = ObservationFactory.resolve('transport', collectTransportMetrics)!;
    const metrics = defineObservation(
      'transport',
      (...options: Parameters<typeof createObserver>) => (this.#observer = createObserver(...options))
    );

    this.#transport = ExportSetup.createTransport({ metrics });
    this.metrics = getTransportMetrics(this.#transport)!;
    this.recordReceival(bytesReceived);
  }

  recordReceival(bytes: number): void {
    this.#observer.recordReceival(bytes);
  }
}
