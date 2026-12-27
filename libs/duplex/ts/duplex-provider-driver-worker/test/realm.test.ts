import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { describe, expect, onTestFinished } from 'vitest';

import { createPort } from '../../duplex-transport-worker/test/support/ports.js';
import { realmTest as it } from './support/fixtures.js';

describe('worker ownership across bundles', () => {
  it.beforeAll(({ client, provider }) => {
    expect(client.WorkerBootstrap).not.toBe(provider.WorkerBootstrap);
  });

  it('should share role permissions and replace only an idle owner across bundles', ({ client, provider }) => {
    const port = createPort();
    const first = client.ClientWorkerDriver.adopt(port, { additionalAttachments: [provider.providerWorkerAttachment] });
    const replace = () =>
      provider.ProviderWorkerDriver.adopt(port, { additionalAttachments: [client.clientWorkerAttachment] });

    onTestFinished(() => first.dispose());
    expect(first.transport.driver.capabilities).toBe(Capabilities.ALL);
    expect(replace).toThrow('active transport');
    first.start();
    first.transport.pause();
    expect(replace).toThrow('active transport');
    first.transport.resume();

    const second = replace();

    onTestFinished(() => second.dispose());
    expect(first.transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(second.transport.driver.capabilities).toBe(Capabilities.ALL);
    expect(() => client.ClientWorkerDriver.adopt(port)).toThrow('active transport');
  });

  it('should exclude other bootstrap listeners and port readers across bundles', async ({ client, provider }) => {
    const port = createPort();
    const setup = () => {};

    const listen = () => provider.WorkerBootstrap.listen(port, { setup });
    const stop = client.WorkerBootstrap.listen(port, { setup });

    onTestFinished(stop);
    expect(listen).toThrow('bootstrap listener');
    await expect(provider.WorkerBootstrap.accept(port, setup)).rejects.toThrow('bootstrap listener');
    expect(() => provider.ProviderWorkerDriver.adopt(port)).toThrow('bootstrap listener');
    stop();
    listen()();

    const owner = client.ClientWorkerDriver.adopt(port);

    onTestFinished(() => owner.dispose());
    owner.start();
    expect(listen).toThrow('active transport');
    expect(owner.transport.endReason).toBeUndefined();
  });
});
