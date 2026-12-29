import { ErrorCode, Role } from '@typeport/duplex-core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { EndpointRegistration } from '../../src/endpoint/index.js';
import { Transport, type Receiver } from '../../src/index.js';
import { MemoryDriver } from '../support/drivers.js';
import { encodeSlices } from '@typeport/duplex-test-support/harness/transport-frames';
import { authenticated, route } from '../support/protocol.js';
import { SchedulerOperation, FailingScheduler, TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';

describe('endpoint registration', () => {
  it.each(['open', 'setIdle', 'activate', 'reject'])(
    'should release the route and revoke its writer when %s throws',
    (step) => {
      const scheduler = new FailingScheduler();
      const driver = new MemoryDriver();
      const failure = scheduler.failure;
      const fail = () => {
        throw failure;
      };

      if (step === 'open') vi.spyOn(driver, 'open').mockImplementationOnce(fail);
      if (step === 'setIdle')
        driver.setIdle = vi
          .fn()
          .mockImplementationOnce(() => {})
          .mockImplementationOnce(fail);

      const owner = Transport.prepare(driver, { scheduler });

      onTestFinished(owner.dispose);
      owner.start();

      const protocol = step === 'reject' ? authenticated : route;
      const original = new EndpointRegistration(owner.transport, protocol, Role.Client);
      const close = vi.fn();
      const proceed = vi.fn();

      if (step === 'reject') scheduler.failsNext = SchedulerOperation.Defer;
      expect(() =>
        original.attach({ activate: step === 'activate' ? fail : vi.fn(), receive() {}, close, handleDisconnect() {} })
      ).toThrow(failure);
      expect(original.isAttached).toBe(false);
      expect(original.writer.hasCapacity).toBe(false);
      expect(close).toHaveBeenCalledExactlyOnceWith(ErrorCode.ClosedChannel);
      original.dispatch.enqueue({ proceed });

      const replacement = new EndpointRegistration(owner.transport, route, Role.Client);

      replacement.attach({ receive() {}, close: replacement.detach, handleDisconnect: replacement.detach });
      scheduler.drainDeferred();
      expect(replacement.writer.hasCapacity).toBe(true);
      expect(proceed).not.toHaveBeenCalled();
      expect(owner.transport.endReason).toBeUndefined();
    }
  );

  it('should preserve the activation error when closing the endpoint also fails', () => {
    const owner = Transport.prepare(new MemoryDriver());
    const failure = new Error('activation failed');
    const cleanup = new Error('close failed');
    const { reportedErrors } = captureReportedErrors(cleanup);
    const original = new EndpointRegistration(owner.transport, route, Role.Client);

    onTestFinished(owner.dispose);
    owner.start();
    expect(() =>
      original.attach({
        activate() {
          throw failure;
        },
        receive() {},
        handleDisconnect() {},
        close() {
          throw cleanup;
        }
      })
    ).toThrow(failure);
    expect(reportedErrors).toEqual([cleanup]);
    expect(original.isAttached).toBe(false);

    const replacement = new EndpointRegistration(owner.transport, route, Role.Client);

    replacement.attach({ receive() {}, close: replacement.detach, handleDisconnect: replacement.detach });
    expect(replacement.writer.hasCapacity).toBe(true);
  });

  it.each(['receive', 'disconnect', 'dispose'])('should notify once when startup throws after %s', (step) => {
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver);
    const registration = new EndpointRegistration(owner.transport, route, Role.Client);
    const failure = new Error('startup failed');
    const receive = vi.fn();
    const close = vi.fn();
    const handleDisconnect = vi.fn();

    onTestFinished(owner.dispose);
    owner.start();
    if (step !== 'dispose')
      vi.spyOn(driver, 'open').mockImplementationOnce((receiver) => {
        if (step === 'disconnect') receiver.handleDisconnect(ErrorCode.Overload);
        else
          receiver.receive(
            encodeSlices([
              { route: { channel: route.channelId, from: Role.Provider, connection: 1 }, bytes: Uint8Array.of(1) }
            ])
          );
        throw failure;
      });

    expect(() =>
      registration.attach({
        activate() {
          owner.dispose();
          throw failure;
        },
        receive,
        close,
        handleDisconnect
      })
    ).toThrow(failure);
    if (step === 'receive') {
      expect(receive).toHaveBeenCalledOnce();
      expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss);
      expect(handleDisconnect).toHaveBeenCalledOnce();
      expect(close).not.toHaveBeenCalled();
    } else {
      expect(owner.transport.endReason).toBe(step === 'dispose' ? ErrorCode.ClosedChannel : ErrorCode.Overload);
      expect(close).toHaveBeenCalledExactlyOnceWith(owner.transport.endReason);
      expect(handleDisconnect).not.toHaveBeenCalled();
    }

    expect(registration.isAttached).toBe(false);
    expect(registration.writer.hasCapacity).toBe(false);
    expect(registration.dispatch.reserveMark()).toBeUndefined();
  });

  it.each([
    ['defer', ErrorCode.Insecure],
    ['dispose', ErrorCode.ClosedChannel],
    ['closeAll', ErrorCode.Timeout],
    ['throw', ErrorCode.Insecure]
  ] as const)('should release a rejected registration once on %s', (step, reason) => {
    const scheduler = new TurnScheduler();
    const owner = Transport.prepare(new MemoryDriver(), { scheduler });
    const registration = new EndpointRegistration(owner.transport, authenticated, Role.Client);
    const proceed = vi.fn();
    const failure = new Error('close failed');
    const close = vi.fn();

    if (step === 'throw')
      close.mockImplementationOnce(() => {
        throw failure;
      });

    onTestFinished(owner.dispose);
    registration.attach({ receive() {}, close, handleDisconnect() {} });
    owner.start();
    expect(() =>
      new EndpointRegistration(owner.transport, route, Role.Client).attach({
        receive() {},
        close() {},
        handleDisconnect() {}
      })
    ).toThrow('already has a Client');
    registration.dispatch.enqueue({ proceed });
    if (step === 'dispose') owner.dispose();
    else if (step === 'closeAll') owner.transport.closeAll(ErrorCode.Timeout);
    else if (step === 'throw') expect(() => scheduler.runCycle()).toThrow(failure);
    else scheduler.runCycle();

    const replacement = new EndpointRegistration(owner.transport, route, Role.Client);

    if (step !== 'dispose')
      replacement.attach({ receive() {}, close: replacement.detach, handleDisconnect: replacement.detach });
    scheduler.drainDeferred();
    expect(close).toHaveBeenCalledExactlyOnceWith(reason);
    expect(proceed).not.toHaveBeenCalled();
    expect(registration.isAttached).toBe(false);
    expect(registration.dispatch.reserveMark()).toBeUndefined();
    expect(replacement.writer.hasCapacity).toBe(step !== 'dispose');
  });

  it('should preserve the transport reason during reentrant disconnect and report callback failure once', () => {
    const scheduler = new TurnScheduler();
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const first = new EndpointRegistration(owner.transport, route, Role.Client);
    const second = new EndpointRegistration(owner.transport, authenticated, Role.Provider);
    const failure = new Error('disconnect failed');
    const { reportedErrors } = captureReportedErrors(failure);
    const close = vi.fn();
    const handleDisconnect = vi.fn(() => {
      owner.transport.closeAll(ErrorCode.Timeout);
      throw failure;
    });
    const disconnectSecond = vi.fn();

    onTestFinished(owner.dispose);
    first.attach({ receive() {}, close, handleDisconnect });
    second.attach({ receive() {}, close, handleDisconnect: disconnectSecond });
    owner.start();
    driver.disconnect();
    scheduler.drainDeferred();
    expect(handleDisconnect).toHaveBeenCalledOnce();
    expect(disconnectSecond).toHaveBeenCalledOnce();
    expect(close).not.toHaveBeenCalled();
    expect(reportedErrors).toEqual([failure]);
    expect(first.isAttached).toBe(false);
    expect(second.isAttached).toBe(false);
  });

  it('should skip startup cleanup when the scheduler rejects after running the close', () => {
    const scheduler = new FailingScheduler();
    const owner = Transport.prepare(new MemoryDriver(), { scheduler });
    const registration = new EndpointRegistration(owner.transport, authenticated, Role.Client);
    const close = vi.fn(() => owner.dispose());

    onTestFinished(owner.dispose);
    owner.start();
    scheduler.prepareFailure = (task) => task();
    scheduler.failsNext = SchedulerOperation.Defer;
    expect(() => registration.attach({ receive() {}, close, handleDisconnect() {} })).toThrow(scheduler.failure);
    expect(close).toHaveBeenCalledExactlyOnceWith(ErrorCode.Insecure);
    expect(registration.isAttached).toBe(false);
  });

  it('should preserve a replacement attached during a throwing close', () => {
    const owner = Transport.prepare(new MemoryDriver());
    const original = new EndpointRegistration(owner.transport, route, Role.Client);
    const replacement = new EndpointRegistration(owner.transport, route, Role.Client);
    const failure = new Error('close failed');
    const close = vi.fn(() => {
      owner.transport.closeAll(ErrorCode.Timeout);
      original.detach();
      replacement.attach({ receive() {}, close: replacement.detach, handleDisconnect: replacement.detach });
      throw failure;
    });

    onTestFinished(owner.dispose);
    owner.start();
    original.attach({ receive() {}, close, handleDisconnect() {} });
    expect(original.writer.tryAcquireBuildSlot()).toBe(true);
    expect(() => owner.transport.closeAll(ErrorCode.Overload)).toThrow(failure);
    expect(close).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload);
    expect(original.writer.hasCapacity).toBe(false);
    expect(replacement.writer.tryAcquireBuildSlot()).toBe(true);
  });

  it('should preserve dispatch before peer close when activation throws after clean EOF', () => {
    const scheduler = new TurnScheduler();
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const peer = new EndpointRegistration(owner.transport, route, Role.Client);
    const sibling = new EndpointRegistration(owner.transport, route, Role.Provider);
    const failure = new Error('activation failed');
    const events: string[] = [];
    let receiver!: Receiver;

    vi.spyOn(driver, 'open').mockImplementation((input) => {
      receiver = input;

      return () => {};
    });
    onTestFinished(owner.dispose);
    owner.start();
    sibling.attach({
      receive() {},
      close: () => events.push('close sibling'),
      handleDisconnect: () => events.push('disconnect sibling')
    });
    expect(() =>
      peer.attach({
        activate() {
          peer.dispatch.enqueue({ proceed: () => events.push('dispatch') });
          receiver.handleEndOfStream!();
          throw failure;
        },
        hasPendingPeerClose: () => true,
        receive() {},
        close: () => events.push('close peer'),
        handleDisconnect: () => events.push('disconnect peer')
      })
    ).toThrow(failure);
    owner.transport.closeAll(ErrorCode.Timeout);
    expect(events).toEqual(['disconnect sibling']);
    expect(peer.isAttached).toBe(true);
    scheduler.drainDeferred();
    expect(events).toEqual(['disconnect sibling', 'dispatch', 'disconnect peer']);
    expect(peer.isAttached).toBe(false);
    expect(sibling.isAttached).toBe(false);
  });

  it('should release a pending close on transport failure without a second notification', () => {
    const driver = new MemoryDriver();
    const owner = Transport.prepare(driver);
    const registration = new EndpointRegistration(owner.transport, route, Role.Client);
    const failure = new Error('activation failed');
    const close = vi.fn();
    const handleDisconnect = vi.fn();

    onTestFinished(owner.dispose);
    owner.start();
    expect(() =>
      registration.attach({
        activate() {
          throw failure;
        },
        receive() {},
        hasPendingClose: () => true,
        close,
        handleDisconnect
      })
    ).toThrow(failure);
    owner.transport.closeAll(ErrorCode.Timeout);
    expect(registration.isAttached).toBe(true);
    expect(registration.dispatch.reserveMark()).toBeUndefined();
    expect(registration.writer.hasCapacity).toBe(true);
    driver.disconnect();
    expect(registration.isAttached).toBe(false);
    expect(close).toHaveBeenCalledExactlyOnceWith(ErrorCode.ClosedChannel);
    expect(handleDisconnect).not.toHaveBeenCalled();
  });
});
