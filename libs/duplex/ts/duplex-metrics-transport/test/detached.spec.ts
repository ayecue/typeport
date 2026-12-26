import { expect, it } from 'vitest';

import { createDetachedTransportMetrics } from './support/detached.js';

it('should_report_detached_when_weak_gauge_source_expires_without_end_and_track_saturation', () => {
  const { state, reader } = createDetachedTransportMetrics();

  state.recordReceived(100);
  state.recordSubmitted(50);

  const detached = reader.read();

  expect(detached.state).toBe('detached');
  expect(detached.endReason).toBeUndefined();
  expect(detached.failureCategory).toBeUndefined();
  expect(detached.recordsReceived).toBe(1);
  expect(detached.bytesReceived).toBe(100);
  expect(detached.recordsSubmitted).toBe(1);
  expect(detached.bytesSubmitted).toBe(50);
  expect(detached.orderedBytes).toBeUndefined();
  expect(detached.isSaturated).toBe(false);

  state.recordReceived(Number.MAX_SAFE_INTEGER);

  const saturated = reader.read();

  expect(saturated.bytesReceived).toBe(Number.MAX_SAFE_INTEGER);
  expect(saturated.isSaturated).toBe(true);
});
