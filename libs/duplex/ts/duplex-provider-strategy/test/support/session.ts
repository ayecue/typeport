import type { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '@typeport/duplex-test-support/harness/delivery';

import { Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';

export function createProviderSenderProbe<R extends Role>(role: R) {
  return new DeliverySenderProbe<typeof Status, R>(role, 23, { major: 1, minor: 1, native: true }, 4096);
}
