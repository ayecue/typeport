import { describe, expect, it, vi } from 'vitest';

import type { ProcessedBatch } from '../../../examples/monitoring/processing/result.js';
import { NodeWorkerExportSink } from '../../../examples/monitoring/sinks/worker/sink.js';
import { ExportSetup } from '../../support/export.js';

describe('Node worker sink', () => {
  it('should contain an exception from the result callback and release its slot', async () => {
    let calls = 0;
    const sink = new NodeWorkerExportSink({
      onAfterProcess: () => {
        if (++calls === 1) throw new Error('the application callback failed');
      }
    });

    try {
      const sampler = ExportSetup.createManualSampler(sink);

      sampler.registerTransport(ExportSetup.createTransport());
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(sink.getStatistics().inFlightSlots).toBe(0));
      expect(sink.getStatistics()).toMatchObject({
        completedBatches: 0,
        exportFailures: 1,
        discardedBatches: 1,
        isFailed: false
      });
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(sink.getStatistics().completedBatches).toBe(1));
    } finally {
      await sink.stop(1000);
    }
  });

  it('should format batches on the worker only', async () => {
    const result: ProcessedBatch[] = [];
    const sink = new NodeWorkerExportSink({ onAfterProcess: (batch) => result.push(batch) });
    const stringify = vi.spyOn(JSON, 'stringify');

    try {
      const sampler = ExportSetup.createManualSampler(sink);

      sampler.registerTransportReaders(undefined, ExportSetup.createLog(2).reader);
      sampler.sampleNow();
      expect(stringify).not.toHaveBeenCalled();
      await vi.waitFor(() => expect(result).toHaveLength(1));
      expect(result[0]!.logLines).toHaveLength(2);
    } finally {
      stringify.mockRestore();
      await sink.stop(1000);
    }
  });

  it('should finish a submitted batch before the deadline', async () => {
    const sink = new NodeWorkerExportSink({ simulateDelayMs: 20 });
    const sampler = ExportSetup.createManualSampler(sink);

    sampler.registerTransport(ExportSetup.createTransport());
    sampler.sampleNow();
    await sink.stop(10_000);
    expect(sink.getStatistics()).toMatchObject({ completedBatches: 1, discardedBatches: 0, isFailed: false });
  });

  it('should discard a batch that outlasts the deadline', async () => {
    const sink = new NodeWorkerExportSink({ simulateDelayMs: 60_000 });
    const sampler = ExportSetup.createManualSampler(sink);

    sampler.registerTransport(ExportSetup.createTransport());
    sampler.sampleNow();
    await sink.stop(20);
    expect(sink.getStatistics()).toMatchObject({ completedBatches: 0, discardedBatches: 1, inFlightSlots: 0 });
  });
});
