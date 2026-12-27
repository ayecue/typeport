import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { LocalWorker, WorkerBootstrap, WorkerHost } from '../src/index.js';
import { BOTH, claimAll, CLIENT, createHost, dispatchBootstrap, PROVIDER } from './support/attach.js';
import { Shout } from '@typeport/duplex-test-support/fixtures/echo.client';
import { createFakeWorker, createPageChannel, Echoer, NO_CHECKS } from './support/echo.js';
import { WorkerChannel } from '@typeport/duplex-test-support/fixtures/echo.provider';
import { FakeThread } from './support/thread.js';

describe('worker startup', () => {
  it('should serve a local worker with one role on each side', async () => {
    const worker = new LocalWorker();
    const accepted = WorkerBootstrap.accept(worker.scope, (ports) => {
      return new WorkerChannel(ports.claimMain([PROVIDER]), { ...NO_CHECKS, routers: [new Echoer()] });
    });
    const host = new WorkerHost(worker, [CLIENT], { echo: createPageChannel });

    await expect(host.channels.echo.send(new Shout({ text: 'local' }))).resolves.toBe('local');

    const { handles } = await accepted;
    const sessionEnd = new Promise((resolve) => handles.subscribeClose(resolve));

    worker.fail();
    await expect(host.closeEvent).resolves.toBe(ErrorCode.Panic);
    await expect(host.channels.echo.closeEvent).resolves.toBe(ErrorCode.Panic);
    await expect(sessionEnd).resolves.toMatchObject({ reason: ErrorCode.Panic });
  });

  it('should transfer the ports in the order of their unsorted channels', async () => {
    const worker = createFakeWorker();
    const pairs = [new MessageChannel(), new MessageChannel()];
    const post = vi.spyOn(worker, 'postMessage');

    onTestFinished(() => pairs.forEach(({ port1 }) => port1.close()));

    const host = createHost(
      worker,
      {},
      {
        ports: [
          { channelId: 42, port: pairs[0]!.port2 },
          { channelId: 7, port: pairs[1]!.port2 }
        ]
      }
    );

    onTestFinished(() => host.close());
    expect(post.mock.calls[0]![0]).toEqual(Uint32Array.of(42, 7));
    expect(post.mock.calls[0]![1]!.slice(1)).toEqual([pairs[0]!.port2, pairs[1]!.port2]);
  });

  it.each([
    ['duplicate', Uint32Array.of(1, 1), 3],
    ['missing', Uint32Array.of(1), 1],
    ['additional', new Uint32Array(), 2]
  ])('should reject a bootstrap with a %s channel and close its ports', async (_, channelIds, count) => {
    const worker = createFakeWorker();
    const pairs = Array.from({ length: count }, () => new MessageChannel());
    const closes = pairs.map(({ port2 }) => vi.spyOn(port2, 'close'));
    const setup = vi.fn();
    const accepted = WorkerBootstrap.accept(worker.scope, setup);

    dispatchBootstrap(
      channelIds,
      pairs.map(({ port2 }) => port2),
      worker.scope
    );
    await expect(accepted).rejects.toThrow('one distinct channel');
    expect(setup).not.toHaveBeenCalled();
    for (const close of closes) expect(close).toHaveBeenCalledOnce();
  });

  it.each(['unclaimed', 'asynchronous', 'throwing', 'twice'])(
    'should release every port of an %s setup',
    async (kind) => {
      const worker = createFakeWorker();
      const [main, channel] = [new MessageChannel(), new MessageChannel()];
      const closes = [main, channel].map(({ port2 }) => vi.spyOn(port2, 'close'));
      const transports: { endReason: ErrorCode | undefined }[] = [];
      const accepted = WorkerBootstrap.accept<unknown>(worker.scope, (ports) => {
        transports.push(ports.claimMain(BOTH));
        if (kind === 'throwing') throw new Error('setup failed');
        if (kind === 'twice') ports.claimMain(BOTH);
        if (kind === 'unclaimed') return undefined;
        transports.push(ports.claimChannel(3, BOTH));

        return Promise.resolve();
      });

      onTestFinished(() => [main, channel].forEach(({ port1 }) => port1.close()));
      dispatchBootstrap(Uint32Array.of(3), [main.port2, channel.port2], worker.scope);
      await expect(accepted).rejects.toThrow();
      for (const close of closes) expect(close).toHaveBeenCalledOnce();
      for (const { endReason } of transports) expect(endReason).toBe(ErrorCode.ClosedChannel);
    }
  );

  it('should stop the started ports if a later port cannot start', async () => {
    const worker = createFakeWorker();
    const [main, channel] = [new MessageChannel(), new MessageChannel()];
    const transports: { endReason: ErrorCode | undefined }[] = [];
    const accepted = WorkerBootstrap.accept(worker.scope, (ports) => {
      transports.push(ports.claimMain(BOTH), ports.claimChannel(3, BOTH));
    });

    onTestFinished(() => [main, channel].forEach(({ port1 }) => port1.close()));
    vi.spyOn(channel.port2, 'start').mockImplementation(() => {
      throw new Error('start failed');
    });
    dispatchBootstrap(Uint32Array.of(3), [main.port2, channel.port2], worker.scope);
    await expect(accepted).rejects.toThrow('start failed');
    expect(transports.map(({ endReason }) => endReason)).toEqual([ErrorCode.ClosedChannel, ErrorCode.ConnectionLoss]);
  });

  it('should reject a second listener and claims after the setup', async () => {
    const worker = createFakeWorker();
    let claimLate = (): unknown => undefined;
    const accepted = WorkerBootstrap.accept(worker.scope, (ports) => {
      claimLate = () => ports.claimMain(BOTH);
      claimAll(ports);
    });

    await expect(WorkerBootstrap.accept(worker.scope, claimAll)).rejects.toThrow('bootstrap listener');
    createHost(worker, {});

    const scope = await accepted;

    expect(claimLate).toThrow('during the setup');
    scope.dispose();
    expect(scope.transport.endReason).toBe(ErrorCode.ClosedChannel);
    WorkerBootstrap.listen(worker.scope, { setup: claimAll })();
  });

  it('should pass the error of a failed bootstrap to its handler and keep listening', async () => {
    const worker = createFakeWorker();
    const handleError = vi.fn();
    const handleScope = vi.fn();
    const setup = vi.fn(claimAll).mockImplementationOnce(() => {
      throw new Error('setup failed');
    });

    onTestFinished(WorkerBootstrap.listen(worker.scope, { setup: (ports) => setup(ports), handleScope, handleError }));
    createHost(worker, {});
    createHost(worker, {});
    await vi.waitFor(() => expect(handleScope).toHaveBeenCalledOnce());
    expect(handleError).toHaveBeenCalledExactlyOnceWith(new Error('setup failed'));
  });

  it.each(['error', 'exit'])('should not start if the thread emits %s during the transfer', async (event) => {
    const thread = new FakeThread();
    const owner = { close: vi.fn() };
    const { port1, port2 } = new MessageChannel();

    onTestFinished(() => port1.close());
    thread.postMessage.mockImplementationOnce(() => {
      thread.emit(event, new Error('failed'));
    });

    const host = new WorkerHost(
      thread,
      [CLIENT],
      { echo: createPageChannel },
      { ports: [{ channelId: 1, port: port2, owner }] }
    );
    const reason = event === 'error' ? ErrorCode.Panic : ErrorCode.ConnectionLoss;

    await expect(host.closeEvent).resolves.toBe(reason);
    await expect(host.channels.echo.closeEvent).resolves.toBe(reason);
    expect(owner.close).toHaveBeenCalledExactlyOnceWith(reason);
    expect(thread.listenerCount('error') + thread.listenerCount('exit')).toBe(0);
    expect(() => host.open()).toThrow('closed');
  });

  it('should keep the ports if the thread exited before the transfer', () => {
    const thread = new FakeThread();
    const { port1, port2 } = new MessageChannel();
    const close = vi.spyOn(port2, 'close');

    onTestFinished(() => port1.close());
    thread.threadId = -1;
    expect(() => new WorkerHost(thread, [CLIENT], {}, { ports: [{ channelId: 1, port: port2 }] })).toThrow('exited');
    expect(thread.postMessage).not.toHaveBeenCalled();
    expect(close).not.toHaveBeenCalled();
  });

  it('should reject a factory that returns no channel', () => {
    const create = () => createHost(createFakeWorker(), { echo: (() => Promise.resolve()) as never });

    expect(create).toThrow("didn't return a channel");
  });
});
