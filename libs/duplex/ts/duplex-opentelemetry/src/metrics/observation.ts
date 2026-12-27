import type { Meter } from '@opentelemetry/api';
import type { ChannelMetricsReader } from '@typeport/duplex-metrics-channel';
import type { MetricsReader } from '@typeport/duplex-metrics-transport';
import { MetricCollection, type FieldSnapshot, type MetricObservation } from './collection.js';
import {
  CHANNEL_INSTRUMENTS,
  TRANSPORT_INSTRUMENTS,
  type ChannelField,
  type InstrumentTable,
  type TransportField
} from './instruments.js';

class MetricRegistry<Reader extends object, Field extends string> {
  readonly #collections = new WeakMap<Meter, MetricCollection<Reader, Field>>();
  readonly #group: string;
  readonly #instruments: InstrumentTable<Field>;
  readonly #read: (reader: Reader) => FieldSnapshot<Field>;

  constructor(group: string, instruments: InstrumentTable<Field>, read: (reader: Reader) => FieldSnapshot<Field>) {
    this.#group = group;
    this.#instruments = instruments;
    this.#read = read;
  }

  readonly observe = (meter: Meter, reader: Reader): MetricObservation => {
    let collection = this.#collections.get(meter);

    if (collection === undefined) {
      collection = new MetricCollection(meter, this.#group, this.#instruments, this.#read);
      this.#collections.set(meter, collection);
    }

    return collection.observe(reader);
  };
}

const transports = new MetricRegistry<MetricsReader, TransportField>('transport', TRANSPORT_INSTRUMENTS, (reader) =>
  reader.read()
);
const channels = new MetricRegistry<ChannelMetricsReader, ChannelField>('channel', CHANNEL_INSTRUMENTS, (reader) =>
  reader.readDetailed()
);

/** Reads the transport whenever the meter's SDK collects, until the transport ends. */
export const observeTransportMetrics = transports.observe;

/** Reads the channel whenever the meter's SDK collects, until the channel ends. */
export const observeChannelMetrics = channels.observe;
