import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { expect, onTestFinished } from 'vitest';

import { createPort } from '../../duplex-transport-worker/test/support/ports.js';
import { realmTest as it } from './support/fixtures.js';

it.beforeAll(({ client, provider }) => {
  expect(client.WorkerBootstrap).not.toBe(provider.WorkerBootstrap);
});

it('should_share_role_permissions_and_replace_only_an_idle_owner_across_bundles', ({ client, provider }) => {
  const port = createPort();
  const first = client.ClientWorkerDriver.adopt(port, { additionalAttachments: [provider.providerWorkerAttachment] });
  const replace = () =>
    provider.ProviderWorkerDriver.adopt(port, { additionalAttachments: [client.clientWorkerAttachment] });

  onTestFinished(() => first.dispose());
  expect(first.transport.driver.capabilities).toBe(Capabilities.ALL);
  expect(replace).toThrow('active transport');
  first.start();
  first.transport.pauseReading();
  expect(replace).toThrow('active transport');
  first.transport.resumeReading();

  const second = replace();

  onTestFinished(() => second.dispose());
  expect(first.transport.endReason).toBe(ErrorCode.ConnectionLoss);
  expect(second.transport.driver.capabilities).toBe(Capabilities.ALL);
  expect(() => client.ClientWorkerDriver.adopt(port)).toThrow('active transport');
});

it('should_exclude_other_bootstrap_listeners_and_port_readers_across_bundles', async ({ client, provider }) => {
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
