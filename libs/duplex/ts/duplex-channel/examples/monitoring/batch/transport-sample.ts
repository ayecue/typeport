import type { TransportMetrics } from '@typeport/duplex-metrics-transport';
import type { LogEvent, TransportEnd } from '@typeport/duplex-event-log';

import type { TransportCounterSnapshot } from './counters.js';

export interface DetachedTransportSample {
  readonly localId: number;
  /** The time since the previous sample of the same registration, 0 for its first one. */
  readonly sampleAgeMs: number;
  readonly metrics: TransportMetrics | undefined;
  readonly previous: TransportCounterSnapshot | undefined;
  readonly events: readonly LogEvent[];
  readonly lostEvents: number;
  readonly endDetails: TransportEnd | undefined;
}
