import { SampleState } from '@typeport/duplex-transport/observation';
import type { ChannelGaugeSource } from '@typeport/duplex-channel/observation';
import type { ChannelMetrics } from './snapshot.js';
import type { ChannelMetricsState } from './state.js';

/** Non-owning reader for a channel's metrics. Stores only bounded scalar state and a weak gauge reference. */
export class ChannelMetricsReader {
  readonly #state: ChannelMetricsState;
  readonly #gaugeSource: WeakRef<ChannelGaugeSource>;

  constructor(state: ChannelMetricsState, gaugeSource: WeakRef<ChannelGaugeSource>) {
    this.#state = state;
    this.#gaugeSource = gaugeSource;
  }

  /** Constant-time sample omitting the active-exchange scan for blocked stream writers. */
  read(): ChannelMetrics {
    return this.#readSnapshot(false);
  }

  /** Detailed sample that scans active exchanges proportionally to their count to compute `awaitingCredit`. */
  readDetailed(): ChannelMetrics {
    return this.#readSnapshot(true);
  }

  #readSnapshot(includeExchangeScan: boolean): ChannelMetrics {
    const state = this.#state;

    if (state.state !== SampleState.Live) return state.createSnapshot(undefined);

    const source = this.#gaugeSource.deref();

    return state.createSnapshot(source?.readGauges(includeExchangeScan));
  }
}
