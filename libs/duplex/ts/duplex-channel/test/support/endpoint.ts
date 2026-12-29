import { onTestFinished } from 'vitest';

import { Transport } from '@typeport/duplex-transport';
import type { Role } from '@typeport/duplex-core';
import { EndpointRegistration, type InboundSlice } from '@typeport/duplex-transport/endpoint';
import { CHANNEL, MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';

export function createEndpointTransport(driver = new MemoryDriver(), scheduler = new TurnScheduler()) {
  const owner = Transport.prepare(driver, { scheduler });

  onTestFinished(owner.dispose);
  owner.start();

  function attach(role: Role, channelId: number = CHANNEL, receive: (input: InboundSlice) => void = () => {}) {
    const registration = new EndpointRegistration(owner.transport, { channel: 'calculator', channelId }, role);

    registration.attach({ receive, close: registration.detach, handleDisconnect: registration.detach });

    return registration;
  }

  return { attach, driver, scheduler, transport: owner.transport };
}
