import { startTransport } from '../support/transport.js';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import * as client from '../calculator.client.generated.js';
import { MemoryDriver, NO_CHECKS, restoreMocksAndTimers, settle, zeroRandomValues } from '../support/channel.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('the hooks of a channel', () => {
  it('should run close hooks after channel cleanup', async () => {
    const transport = startTransport(new MemoryDriver());
    const user = new client.UserChannel(transport, NO_CHECKS);

    await settle();

    let reattachedChannel: client.UserChannel | undefined;

    user.subscribeClose(() => {
      reattachedChannel = new client.UserChannel(transport, NO_CHECKS);
    });
    user.close();
    expect(reattachedChannel).toBeInstanceOf(client.UserChannel);
  });
});
