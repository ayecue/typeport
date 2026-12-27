import { ClientSession } from '@typeport/duplex-client-strategy';
import { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '../../../duplex-strategy/test/support/delivery.js';

import { Position } from '../../../duplex-channel/test/tracking.client.generated.js';

export const snapshotOptions = { limits: { keys: 8, bytes: 4096, updateBytes: 512 }, maxAge: 100, interval: 10 };

export function createSessionWithProbe(): {
  probe: DeliverySenderProbe<typeof Position>;
  session: ClientSession<typeof Position>;
} {
  const probe = new DeliverySenderProbe<typeof Position, Role.Client>(Role.Client);

  return { probe, session: new ClientSession(probe) };
}
