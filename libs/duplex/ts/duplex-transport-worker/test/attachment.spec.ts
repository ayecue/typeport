import { Capabilities, Role } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import { describe, expect, it, onTestFinished } from 'vitest';

import { PortDriver, WorkerAttachment } from '../src/index.js';
import { CLIENT, PROVIDER } from './support/attach.js';
import { PageChannel } from './support/echo.client.generated.js';
import { NO_CHECKS } from './support/echo.js';
import { WorkerChannel } from './support/echo.provider.generated.js';
import { TestTarget } from './support/target.js';

describe('WorkerAttachment', () => {
  it.each([
    [[CLIENT], Capabilities.CLIENT],
    [[PROVIDER], Capabilities.PROVIDER],
    [[CLIENT, PROVIDER], Capabilities.CLIENT | Capabilities.PROVIDER]
  ])('should_permit_exactly_the_attached_roles_%#', (attachments, roles) => {
    const driver = new PortDriver(new TestTarget(), attachments);

    expect(driver.capabilities).toBe(roles | Capabilities.PERSISTENT);
    expect(() => Object.assign(driver, { capabilities: Capabilities.ALL })).toThrow(TypeError);
  });

  it('should_reject_missing_duplicate_and_foreign_attachments', () => {
    const create = (...attachments: unknown[]) => new PortDriver(new TestTarget(), attachments as WorkerAttachment[]);

    expect(() => create()).toThrow('requires the attachment');
    expect(() => create(CLIENT, CLIENT)).toThrow('once');
    expect(() => create({ role: Role.Client })).toThrow('worker driver');
    expect(() => create(Object.create(CLIENT))).toThrow('worker driver');
    expect(() => WorkerAttachment.create(7 as Role)).toThrow(TypeError);
    expect(Object.isFrozen(CLIENT)).toBe(true);
  });

  it('should_refuse_a_channel_of_a_role_that_is_not_attached', () => {
    const driver = new PortDriver(new TestTarget(), [CLIENT]);
    const owner = Transport.prepare(driver);

    onTestFinished(() => owner.dispose());
    expect(() => new WorkerChannel(owner.transport, NO_CHECKS)).toThrow("can't carry");
    expect(new PageChannel(owner.transport, NO_CHECKS).closeReason).toBeUndefined();
    expect(() => Transport.prepare(driver)).toThrow('active transport');
  });
});
