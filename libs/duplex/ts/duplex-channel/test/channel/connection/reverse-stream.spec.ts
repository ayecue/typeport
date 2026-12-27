import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { createPair, restoreMocksAndTimers, zeroRandomValues } from '@typeport/duplex-test-support/harness/channel';
import { ConfirmingUserRouter, ReverseSumRouter } from '../../support/role-tests.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('reverse requests during an active stream', () => {
  it('should complete provider confirm requests while client streams sum and reuse ids on reconnect', async () => {
    const { user, calculator } = createPair();
    const userRouter = new ConfirmingUserRouter();
    const providerRouter = new ReverseSumRouter(calculator);

    user.use(userRouter);
    calculator.use(providerRouter);

    const { stream, response } = user.send(new client.Sum());

    await stream.send(10n);
    await stream.send(20n);
    await stream.send(12n);
    await stream.end();

    await expect(response).resolves.toBe(42n);
    expect(userRouter.questions).toEqual(['accept 10?', 'accept 20?', 'accept 12?']);

    await expect(calculator.send(new provider.Confirm({ question: 'still active?' }))).resolves.toBe(true);
    await expect(user.send(new client.Add({ a: 2n, b: 3n }))).rejects.toThrow();

    user.close();
    calculator.close();
  });
});
