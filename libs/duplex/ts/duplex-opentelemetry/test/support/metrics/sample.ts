import type { MetricData } from '@opentelemetry/sdk-metrics';
import { SCOPE_NAME } from '../../../src/index.js';

export class MetricSample {
  readonly scopes: readonly string[];
  readonly #metrics: readonly MetricData[];

  constructor(scopes: readonly string[], metrics: readonly MetricData[]) {
    this.scopes = scopes;
    this.#metrics = metrics;
  }

  get names(): string[] {
    return this.#metrics.map(({ descriptor }) => descriptor.name).sort();
  }

  find(name: string): MetricData | undefined {
    return this.#metrics.find(({ descriptor }) => descriptor.name === `${SCOPE_NAME}.${name}`);
  }

  getPoints(name: string): { value: unknown; attributes: unknown }[] {
    return (this.find(name)?.dataPoints ?? []).map(({ value, attributes }) => ({ value, attributes }));
  }

  getValues(name: string): unknown[] {
    return this.getPoints(name).map(({ value }) => value);
  }
}
