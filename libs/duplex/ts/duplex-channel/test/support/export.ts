import { startTransport } from './transport.js';
import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { onTestFinished } from 'vitest';
import type { DetachedBatch } from '../../examples/monitoring/batch/index.js';
import type { ProcessedBatch } from '../../examples/monitoring/processing/processed.js';
import type { SamplerOptions } from '../../examples/monitoring/sampler/options.js';
import { MonitoringSampler } from '../../examples/monitoring/sampler/index.js';
import type { CooperativeSinkOptions } from '../../examples/monitoring/sinks/cooperative/options.js';
import { CooperativeExportSink } from '../../examples/monitoring/sinks/cooperative/sink.js';
import type { ExportSink } from '../../examples/monitoring/sinks/sink.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Transport, type TransportOptions } from '@typeport/duplex-transport';
import { defineObservation, ObservationFactory, type TransportEventSink } from '@typeport/duplex-transport/observation';
import { MemoryDriver } from './channel.js';

/** A cooperative sink that keeps what it emits, with a clock that the test advances. */
export class ExportSetup {
  readonly batches: DetachedBatch[] = [];
  readonly processed: ProcessedBatch[] = [];
  readonly sink: CooperativeExportSink;
  now = 0;

  constructor(options: Omit<CooperativeSinkOptions, 'emit' | 'clock'> = {}) {
    this.sink = new CooperativeExportSink({
      ...options,
      clock: () => this.now,
      emit: (processed, batch) => {
        this.processed.push(processed);
        this.batches.push(batch);
      }
    });
  }

  createSampler(options: Partial<SamplerOptions> = {}): MonitoringSampler {
    return ExportSetup.createManualSampler(this.sink, { clock: () => this.now, ...options });
  }

  static createManualSampler(sink: ExportSink, options: Partial<SamplerOptions> = {}): MonitoringSampler {
    return new MonitoringSampler({ scheduleInterval: () => () => {}, ...options, sink });
  }

  static createTransport(options: TransportOptions = { metrics: collectTransportMetrics }): Transport {
    return startTransport(new MemoryDriver(), options);
  }

  static createLog(events: number, capacity = 64) {
    const createLog = ObservationFactory.resolve('events', createEventLog({ level: 'information', capacity }))!;
    let log!: TransportEventSink;
    const logging = defineObservation('events', (...args: Parameters<typeof createLog>) => (log = createLog(...args)));
    const owner = Transport.prepare(new MemoryDriver(), { logging });

    // Keep the log's owner live across sampling turns, even when the test keeps only the reader.
    onTestFinished(owner.dispose);
    ExportSetup.recordEvents(log, events);

    return { log, reader: takeLogReader(owner.transport)!, dispose: owner.dispose };
  }

  static recordEvents(log: TransportEventSink, count: number): void {
    const route = log.createRoute('calculator', Role.Client);

    for (let index = 0; index < count; index++) route.recordSessionEnded(ErrorCode.ClosedChannel);
  }
}
