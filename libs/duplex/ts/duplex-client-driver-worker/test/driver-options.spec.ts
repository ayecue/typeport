import { Capabilities, Role } from '@typeport/duplex-core';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { WorkerAttachment } from '@typeport/duplex-transport-worker';
import { describe, expect, it, onTestFinished } from 'vitest';

import { ClientWorkerDriver, clientWorkerAttachment, LocalWorker } from '../src/index.js';
import { createPort } from '../../duplex-transport-worker/test/support/ports.js';

describe('ClientWorkerDriver options', () => {
  it('should snapshot additional attachments when preparing a port', () => {
    const additionalAttachments: WorkerAttachment[] = [];
    const owner = ClientWorkerDriver.adopt(createPort(), { additionalAttachments });

    onTestFinished(() => owner.dispose());

    additionalAttachments.push(WorkerAttachment.create(Role.Provider));

    expect(owner.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);
  });

  it('should apply additional attachments to connect hosts and refuse duplicate client role', () => {
    const additionalAttachments = [WorkerAttachment.create(Role.Provider)];
    const host = ClientWorkerDriver.connect(new LocalWorker(), {}, { additionalAttachments });

    onTestFinished(() => host.close());
    expect(host.transport.driver.capabilities).toBe(Capabilities.ALL);

    additionalAttachments.push(WorkerAttachment.create(Role.Client));

    expect(() => ClientWorkerDriver.connect(new LocalWorker(), {}, { additionalAttachments })).toThrow(/once/);
    expect(() => ClientWorkerDriver.adopt(createPort(), { additionalAttachments })).toThrow(/once/);
  });

  it('should forward transport options to prepared ports and hosts and propagate setup errors', () => {
    const names: string[] = [];
    const logger = defineObservation('events', (_owner: object, name: string) => {
      names.push(name);

      return {
        createRoute: () => ({
          recordSessionActivation() {},
          recordSessionEnd() {},
          recordChannelClosure() {},
          recordHandshakeFailure() {},
          recordHandshakeRefusal() {},
          recordHealthDegradation() {},
          recordHealthRecovery() {}
        }),
        beginEnd() {},
        finishEnd() {}
      };
    });
    const owner = ClientWorkerDriver.adopt(createPort(), { transport: { logger } });

    onTestFinished(() => owner.dispose());
    expect(names).toEqual([owner.transport.driver.transport]);

    const host = ClientWorkerDriver.connect(new LocalWorker(), {}, { transport: { logger } });

    onTestFinished(() => host.close());
    expect(names).toHaveLength(2);
    expect(names[1]).toBe(host.transport.driver.transport);

    const failing = defineObservation('events', () => {
      throw new RangeError('invalid port log');
    });

    expect(() => ClientWorkerDriver.adopt(createPort(), { transport: { logger: failing } })).toThrowError(
      new RangeError('invalid port log')
    );
  });

  it('should export the frozen client role attachment', () => {
    expect(clientWorkerAttachment.role).toBe(Role.Client);
    expect(Object.isFrozen(clientWorkerAttachment)).toBe(true);
  });
});
