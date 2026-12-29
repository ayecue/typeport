import { SampleState } from '@typeport/duplex-transport/observation';
import { describe, expect, it } from 'vitest';

import { createDetachedTransportMetrics } from './support/detached.js';

describe('detached transport metrics', () => {
  it('should report detached when weak gauge source expires without end and track saturation', () => {
    const { state, reader } = createDetachedTransportMetrics();

    state.recordReceival(100);
    state.recordSubmit(50);

    const detached = reader.read();

    expect(detached.state).toBe(SampleState.Detached);
    expect(detached.endReason).toBeUndefined();
    expect(detached.failureCategory).toBeUndefined();
    expect(detached.recordsReceived).toBe(1);
    expect(detached.bytesReceived).toBe(100);
    expect(detached.recordsSubmitted).toBe(1);
    expect(detached.bytesSubmitted).toBe(50);
    expect(detached.orderedBytes).toBeUndefined();
    expect(detached.isSaturated).toBe(false);

    state.recordReceival(Number.MAX_SAFE_INTEGER);

    const saturated = reader.read();

    expect(saturated.bytesReceived).toBe(Number.MAX_SAFE_INTEGER);
    expect(saturated.isSaturated).toBe(true);
  });
});
