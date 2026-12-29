import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { WorkerBootstrap, type WorkerScope } from '../src/index.js';
import { claimAll, CLIENT } from './support/attach.js';
import { PageChannel } from '@typeport/duplex-test-support/fixtures/echo.client';
import { NO_CHECKS } from './support/echo.js';
import { createPort } from '@typeport/duplex-test-support/harness/ports';
import { TestTarget } from './support/target.js';

describe('worker bootstrap', () => {
  it('should accept a bootstrap during start and ignore application messages', async () => {
    const target = new TestTarget();
    const port = createPort();
    const start = vi.spyOn(port, 'start');

    target.start.mockImplementationOnce(() => {
      target.dispatch('ready');
      target.dispatch(Uint8Array.of(42));
      target.dispatch(new Uint32Array(), [port]);
    });

    const scope = await WorkerBootstrap.accept(target, (ports) => ports.claimMain([CLIENT]));

    expect(target.listeners.size).toBe(0);
    expect(scope.handles).toBe(scope.transport);
    expect(start).toHaveBeenCalledOnce();
    scope.dispose();
    expect(scope.transport.endReason).toBe(ErrorCode.ClosedChannel);
    WorkerBootstrap.listen(target, { setup: claimAll })();
  });

  it('should release the listener and port after failed setup during start', async () => {
    const target = new TestTarget();
    const port = createPort();
    const close = vi.spyOn(port, 'close');
    const failure = new Error('setup failed');

    target.start.mockImplementationOnce(() => target.dispatch(new Uint32Array(), [port]));

    const accepted = WorkerBootstrap.accept(target, (ports) => {
      ports.claimMain([CLIENT]);
      throw failure;
    });

    await expect(accepted).rejects.toBe(failure);
    expect(target.listeners.size).toBe(0);
    expect(close).toHaveBeenCalledOnce();
    WorkerBootstrap.listen(target, { setup: claimAll })();
  });

  it.each([new Uint32Array(), Uint32Array.of(7)])('should reject ids without a main port %#', async (ids) => {
    const target = new TestTarget();
    const setup = vi.fn();
    const accepted = WorkerBootstrap.accept(target, setup);

    target.dispatch(ids);
    expect(target.listeners.size).toBe(0);
    await expect(accepted).rejects.toThrow('one distinct channel');
    expect(setup).not.toHaveBeenCalled();
  });

  it('should dispose a rejected scope and keep the listener available', async () => {
    const target = new TestTarget();
    const main = createPort();
    const channel = createPort();
    const close = vi.spyOn(channel, 'close');
    const failure = new Error('scope rejected');
    const handleError = vi.fn();
    const scopes: WorkerScope<PageChannel>[] = [];
    const stop = WorkerBootstrap.listen(target, {
      setup(ports) {
        ports.claimMain([CLIENT]);

        return new PageChannel(ports.claimChannel(7, [CLIENT]), NO_CHECKS);
      },
      handleScope(scope) {
        scopes.push(scope);
        if (scopes.length === 1) throw failure;
      },
      handleError
    });

    onTestFinished(stop);
    vi.spyOn(main, 'close').mockImplementationOnce(() => {
      throw new Error('close failed');
    });
    target.dispatch(Uint32Array.of(7), [main, channel]);
    expect(handleError).toHaveBeenCalledExactlyOnceWith(failure);
    expect(scopes[0]!.transport.endReason).toBe(ErrorCode.ClosedChannel);
    expect(scopes[0]!.findTransport(7).endReason).toBe(ErrorCode.ClosedChannel);
    await expect(scopes[0]!.handles.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(close).toHaveBeenCalledOnce();

    target.dispatch(Uint32Array.of(7), [createPort(), createPort()]);
    stop();
    expect(scopes[1]!.transport.endReason).toBeUndefined();
    scopes[1]!.dispose();
  });

  it('should propagate an unhandled scope error without disposing the ports twice', () => {
    const target = new TestTarget();
    const port = createPort();
    const close = vi.spyOn(port, 'close');
    const failure = new Error('scope rejected');
    const stop = WorkerBootstrap.listen(target, {
      setup: claimAll,
      handleScope(scope) {
        scope.dispose();
        throw failure;
      }
    });

    onTestFinished(stop);
    expect(() => target.dispatch(new Uint32Array(), [port])).toThrow(failure);
    expect(close).toHaveBeenCalledOnce();
  });
});
