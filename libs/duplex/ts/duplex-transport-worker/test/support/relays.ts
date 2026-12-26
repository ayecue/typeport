import { ErrorCode, Role } from '@typeport/duplex-core';
import { Relay } from '@typeport/duplex-relay';
import { expect, onTestFinished, vi } from 'vitest';

import { createDriver, declareRelay, startTransport } from './attach.js';

/** Two relays, of which the first throws after it closes. */
export function createRelays() {
  const { port1, port2 } = new MessageChannel();
  const transport = startTransport(createDriver(port1));
  const closeFirst = vi.fn(() => {
    throw new Error('relay close failed');
  });

  onTestFinished(() => {
    port1.close();
    port2.close();
  });

  const relays = [1, 2].map((channelId) => declareRelay(transport, channelId, Role.Client));
  const first = relays[0]!;
  const owner = first.owner!;

  relays[0] = {
    ...first,
    owner: {
      close(reason) {
        owner.close(reason);
        closeFirst();
      }
    }
  };

  const verifyReleased = () => {
    expect(closeFirst).toHaveBeenCalledOnce();
    for (const { channelId } of relays) {
      const replacement = Relay.attach(transport, channelId, Role.Client);

      replacement.close(ErrorCode.ClosedChannel);
      replacement.port.close();
    }
  };

  return { relays, verifyReleased };
}
