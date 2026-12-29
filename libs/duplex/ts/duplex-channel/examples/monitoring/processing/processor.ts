import type { LogEvent } from '@typeport/duplex-event-log';
import type { DetachedBatch } from '../batch/index.js';
import type { DetachedTransportSample } from '../batch/transport-sample.js';
import type { ProcessedBatch } from './result.js';
import type { TransportRate } from './rate.js';

/**
 * Calculates rates and formats log records. Every sample carries its previous counters, so the processor retains no state
 * per registration. The worker loads this file directly: import only types.
 */
export class BatchProcessor {
  processBatch(batch: DetachedBatch): ProcessedBatch {
    const { ownerId, sequence } = batch;
    const rates: TransportRate[] = [];
    const logLines: string[] = [];

    for (const sample of batch.transports) {
      const rate = this.#computeRate(ownerId, sample);

      if (rate !== undefined) rates.push(rate);
      for (const event of sample.events) logLines.push(this.#formatEvent(ownerId, sample.localId, event));
    }

    return { ownerId, sequence, rates, logLines };
  }

  #computeRate(ownerId: number, sample: DetachedTransportSample): TransportRate | undefined {
    const { localId, sampleAgeMs, metrics, previous } = sample;

    if (metrics === undefined) return undefined;

    const canCompute = previous !== undefined && sampleAgeMs > 0 && !metrics.isSaturated && !previous.isSaturated;
    const compute = (current: number, earlier: number | undefined): number | undefined =>
      canCompute && earlier !== undefined ? ((current - earlier) * 1000) / sampleAgeMs : undefined;

    return {
      ownerId,
      localId,
      transport: metrics.transport,
      sampleAgeMs,
      recordsReceivedPerSecond: compute(metrics.recordsReceived, previous?.recordsReceived),
      bytesReceivedPerSecond: compute(metrics.bytesReceived, previous?.bytesReceived),
      recordsSubmittedPerSecond: compute(metrics.recordsSubmitted, previous?.recordsSubmitted),
      bytesSubmittedPerSecond: compute(metrics.bytesSubmitted, previous?.bytesSubmitted)
    };
  }

  #formatEvent(ownerId: number, localId: number, event: LogEvent): string {
    return JSON.stringify({
      ownerId,
      localId,
      sequence: event.sequence,
      level: event.level,
      kind: event.kind,
      transport: event.transport,
      channel: event.channel,
      role: event.role,
      sessionSequence: event.sessionSequence,
      handshakeState: event.handshakeState,
      reason: event.reason,
      failureCategory: event.failureCategory,
      coreVersion: event.coreVersion,
      protocolVersion: event.protocolVersion
    });
  }
}
