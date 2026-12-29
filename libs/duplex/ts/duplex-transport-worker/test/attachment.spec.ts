import { Capabilities, Role } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import { describe, expect, it, onTestFinished } from 'vitest';

import { PortDriver, WorkerAttachment } from '../src/index.js';
import { CLIENT, PROVIDER } from './support/attach.js';
import { PageChannel } from '@typeport/duplex-test-support/fixtures/echo.client';
import { NO_CHECKS } from './support/echo.js';
import { WorkerChannel } from '@typeport/duplex-test-support/fixtures/echo.provider';
import { TestTarget } from './support/target.js';

describe('WorkerAttachment', () => {
  it.each([
    [[CLIENT], Capabilities.CLIENT],
    [[PROVIDER], Capabilities.PROVIDER],
    [[CLIENT, PROVIDER], Capabilities.CLIENT | Capabilities.PROVIDER]
  ])('should permit exactly the attached roles %#', (attachments, roles) => {
    const driver = new PortDriver(new TestTarget(), attachments);

    expect(driver.capabilities).toBe(roles | Capabilities.PERSISTENT);
    expect(() => Object.assign(driver, { capabilities: Capabilities.ALL })).toThrow(TypeError);
  });

  it('should reject missing duplicate and foreign attachments', () => {
    const create = (...attachments: unknown[]) => new PortDriver(new TestTarget(), attachments as WorkerAttachment[]);

    expect(() => create()).toThrow('requires the attachment');
    expect(() => create(CLIENT, CLIENT)).toThrow('once');
    expect(() => create({ role: Role.Client })).toThrow('worker driver');
    expect(() => create(Object.create(CLIENT))).toThrow('worker driver');
    expect(() => WorkerAttachment.create(7 as Role)).toThrow(TypeError);
    expect(Object.isFrozen(CLIENT)).toBe(true);
  });

  it('should refuse a channel of a role that is not attached', () => {
    const driver = new PortDriver(new TestTarget(), [CLIENT]);
    const owner = Transport.prepare(driver);

    onTestFinished(() => owner.dispose());
    expect(() => new WorkerChannel(owner.transport, NO_CHECKS)).toThrow("can't carry");
    expect(new PageChannel(owner.transport, NO_CHECKS).closeReason).toBeUndefined();
    expect(() => Transport.prepare(driver)).toThrow('active transport');
  });
});
