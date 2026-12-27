import { ClientWorkerDriver } from '@typeport/duplex-client-driver-worker';
import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect } from 'vitest';

import { PageChannel, Shout } from '../../duplex-transport-worker/test/support/echo.client.generated.js';
import { threadTest as it } from './support/fixtures.js';
import { startThread } from './support/hosts.js';
import { EXPECTED_REPORT, exerciseWorker } from './support/scenario.js';
import { NO_CHECKS } from './support/service.js';

describe('Node worker thread', () => {
  it('should serve a host from a node thread', async ({ bundle }) => {
    expect(await exerciseWorker(startThread(bundle))).toEqual(EXPECTED_REPORT);
  });

  it.for(['close', 'exit'])('should end the channels on the %s of a node thread', async (step, { bundle }) => {
    const thread = startThread(bundle);
    const exitEvent = new Promise((resolve) => thread.once('exit', resolve));
    const host = ClientWorkerDriver.connect(thread, {
      echo: (transport) => new PageChannel(transport, NO_CHECKS)
    });

    await host.channels.echo.send(new Shout({ text: 'open' }));
    if (step === 'close') host.close();
    else void thread.terminate();

    const reason = step === 'close' ? ErrorCode.ClosedChannel : ErrorCode.ConnectionLoss;

    await expect(host.closeEvent).resolves.toBe(reason);
    await expect(host.channels.echo.closeEvent).resolves.toBe(reason);
    await exitEvent;
    expect(() => ClientWorkerDriver.connect(thread, {})).toThrow('exited');
  });
});
