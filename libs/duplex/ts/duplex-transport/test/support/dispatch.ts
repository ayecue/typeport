import { vi } from 'vitest';

import { Hub } from '../../src/hub/runtime.js';
import type { EndpointDispatch } from '../../src/dispatch/endpoint.js';
import { WorkQueue, type Work } from '../../src/dispatch/queue.js';
import { TransportDispatch } from '../../src/dispatch/transport.js';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { CycleReads } from './work-queue.js';

export function createDispatch() {
  const scheduler = new TurnScheduler();
  const reads = new CycleReads();
  const requestCapacity = vi.fn<() => void>();
  const refreshCapacity = vi.fn<() => void>();
  const queue = new WorkQueue(scheduler, Hub.current, reads, requestCapacity);
  const transport = new TransportDispatch(queue, { refreshCapacity });
  const handled: string[] = [];
  const createWork = (name: string): Work => ({ proceed: () => handled.push(name) });

  return {
    scheduler,
    reads,
    requestCapacity,
    refreshCapacity,
    queue,
    transport,
    first: transport.register(),
    second: transport.register(),
    handled,
    createWork
  };
}

export function enqueueAll(endpoint: EndpointDispatch, work: Work, count: number): void {
  for (let index = 0; index < count; index++) endpoint.enqueue(work);
}
