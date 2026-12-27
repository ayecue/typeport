import {
  type AggregationTemporality,
  InMemoryMetricExporter,
  PeriodicExportingMetricReader
} from '@opentelemetry/sdk-metrics';
import { MetricSample } from './sample.js';

const EXPORT_INTERVAL_MS = 3_600_000;

export class MetricExport {
  readonly #exporter: InMemoryMetricExporter;
  readonly reader: PeriodicExportingMetricReader;

  constructor(temporality: AggregationTemporality) {
    this.#exporter = new InMemoryMetricExporter(temporality);
    this.reader = new PeriodicExportingMetricReader({
      exporter: this.#exporter,
      exportIntervalMillis: EXPORT_INTERVAL_MS
    });
  }

  async collect(): Promise<MetricSample> {
    this.#exporter.reset();
    await this.reader.forceFlush();

    const scopes = this.#exporter.getMetrics().flatMap(({ scopeMetrics }) => scopeMetrics);

    return new MetricSample(
      scopes.map(({ scope }) => scope.name),
      scopes.flatMap(({ metrics }) => metrics)
    );
  }
}
