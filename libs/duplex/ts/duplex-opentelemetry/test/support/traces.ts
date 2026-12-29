import type { Tracer } from '@opentelemetry/api';
import { InMemorySpanExporter, SimpleSpanProcessor, TracerProvider, type ReadableSpan } from '@opentelemetry/sdk-trace';
import { onTestFinished } from 'vitest';
import { SCOPE_NAME } from '../../src/index.js';

export class TraceCapture {
  readonly #exporter = new InMemorySpanExporter();
  readonly tracer: Tracer;

  constructor() {
    const provider = new TracerProvider({ spanProcessors: [new SimpleSpanProcessor({ exporter: this.#exporter })] });

    this.tracer = provider.getTracer(SCOPE_NAME);
    onTestFinished(() => provider.shutdown());
  }

  readonly listSpans = (): ReadableSpan[] => this.#exporter.getFinishedSpans();
}
