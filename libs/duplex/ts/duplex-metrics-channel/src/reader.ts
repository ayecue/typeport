import type { ChannelGaugeSource } from '@typeport/duplex-channel/observation';
import type { ChannelMetrics } from './snapshot.js';
import type { ChannelMetricsState } from './state.js';

/** Non-owning reader for a channel's metrics. Holds only bounded scalar state and a weak gauge reference. */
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

  /** Detailed sample that scans active exchanges proportionally to their count to compute `waitingForCredit`. */
  readDetailed(): ChannelMetrics {
    return this.#readSnapshot(true);
  }

  #readSnapshot(includeExchangeScan: boolean): ChannelMetrics {
    const state = this.#state;

    if (state.state !== 'live') return state.createSnapshot(undefined);

    const source = this.#gaugeSource.deref();

    return state.createSnapshot(source?.readGauges(includeExchangeScan));
  }
}
