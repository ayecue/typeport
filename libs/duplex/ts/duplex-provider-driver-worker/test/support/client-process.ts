import assert from 'node:assert/strict';

import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';
import { Capabilities } from '@typeport/duplex-core';

import { PageChannel, Shout } from '../../../duplex-transport-worker/test/support/echo.client.generated.js';
import { NO_CHECKS } from './service.js';

if (process.argv.includes('--fail-setup')) {
  const original = globalThis.console;
  const failure = new Error('client setup failed');

  assert.throws(
    () =>
      ClientProcess.serve(() => {
        assert.notEqual(globalThis.console, original);
        throw failure;
      }),
    (error) => error === failure
  );
  assert.equal(globalThis.console, original);
} else {
  ClientProcess.serve((transport) => {
    assert.equal(transport.driver.capabilities, Capabilities.CLIENT | Capabilities.PERSISTENT);

    const channel = new PageChannel(transport, NO_CHECKS);

    void channel.send(new Shout({ text: 'from client' })).then((reply) => console.log(reply));
  });
}
