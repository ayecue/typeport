import { describe, expect, it } from 'vitest';

import { listImports } from '../support/imports.js';

describe('the imports of the dispatch modules', () => {
  it('should_reach_only_the_dispatch_hub_and_scheduler_modules', () => {
    expect(listImports('dispatch/transport.ts')).toEqual(
      [
        'fifo.ts',
        'hub/cycle.ts',
        'hub/runtime.ts',
        'scheduler/contract.ts',
        'dispatch/endpoint.ts',
        'dispatch/order/entry.ts',
        'dispatch/order/fragments.ts',
        'dispatch/order/mark.ts',
        'dispatch/pressure.ts',
        'dispatch/queue.ts',
        'dispatch/transport.ts'
      ].sort()
    );
  });

  it('should_not_reach_the_hub_from_the_scheduler_or_the_transport_from_the_hub', () => {
    expect(listImports('scheduler/runtime.ts')).toEqual(['scheduler/contract.ts', 'scheduler/runtime.ts']);
    expect(listImports('scheduler/deadline.ts')).toEqual(['scheduler/contract.ts', 'scheduler/deadline.ts']);
    expect(listImports('hub/runtime.ts')).toEqual(['fifo.ts', 'hub/cycle.ts', 'hub/runtime.ts']);
  });
});
