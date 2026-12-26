import { Capabilities, Role } from '@typeport/duplex-core';
import { WorkerAttachment } from '@typeport/duplex-transport-worker';
import { expect, it, onTestFinished } from 'vitest';

import { createPort } from '../../duplex-transport-worker/test/support/ports.js';
import { ClientWorkerDriver, clientWorkerAttachment, LocalWorker } from '../src/index.js';

it('should_only_permit_clients_by_default', () => {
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

it('should_permit_both_roles_only_with_an_additional_attachment', () => {
  const additionalAttachments = [WorkerAttachment.create(Role.Provider)];
  const owner = ClientWorkerDriver.adopt(createPort(), { additionalAttachments });

  onTestFinished(() => owner.dispose());
  expect(owner.transport.driver.capabilities).toBe(Capabilities.ALL);
  expect(() => ClientWorkerDriver.adopt(createPort(), { additionalAttachments: [clientWorkerAttachment] })).toThrow(
    'once'
  );
});
