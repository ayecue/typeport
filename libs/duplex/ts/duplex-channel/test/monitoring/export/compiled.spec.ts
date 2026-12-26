import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';

import type { ProcessedBatch } from '../../../examples/monitoring/processing/processed.js';
import { CompiledExamples } from '../../support/compiled-examples.js';
import { ExportSetup } from '../../support/export.js';

describe('Node worker sink compiled to JavaScript', () => {
  let examples: CompiledExamples;

  beforeAll(async () => {
    examples = await CompiledExamples.compile();
  });

  afterAll(async () => {
    await examples.remove();
  });

  it('should_process_batches_on_its_compiled_worker', async () => {
    const { NodeWorkerExportSink } = await examples.importModule<
      typeof import('../../../examples/monitoring/sinks/worker/sink.js')
    >('monitoring/sinks/worker/sink.js');
    const processed: ProcessedBatch[] = [];
    const sink = new NodeWorkerExportSink({ onProcessed: (batch) => processed.push(batch) });

    try {
      const sampler = ExportSetup.createManualSampler(sink);

      sampler.registerTransportReaders(undefined, ExportSetup.createLog(2).reader);
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(sink.getStatistics().inFlightSlots).toBe(0));
      expect(sink.getStatistics()).toMatchObject({ completedBatches: 1, isFailed: false });
      expect(processed[0]!.logLines).toHaveLength(2);
    } finally {
      await sink.stop(1000);
    }
  });
});
