import { Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { Transport } from '@typeport/duplex-transport';
import { RelayRegistration, type RelayListener } from '@typeport/duplex-transport/relay';
import { vi } from 'vitest';

import { CHANNEL, CONNECTION, createBatch, MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';

export function createListener(): RelayListener {
  return {
    activate: vi.fn(),
    updateTarget: vi.fn(),
    receive: vi.fn(),
    completeWrite: vi.fn(),
    close: vi.fn(),
    disconnect: vi.fn()
  };
}

export function createRegistration() {
  const driver = new MemoryDriver();
  const owner = Transport.prepare(driver, { metrics: collectTransportMetrics });
  const { transport } = owner;
  const listener = createListener();
  const registration = new RelayRegistration(transport, CHANNEL, Role.Provider);
  const batch = encode(createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Ping }));

  registration.start(listener);

  return { owner, transport, driver, listener, registration, batch };
}
