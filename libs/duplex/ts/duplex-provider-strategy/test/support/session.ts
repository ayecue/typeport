import type { Role } from '@typeport/duplex-core';
import { DeliverySenderProbe } from '../../../duplex-strategy/test/support/delivery.js';

import { Status } from '../../../duplex-channel/test/tracking.provider.generated.js';

export function createProviderSenderProbe<R extends Role>(role: R) {
  return new DeliverySenderProbe<typeof Status, R>(role, 23, { major: 1, minor: 1, native: true }, 4096);
}
