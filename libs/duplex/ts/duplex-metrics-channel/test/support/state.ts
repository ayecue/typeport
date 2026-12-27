import { HandshakeState } from '@typeport/duplex-transport';
import { Role } from '@typeport/duplex-core';
import type { ChannelGauges, ChannelGaugeSource } from '@typeport/duplex-channel/observation';
import { vi } from 'vitest';

import { ChannelMetricsReader } from '../../src/reader.js';
import { ChannelMetricsState } from '../../src/state.js';

export function createGauges(overrides: Partial<ChannelGauges> = {}): ChannelGauges {
  return {
    handshakeState: HandshakeState.InFlight,
    preconnectionMessages: 4,
    outboundRequests: 5,
    inboundRequests: 6,
    awaitingCredit: 7,
    ...overrides
  };
}

export function createChannelMetricsProbe(
  options: {
    channel?: string;
    role?: Role;
    gauges?: ChannelGauges;
    reachable?: boolean;
  } = {}
) {
  let gauges = options.gauges ?? createGauges();
  let reachable = options.reachable ?? true;
  const readGauges = vi.fn((_includeExchangeScan: boolean): ChannelGauges => gauges);
  const source: ChannelGaugeSource = { readGauges };
  const deref = vi.fn((): ChannelGaugeSource | undefined => (reachable ? source : undefined));
  const state = new ChannelMetricsState(options.channel ?? 'calculator', options.role ?? Role.Client);
  const reader = new ChannelMetricsReader(state, {
    deref,
    [Symbol.toStringTag]: 'WeakRef'
  });

  return {
    state,
    reader,
    readGauges,
    deref,
    setGauges(next: ChannelGauges): void {
      gauges = next;
    },
    setReachable(next: boolean): void {
      reachable = next;
    }
  };
}
