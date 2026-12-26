import { afterEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { EndpointRegistration, NO_LIMIT } from '@typeport/duplex-transport/endpoint';
import { Bundle, ChannelErrorKind, Transport } from '@typeport/duplex-transport';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Log, UserChannel } from '../calculator.client.generated.js';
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
} from '../support/channel.js';
import { createEndpointTransport } from '../support/endpoint.js';
import { CapacityDriver } from '../support/transport/drivers.js';
import { attachWaitingEndpoint } from '../support/transport/output.js';

describe('endpoint registration', () => {
  afterEach(restoreMocksAndTimers);

  it.each([ErrorCode.ClosedChannel, ErrorCode.ConnectionLoss])(
    'should_report_transport_end_%s_during_an_earlier_endpoint_close_callback',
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

  it('should_recheck_attachment_after_inspecting_other_waiting_writers', () => {
    const driver = new CapacityDriver();
    const { attach, transport } = createEndpointTransport(driver);
    const original = attach(Role.Client);

    attachWaitingEndpoint(transport);
    expect(original.writer.hasWaitingWriters()).toBe(true);
    driver.onProbe = original.detach;
    expect(original.writer.hasWaitingWriters()).toBe(false);
    expect(original.isAttached).toBe(false);
  });

  it('should_preserve_blocked_dispatch_when_a_duplicate_channel_fails_to_attach', () => {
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

  it('should_revoke_queued_work_and_fragment_marks_before_reusing_a_route', () => {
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

  it('should_resume_dispatch_when_the_endpoint_waiting_for_capacity_detaches', () => {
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

  it('should_withhold_the_permit_if_a_driver_capacity_probe_detaches_the_endpoint', () => {
    const driver = new CapacityDriver();
    const { attach } = createEndpointTransport(driver);
    const original = attach(Role.Client);

    driver.onProbe = original.detach;
    expect(original.writer.tryBegin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT)).toBeUndefined();

    const replacement = attach(Role.Client);

    expect(replacement.writer.hasCapacity).toBe(true);
    expect(driver.take()).toEqual([]);
  });

  it('should_report_an_unavailable_writer_when_the_route_is_reused_during_begin', () => {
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

  it('should_preserve_the_sibling_build_slot_acquired_during_a_capacity_probe', () => {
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
