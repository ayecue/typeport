import type { ChannelObserver } from '@typeport/duplex-channel/observation';
import type { Role } from '@typeport/duplex-core';
import { ChannelMetricsReader } from '../../src/reader.js';
import { ChannelMetricsState } from '../../src/state.js';

/** Simulate a collected gauge source without waiting for garbage collection. */
export function createDetachedChannelMetrics(
  channel: string,
  role: Role
): { state: ChannelObserver; reader: ChannelMetricsReader } {
  const state = new ChannelMetricsState(channel, role);
  const reader = new ChannelMetricsReader(state, { deref: () => undefined, [Symbol.toStringTag]: 'WeakRef' });

  return { state, reader };
}
