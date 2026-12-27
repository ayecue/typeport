import { SampleState } from '@typeport/duplex-transport/observation';
import { Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { createDetachedChannelMetrics } from './support/detached.js';

describe('detached channel metrics', () => {
  it('should report detached channel metrics when weak reference expires without end', () => {
    const { state, reader } = createDetachedChannelMetrics('calculator', Role.Client);

    state.recordSessionStart();
    state.recordOverloadReturn();

    const snapshot = reader.read();

    expect(snapshot.state).toBe(SampleState.Detached);
    expect(snapshot.sessionsStarted).toBe(1);
    expect(snapshot.overloadReturns).toBe(1);
    expect(snapshot.handshakeState).toBeUndefined();
    expect(snapshot.closeReason).toBeUndefined();
    expect(reader.readDetailed()).toEqual(snapshot);
  });
});
