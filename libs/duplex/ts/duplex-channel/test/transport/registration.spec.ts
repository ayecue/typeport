import { afterEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { EndpointRegistration, NO_LIMIT } from '@typeport/duplex-transport/endpoint';
import { Bundle, ChannelErrorKind, Transport } from '@typeport/duplex-transport';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CHANNEL,
  CONNECTION,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createEndpointTransport } from '../support/endpoint.js';
import { CapacityDriver } from '../support/transport/drivers.js';
import { attachWaitingEndpoint } from '../support/transport/output.js';

describe('endpoint registration', () => {
  afterEach(restoreMocksAndTimers);

  it.each([ErrorCode.ClosedChannel, ErrorCode.ConnectionLoss])(
    'should report transport end %s during an earlier endpoint close callback',
    async (code) => {
      zeroRandomValues();

      const driver = new MemoryDriver();
      const owner = Transport.prepare(driver);
      const first = new EndpointRegistration(owner.transport, { channel: 'probe', channelId: CHANNEL }, Role.Provider);
      let failure: unknown;
      const send = () => {
        first.detach();
        try {
          user.send(new Log({ text: 'during teardown' }));
        } catch (error) {
          failure = error;
        }
      };

      first.attach({ receive() {}, close: send, handleDisconnect: send });

      const user = new UserChannel(owner.transport, NO_CHECKS);

      owner.start();
      await settle();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      await settle();
      expect(user.connection).toBeDefined();
      driver.take();
      if (code === ErrorCode.ClosedChannel) owner.dispose();
      else driver.disconnect();
      expect(failure).toMatchObject({ kind: ChannelErrorKind.ChannelEnd, code });
      expect(user.closeReason).toBe(code);
      expect(driver.take()).toEqual([]);
    }
  );

  it('should recheck attachment after inspecting other waiting writers', () => {
    const driver = new CapacityDriver();
    const { attach, transport } = createEndpointTransport(driver);
    const original = attach(Role.Client);

    attachWaitingEndpoint(transport);
    expect(original.writer.hasWaitingWriters()).toBe(true);
    driver.onProbe = original.detach;
    expect(original.writer.hasWaitingWriters()).toBe(false);
    expect(original.isAttached).toBe(false);
  });

  it('should preserve blocked dispatch when a duplicate channel fails to attach', () => {
    const { attach, driver, scheduler, transport } = createEndpointTransport();
    const user = new UserChannel(transport, NO_CHECKS);
    const sibling = attach(Role.Provider);
    let attempts = 0;
    let completions = 0;

    scheduler.drainDeferred();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    sibling.dispatch.enqueue({
      prepareDispatch() {
        attempts++;

        return driver.queuedBytes === 0;
      },
      proceed: () => completions++
    });
    scheduler.drainDeferred();
    expect(attempts).toBe(1);
    expect(() => new UserChannel(transport, NO_CHECKS)).toThrow('already has a Client');
    scheduler.drainDeferred();
    expect(attempts).toBe(1);
    expect(completions).toBe(0);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(attempts).toBe(2);
    expect(completions).toBe(1);
    user.close();
  });

  it('should revoke queued work and fragment marks before reusing a route', () => {
    const { attach, driver, scheduler } = createEndpointTransport();
    const handled: string[] = [];
    const original = attach(Role.Client, CHANNEL, () => {
      original.dispatch.enqueue({ proceed: () => handled.push('original') });
    });
    const sibling = attach(Role.Provider, CHANNEL, () => {
      sibling.dispatch.enqueue({ proceed: () => handled.push('sibling') });
    });
    const mark = original.dispatch.reserveMark()!;

    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Pong });
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Ping });
    sibling.dispatch.releaseMark(mark);
    scheduler.drainDeferred();
    expect(handled).toEqual([]);
    original.detach();

    const replacement = attach(Role.Client, CHANNEL, () => {
      replacement.dispatch.enqueue({ proceed: () => handled.push('replacement') });
    });
    const nextMark = replacement.dispatch.reserveMark()!;

    original.dispatch.releaseMark(nextMark);
    original.dispatch.enqueue({ proceed: () => handled.push('stale') });
    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Pong });
    scheduler.drainDeferred();
    expect(handled).toEqual(['sibling']);
    replacement.dispatch.releaseMark(nextMark);
    scheduler.drainDeferred();
    expect(handled).toEqual(['sibling', 'replacement']);
  });

  it('should resume dispatch when the endpoint waiting for capacity detaches', () => {
    const { attach, driver, scheduler } = createEndpointTransport();
    const original = attach(Role.Client);
    const sibling = attach(Role.Provider);
    const handled: string[] = [];

    original.dispatch.enqueue({ prepareDispatch: () => false, proceed: () => handled.push('original') });
    sibling.dispatch.enqueue({ proceed: () => handled.push('sibling') });
    scheduler.drainDeferred();
    expect(handled).toEqual([]);
    original.detach();

    const replacement = attach(Role.Client);

    replacement.dispatch.enqueue({ proceed: () => handled.push('replacement') });
    scheduler.drainDeferred();
    expect(handled).toEqual(['sibling', 'replacement']);
    expect(scheduler.timerCount).toBe(0);
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(handled).toEqual(['sibling', 'replacement']);
  });

  it('should withhold the permit if a driver capacity probe detaches the endpoint', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const original = attach(Role.Client);

    driver.onProbe = original.detach;
    expect(original.writer.tryBegin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT)).toBeUndefined();

    const replacement = attach(Role.Client);

    expect(replacement.writer.hasCapacity).toBe(true);
    expect(driver.take()).toEqual([]);
  });

  it('should report an unavailable writer when the route is reused during begin', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const original = attach(Role.Client);

    driver.onProbe = () => {
      original.detach();
      attach(Role.Client);
    };

    expect(() => original.writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT)).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Unavailable })
    );
    expect(driver.take()).toEqual([]);
  });

  it('should preserve the sibling build slot acquired during a capacity probe', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const original = attach(Role.Client);
    const sibling = attach(Role.Provider);

    driver.onProbe = () => {
      original.detach();
      expect(sibling.writer.tryAcquireBuildSlot()).toBe(true);
    };

    expect(original.writer.tryAcquireBuildSlot()).toBe(false);

    const replacement = attach(Role.Client);

    expect(replacement.writer.tryAcquireBuildSlot()).toBe(false);
    sibling.writer.releaseBuildSlot();
    expect(replacement.writer.tryAcquireBuildSlot()).toBe(true);
    replacement.writer.releaseBuildSlot();
  });
});
