import type { Channel, ConnectionState } from '@typeport/duplex-channel';
import type { Protocol, PeerOf } from '@typeport/duplex-core';
import { defineObservation, type ChannelMetricsFactory } from '@typeport/duplex-channel/observation';
import { ChannelMetricsReader } from './reader.js';
import { ChannelMetricsState } from './state.js';

const readers = new WeakMap<object, ChannelMetricsReader>();

export const collectChannelMetrics: ChannelMetricsFactory = defineObservation(
  'channel',
  (owner, source, channel, role) => {
    const state = new ChannelMetricsState(channel, role);

    readers.set(owner, new ChannelMetricsReader(state, new WeakRef(source)));

    return state;
  }
);

export function getChannelMetrics<P extends Protocol, L extends PeerOf<P>, State extends ConnectionState>(
  channel: Channel<P, L, State>
): ChannelMetricsReader | undefined {
  return readers.get(channel);
}
