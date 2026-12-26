import { ErrorCode } from '@typeport/duplex-core';
import { expect, it, onTestFinished, vi } from 'vitest';

import { WorkerBootstrap, type WorkerScope } from '../src/index.js';
import { claimAll, CLIENT } from './support/attach.js';
import { PageChannel } from './support/echo.client.generated.js';
import { NO_CHECKS } from './support/echo.js';
import { createPort } from './support/ports.js';
import { TestTarget } from './support/target.js';

it('should_accept_a_bootstrap_during_start_and_ignore_application_messages', async () => {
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

it('should_release_the_listener_and_port_after_failed_setup_during_start', async () => {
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

it.each([new Uint32Array(), Uint32Array.of(7)])('should_reject_ids_without_a_main_port_%#', async (ids) => {
  const target = new TestTarget();
  const setup = vi.fn();
  const accepted = WorkerBootstrap.accept(target, setup);

  target.dispatch(ids);
  expect(target.listeners.size).toBe(0);
  await expect(accepted).rejects.toThrow('one distinct channel');
  expect(setup).not.toHaveBeenCalled();
});

it('should_dispose_a_rejected_scope_and_keep_the_listener_available', async () => {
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

it('should_propagate_an_unhandled_scope_error_without_disposing_the_ports_twice', () => {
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
