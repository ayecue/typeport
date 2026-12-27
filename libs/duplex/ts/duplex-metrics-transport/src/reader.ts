import { SampleState, type TransportGaugeSource } from '@typeport/duplex-transport/observation';
import type { TransportMetrics } from './snapshot.js';
import type { TransportMetricsState } from './state.js';

/** Non-owning reader for a transport's metrics. Stores only bounded scalar state and a weak gauge reference. */
export class MetricsReader {
  readonly #state: TransportMetricsState;
  readonly #gaugeSource: WeakRef<TransportGaugeSource>;

  constructor(state: TransportMetricsState, gaugeSource: WeakRef<TransportGaugeSource>) {
    this.#state = state;
    this.#gaugeSource = gaugeSource;
  }

  read(): TransportMetrics {
    const state = this.#state;

    if (state.state !== SampleState.Live) return state.createSnapshot(undefined);

    const source = this.#gaugeSource.deref();

    return state.createSnapshot(source?.readGauges());
  }
}
