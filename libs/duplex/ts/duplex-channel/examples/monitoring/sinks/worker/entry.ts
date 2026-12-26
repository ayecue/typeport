import { extname } from 'node:path';
import { parentPort } from 'node:worker_threads';

import type { WorkerRequest } from './request.js';
import type { WorkerResponse } from './response.js';

if (parentPort === null) throw new Error('the export entry runs on a worker thread only');

const port = parentPort;
// Node strips the types of this file without resolving a `.js` import to its `.ts` source.
const { BatchProcessor } = (await import(
  new URL(`../../processing/processor${extname(import.meta.url)}`, import.meta.url).href
)) as typeof import('../../processing/processor.js');
const processor = new BatchProcessor();

function respond({ slotId, batch, returnsProcessed, simulateFailure }: WorkerRequest): void {
  try {
    if (simulateFailure) throw new Error('simulated export failure');

    const processed = processor.processBatch(batch);
    const response: WorkerResponse = returnsProcessed ? { slotId, ok: true, processed } : { slotId, ok: true };

    port.postMessage(response);
  } catch {
    port.postMessage({ slotId, ok: false } satisfies WorkerResponse);
  }
}

port.on('message', (request: WorkerRequest) => {
  if (request.simulateDelayMs > 0) setTimeout(respond, request.simulateDelayMs, request);
  else respond(request);
});
