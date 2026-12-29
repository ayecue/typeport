import type { Meter } from '@opentelemetry/api';
import { AggregationTemporality, MeterProvider } from '@opentelemetry/sdk-metrics';
import { onTestFinished } from 'vitest';
import { SCOPE_NAME } from '../../../src/index.js';
import { MetricExport } from './export.js';

export class MetricCapture {
  readonly cumulative = new MetricExport(AggregationTemporality.CUMULATIVE);
  readonly delta = new MetricExport(AggregationTemporality.DELTA);
  readonly meter: Meter;

  constructor() {
    const provider = new MeterProvider({ readers: [this.cumulative.reader, this.delta.reader] });

    this.meter = provider.getMeter(SCOPE_NAME);
    onTestFinished(() => provider.shutdown());
  }
}
