import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { Capabilities } from '@typeport/duplex-core';
import { describe, expect, it, onTestFinished } from 'vitest';

import { PageChannel, Shout } from '../../duplex-transport-worker/test/support/echo.client.generated.js';
import { LocalWorker, ProviderWorkerDriver, providerWorkerAttachment, WorkerBootstrap } from '../src/index.js';
import { NO_CHECKS, serveEcho } from './support/service.js';

describe('provider worker roles', () => {
  it('should serve a client inside the worker', async () => {
    const worker = new LocalWorker();
    const accepted = WorkerBootstrap.accept(worker.scope, (ports) => {
      return new PageChannel(ports.claimMain([clientWorkerAttachment]), NO_CHECKS);
    });
    const host = ProviderWorkerDriver.connect(worker, {
      echo: (transport) => {
        serveEcho(transport);

        return { close() {} };
      }
    });

    onTestFinished(() => host.close());
    expect(host.transport.driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);

    const { handles } = await accepted;

    await expect(handles.send(new Shout({ text: 'reversed' }))).resolves.toBe('reversed');
  });

  it('should run both roles of one channel ID on one port', async () => {
    const { port1, port2 } = new MessageChannel();
    const owners = [
      ProviderWorkerDriver.adopt(port1, { additionalAttachments: [clientWorkerAttachment] }),
      ProviderWorkerDriver.adopt(port2, { additionalAttachments: [clientWorkerAttachment] })
    ];

    onTestFinished(() => {
      for (const owner of owners) owner.dispose();
      port1.close();
      port2.close();
    });

    const channels = owners.map(({ transport }) => {
      serveEcho(transport);

      return new PageChannel(transport, NO_CHECKS);
    });

    for (const owner of owners) owner.start();
    await expect(Promise.all(channels.map((channel) => channel.send(new Shout({ text: 'both' }))))).resolves.toEqual([
      'both',
      'both'
    ]);
    expect(() =>
      ProviderWorkerDriver.adopt(new MessageChannel().port1, { additionalAttachments: [providerWorkerAttachment] })
    ).toThrow('once');
  });
});
