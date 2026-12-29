import { describe, expect, it } from 'vitest';

import { listImports } from '../support/imports.js';

describe('the imports of the dispatch modules', () => {
  it('should reach only the dispatch hub and scheduler modules', () => {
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

  it('should not reach the hub from the scheduler or the transport from the hub', () => {
    expect(listImports('scheduler/runtime.ts')).toEqual(['scheduler/contract.ts', 'scheduler/runtime.ts']);
    expect(listImports('scheduler/deadline.ts')).toEqual(['scheduler/contract.ts', 'scheduler/deadline.ts']);
    expect(listImports('hub/runtime.ts')).toEqual(['fifo.ts', 'hub/cycle.ts', 'hub/runtime.ts']);
  });
});
