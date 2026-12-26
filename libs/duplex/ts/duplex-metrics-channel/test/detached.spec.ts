import { Role } from '@typeport/duplex-core';
import { expect, it } from 'vitest';

import { createDetachedChannelMetrics } from './support/detached.js';

it('should_report_detached_channel_metrics_when_weak_reference_expires_without_end', () => {
  const { state, reader } = createDetachedChannelMetrics('calculator', Role.Client);

  state.recordSessionStarted();
  state.recordOverloadReturn();

  const snapshot = reader.read();

  expect(snapshot.state).toBe('detached');
  expect(snapshot.sessionsStarted).toBe(1);
  expect(snapshot.overloadReturns).toBe(1);
  expect(snapshot.openingState).toBeUndefined();
  expect(snapshot.closeReason).toBeUndefined();
  expect(reader.readDetailed()).toEqual(snapshot);
});
