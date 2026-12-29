import { ProviderSession } from '@typeport/duplex-provider-strategy';
import { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '@typeport/duplex-test-support/harness/delivery';

import { Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';

export const snapshotOptions = { limits: { keys: 8, bytes: 4096, updateBytes: 512 }, maxAge: 100, interval: 10 };

export function createSessionWithProbe(): {
  probe: DeliverySenderProbe<typeof Status>;
  session: ProviderSession<typeof Status>;
} {
  const probe = new DeliverySenderProbe<typeof Status, Role.Provider>(Role.Provider);

  return { probe, session: new ProviderSession(probe) };
}
