import type { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '../../../duplex-strategy/test/support/delivery.js';

import { Position } from '../../../duplex-channel/test/tracking.client.generated.js';

export function createClientSenderProbe<R extends Role>(role: R) {
  return new DeliverySenderProbe<typeof Position, R>(role);
}
