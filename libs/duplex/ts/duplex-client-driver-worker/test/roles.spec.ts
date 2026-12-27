import { Capabilities, Role } from '@typeport/duplex-core';
import { WorkerAttachment } from '@typeport/duplex-transport-worker';
import { describe, expect, it, onTestFinished } from 'vitest';

import { createPort } from '../../duplex-transport-worker/test/support/ports.js';
import { ClientWorkerDriver, clientWorkerAttachment, LocalWorker } from '../src/index.js';

describe('client worker roles', () => {
  it('should only permit clients by default', () => {
    const owner = ClientWorkerDriver.adopt(createPort());
    const host = ClientWorkerDriver.connect(new LocalWorker(), {});
    const capabilities = Capabilities.CLIENT | Capabilities.PERSISTENT;

    onTestFinished(() => {
      owner.dispose();
      host.close();
    });
    expect(owner.transport.driver.capabilities).toBe(capabilities);
    expect(host.transport.driver.capabilities).toBe(capabilities);
  });

  it('should permit both roles only with an additional attachment', () => {
    const additionalAttachments = [WorkerAttachment.create(Role.Provider)];
    const owner = ClientWorkerDriver.adopt(createPort(), { additionalAttachments });

    onTestFinished(() => owner.dispose());
    expect(owner.transport.driver.capabilities).toBe(Capabilities.ALL);
    expect(() => ClientWorkerDriver.adopt(createPort(), { additionalAttachments: [clientWorkerAttachment] })).toThrow(
      'once'
    );
  });
});
