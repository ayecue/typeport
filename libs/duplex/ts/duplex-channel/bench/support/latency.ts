import { createHistogram, type RecordableHistogram } from 'node:perf_hooks';
import type { Task } from 'tinybench';

export function getLatencies(task: Task): Float64Array {
  const { result } = task;

  if (result.state !== 'completed' || !result.latency.samples) throw new Error(`No samples for ${task.name}`);

  return Float64Array.from(result.latency.samples);
}

// Tinybench has no p95. Node's histograms also let us pool observations from different processes.
export function recordLatencies(samples: Float64Array, pool?: RecordableHistogram) {
  const histogram = createHistogram({ figures: 3 });

  for (const ms of samples) histogram.record(Math.max(1, Math.round(ms * 1e6)));
  pool?.add(histogram);

  return readPercentiles(histogram);
}

export function readPercentiles(histogram: RecordableHistogram) {
  if (!histogram.count) throw new Error('No latency samples');

  return {
    p50: histogram.percentile(50) / 1e6,
    p95: histogram.percentile(95) / 1e6,
    p99: histogram.percentile(99) / 1e6
  };
}
