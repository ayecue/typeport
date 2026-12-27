import type { Attributes, BatchObservableResult, Observable } from '@opentelemetry/api';

/** Values of all readers that share the same attributes. */
export class ValueContainer<Field extends string> {
  readonly #attributes: Attributes;
  readonly #counters = new Map<Field, number>();
  readonly #gauges = new Map<Field, number>();

  constructor(attributes: Attributes) {
    this.#attributes = attributes;
  }

  addToCounter(field: Field, delta: number): void {
    this.#counters.set(field, (this.#counters.get(field) ?? 0) + delta);
  }

  addToGauge(field: Field, value: number): void {
    this.#gauges.set(field, (this.#gauges.get(field) ?? 0) + value);
  }

  resetGauges(): void {
    // A cumulative SDK retains the previous observation when a series disappears.
    for (const field of this.#gauges.keys()) this.#gauges.set(field, 0);
  }

  report(result: BatchObservableResult, instruments: ReadonlyMap<Field, Observable>): void {
    for (const values of [this.#counters, this.#gauges])
      for (const [field, value] of values) result.observe(instruments.get(field)!, value, this.#attributes);
  }
}
