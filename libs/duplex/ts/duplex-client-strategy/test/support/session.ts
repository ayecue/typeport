import type { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '@typeport/duplex-test-support/harness/delivery';

import { Position } from '@typeport/duplex-test-support/fixtures/tracking.client';

export function createClientSenderProbe<R extends Role>(role: R) {
  return new DeliverySenderProbe<typeof Position, R>(role);
}
