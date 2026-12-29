import { ValueType, type BatchObservableResult, type Meter, type Observable } from '@opentelemetry/api';
import type { Role } from '@typeport/duplex-core';
import { SampleState } from '@typeport/duplex-metrics-transport';
import { Names, ROLE_ATTRIBUTE, SCOPE_NAME } from '../names.js';
import { InstrumentUnit, InstrumentKind, type InstrumentTable } from './instruments.js';
import { ValueContainer } from './container.js';

const MIN_RELEASE_THRESHOLD = 64;

export interface MetricObservation {
  /** The last registration collects the final counts and stops observing the reader. */
  dispose(): void;
}

export type FieldSnapshot<Field extends string> = Readonly<Record<Field, number | boolean | undefined>> & {
  readonly state: SampleState;
  readonly role?: Role;
};

/**
 * Combines the readers of one meter. Observations with equal attributes overwrite each other in the SDK, so readers
 * must share one callback, and counts of ended readers must stay in the totals.
 */
export class MetricCollection<Reader extends object, Field extends string> {
  readonly #read: (reader: Reader) => FieldSnapshot<Field>;
  readonly #counters: readonly Field[];
  readonly #gauges: readonly Field[];
  readonly #instruments: ReadonlyMap<Field, Observable>;
  readonly #readers = new Map<Reader, { registrations: number }>();
  readonly #previousCounts = new WeakMap<Reader, Map<Field, number>>();
  readonly #containers = new Map<Role | undefined, ValueContainer<Field>>();
  #releaseThreshold = MIN_RELEASE_THRESHOLD;

  constructor(
    meter: Meter,
    group: string,
    table: InstrumentTable<Field>,
    read: (reader: Reader) => FieldSnapshot<Field>
  ) {
    const fields = Object.keys(table) as Field[];

    this.#read = read;
    this.#counters = fields.filter((field) => table[field].kind === InstrumentKind.Counter);
    this.#gauges = fields.filter((field) => table[field].kind === InstrumentKind.Gauge);
    this.#instruments = new Map(
      fields.map((field) => {
        const { kind, unit, description } = table[field];
        const name = `${SCOPE_NAME}.${group}.${table[field].name ?? Names.toSnakeCase(field)}`;
        const options = { unit: unit === InstrumentUnit.Bytes ? 'By' : '1', description, valueType: ValueType.INT };

        return [
          field,
          kind === InstrumentKind.Counter
            ? meter.createObservableCounter(name, options)
            : meter.createObservableGauge(name, options)
        ];
      })
    );
    meter.addBatchObservableCallback((result) => this.#collect(result), [...this.#instruments.values()]);
  }

  observe(reader: Reader): MetricObservation {
    // Without an SDK no collection runs, so ended readers would accumulate.
    if (this.#readers.size >= this.#releaseThreshold) this.#releaseEndedReaders();

    const entry = this.#readers.get(reader) ?? { registrations: 0 };
    let active = true;

    entry.registrations++;
    this.#readers.set(reader, entry);

    return {
      dispose: () => {
        if (!active || this.#readers.get(reader) !== entry) return;
        active = false;
        if (--entry.registrations !== 0) return;
        this.#readers.delete(reader);
        this.#updateCounters(reader, this.#read(reader));
      }
    };
  }

  #collect(result: BatchObservableResult): void {
    for (const container of this.#containers.values()) container.resetGauges();

    for (const reader of this.#readers.keys()) {
      const snapshot = this.#updateReader(reader);

      // After teardown starts, the snapshot retains earlier gauges that no longer describe current occupancy.
      if (snapshot.state !== SampleState.Live) continue;

      const container = this.#getContainer(snapshot.role);

      for (const field of this.#gauges) {
        const value = snapshot[field];

        if (value === undefined) continue;
        container.addToGauge(field, Number(value));
      }
    }

    for (const container of this.#containers.values()) container.report(result, this.#instruments);
  }

  #releaseEndedReaders(): void {
    for (const reader of this.#readers.keys()) this.#updateReader(reader);
    this.#releaseThreshold = Math.max(MIN_RELEASE_THRESHOLD, this.#readers.size * 2);
  }

  #updateReader(reader: Reader): FieldSnapshot<Field> {
    const snapshot = this.#read(reader);

    this.#updateCounters(reader, snapshot);
    if (snapshot.state === SampleState.End || snapshot.state === SampleState.Detached) this.#readers.delete(reader);

    return snapshot;
  }

  #updateCounters(reader: Reader, snapshot: FieldSnapshot<Field>): void {
    const container = this.#getContainer(snapshot.role);
    let previousCounts = this.#previousCounts.get(reader);

    if (previousCounts === undefined) {
      previousCounts = new Map();
      this.#previousCounts.set(reader, previousCounts);
    }

    for (const field of this.#counters) {
      const count = snapshot[field];

      if (typeof count !== 'number') continue;
      container.addToCounter(field, count - (previousCounts.get(field) ?? 0));
      previousCounts.set(field, count);
    }
  }

  #getContainer(role: Role | undefined): ValueContainer<Field> {
    let container = this.#containers.get(role);

    if (container === undefined) {
      container = new ValueContainer(role === undefined ? {} : { [ROLE_ATTRIBUTE]: Names.getRoleName(role) });
      this.#containers.set(role, container);
    }

    return container;
  }
}
