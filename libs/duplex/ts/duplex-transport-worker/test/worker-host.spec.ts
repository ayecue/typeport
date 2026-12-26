import { Relay } from '@typeport/duplex-relay';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';

import { WorkerBootstrap, type PortDeclaration, type WorkerScope } from '../src/index.js';
import {
  acceptScope,
  BOTH,
  claimAll,
  createDriver,
  createHost,
  declareRelay,
  startTransport
} from './support/attach.js';
import { Echo, PageChannel, Shout } from './support/echo.client.generated.js';
import { WorkerChannel } from './support/echo.provider.generated.js';
import {
  CLOSE,
  createEchoHost,
  Echoer,
  createFakeWorker,
  parseFrames,
  waitForPort,
  NO_CHECKS,
  OfferedEchoer
} from './support/echo.js';
import {
  collectChannelMetrics,
  collectTransportMetrics,
  createEventLog,
  getChannelMetrics,
  getTransportMetrics,
  takeLogReader
} from './support/monitoring.js';
import * as offeredPage from './support/offered-echo.provider.generated.js';
import * as offeredWorker from './support/offered-echo.client.generated.js';

describe('WorkerHost', () => {
  it('should_acknowledge_each_batch_once_after_port_reuse', async () => {
    const { port1, port2 } = new MessageChannel();

    onTestFinished(() => {
      port1.close();
      port2.close();
    });

    const original = startTransport(createDriver(port2));
    const first = new WorkerChannel(original, { ...NO_CHECKS, routers: [new Echoer()] });
    const remote = startTransport(createDriver(port1));
    const page = new PageChannel(remote, NO_CHECKS);

    await expect(page.send(new Shout({ text: 'first' }))).resolves.toBe('first');
    expect(() => startTransport(createDriver(port2))).toThrow('active transport');
    first.close();
    await original.drain();

    const replacement = startTransport(createDriver(port2));
    const client = new PageChannel(remote, NO_CHECKS);

    new WorkerChannel(replacement, { ...NO_CHECKS, routers: [new Echoer()] });
    await expect(client.send(new Shout({ text: 'second' }))).resolves.toBe('second');

    let receipts = 0;

    port1.addEventListener('message', ({ data }) => {
      if (data !== 'duplex:received') return;
      receipts++;
    });

    const received = new Promise<void>((resolve) => {
      port2.addEventListener('message', ({ data }) => {
        if (!(data instanceof Uint8Array)) return;
        resolve();
      });
    });

    replacement.pauseReading();

    const reply = client.send(new Shout({ text: 'paused' }));

    await received;

    const paused = new Promise<number>((resolve) => {
      port1.addEventListener('message', ({ data }) => {
        if (data !== 'checkpoint') return;
        resolve(receipts);
      });
    });

    port2.postMessage('checkpoint');

    const earlyReceipts = await paused;

    replacement.resumeReading();
    await expect(reply).resolves.toBe('paused');
    await remote.drain();
    expect(earlyReceipts).toBe(0);
    expect(receipts).toBe(1);
    expect(original.endReason).toBe(ErrorCode.ConnectionLoss);
  });

  it.each(['unused', 'closed'])('should_keep_sibling_channels_active_when_the_relay_port_is_%s', async (state) => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const main = startTransport(createDriver(port2));
    const host = createHost(worker, {}, { ports: [declareRelay(main, Echo.channelId, Role.Client)] });
    const scope = await acceptScope(worker.scope);
    const transport = scope.findTransport(Echo.channelId);
    const remote = startTransport(createDriver(port1));
    const provider = new WorkerChannel(remote, { ...NO_CHECKS, routers: [new Echoer()] });

    onTestFinished(() => {
      host.close();
      port1.close();
      port2.close();
    });
    if (state === 'closed') {
      const channel = new PageChannel(transport, NO_CHECKS);

      await expect(channel.send(new Shout({ text: 'first' }))).resolves.toBe('first');
      channel.close();
      await vi.waitFor(() => expect(provider.connection).toBeUndefined());
    }

    await remote.drain();

    const sibling = new offeredPage.PageChannel(main, NO_CHECKS);

    new offeredWorker.WorkerChannel(remote, { ...NO_CHECKS, routers: [new OfferedEchoer()] });
    await expect(sibling.send(new offeredPage.Shout({ text: 'sibling' }))).resolves.toBe('sibling');

    const channel = new PageChannel(transport, NO_CHECKS);

    await expect(channel.send(new Shout({ text: 'next' }))).resolves.toBe('next');
  });

  it('should_connect_to_the_worker_messages_pending_reply_until_it_listens', async () => {
    const worker = createFakeWorker();
    const { echo } = createEchoHost(worker).channels;
    const reply = echo.send(new Shout({ text: 'hi' }));

    new WorkerChannel((await acceptScope(worker.scope)).transport, {
      ...NO_CHECKS,
      routers: [new Echoer()]
    });
    await expect(reply).resolves.toBe('hi');
    expect(echo.connection).toBeDefined();
  });

  it('should_offer_a_channel_the_worker_connects_to', async () => {
    const worker = createFakeWorker();
    const host = createHost(worker, {
      echo: (transport) => new offeredPage.PageChannel(transport, NO_CHECKS)
    });
    const reply = host.channels.echo.send(new offeredPage.Shout({ text: 'hi' }));

    new offeredWorker.WorkerChannel((await acceptScope(worker.scope)).transport, {
      ...NO_CHECKS,
      routers: [new OfferedEchoer()]
    });
    await expect(reply).resolves.toBe('hi');
  });

  it('should_relay_a_channel_of_another_transport_to_the_worker_over_a_port_of_its_own', async () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const remote = new PageChannel(startTransport(createDriver(port1)), NO_CHECKS);
    const host = createHost(
      worker,
      { offered: (transport) => new offeredPage.PageChannel(transport, NO_CHECKS) },
      {
        ports: [declareRelay(startTransport(createDriver(port2)), Echo.channelId, Role.Provider)]
      }
    );
    const scope = await acceptScope(worker.scope);

    onTestFinished(() => {
      port1.close();
      port2.close();
    });
    new WorkerChannel(scope.findTransport(Echo), { ...NO_CHECKS, routers: [new Echoer()] });
    new offeredWorker.WorkerChannel(scope.findTransport(offeredWorker.OfferedEcho), {
      ...NO_CHECKS,
      routers: [new OfferedEchoer()]
    });

    await expect(remote.send(new Shout({ text: 'relayed' }))).resolves.toBe('relayed');
    await expect(host.channels.offered.send(new offeredPage.Shout({ text: 'own' }))).resolves.toBe('own');
    expect(scope.findTransport(Echo)).not.toBe(scope.transport);
    expect(worker.postedMessages[0]).toEqual(Uint32Array.of(Echo.channelId));
  });

  it('should_open_a_channel_on_a_port_another_worker_opened_the_other_worker_listening_for_it', async () => {
    const server = createFakeWorker();
    const serverHost = createHost(server, {});
    const scopes: WorkerScope[] = [];
    const stop = WorkerBootstrap.listen(server.scope, {
      setup: (ports) => {
        new WorkerChannel(ports.claimMain(BOTH), { ...NO_CHECKS, routers: [new Echoer()] });
      },
      handleScope: (scope) => scopes.push(scope)
    });
    const client = createFakeWorker();

    onTestFinished(stop);
    createHost(client, {}, { ports: [{ channelId: Echo.channelId, port: serverHost.open() }] });

    const scope = await acceptScope(client.scope);
    const port = scope.findPortTransport(Echo.channelId);
    const channel = new PageChannel(port!, NO_CHECKS);

    await expect(channel.send(new Shout({ text: 'over a port' }))).resolves.toBe('over a port');
    expect(scope.findPortTransport(offeredWorker.OfferedEcho)).toBeUndefined();
    expect(client.postedMessages[0]).toEqual(Uint32Array.of(Echo.channelId));
    expect(scopes).toHaveLength(2);
  });

  it('should_close_a_relayed_channel_for_its_remote_when_the_worker_fails', async () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const remote = new PageChannel(startTransport(createDriver(port1)), NO_CHECKS);

    createHost(
      worker,
      {},
      {
        ports: [declareRelay(startTransport(createDriver(port2)), Echo.channelId, Role.Provider)]
      }
    );

    const scope = await acceptScope(worker.scope);

    onTestFinished(() => {
      port1.close();
      port2.close();
    });
    new WorkerChannel(scope.findTransport(Echo), { ...NO_CHECKS, routers: [new Echoer()] });
    await remote.send(new Shout({ text: 'relayed' }));
    worker.fail('Uncaught RuntimeError: unreachable');

    await expect(remote.closeEvent).resolves.toBe(ErrorCode.Panic);
  });

  it('should_close_the_channels_when_the_worker_throws', async () => {
    const worker = createFakeWorker();
    const host = createEchoHost(worker);
    const reply = host.channels.echo.send(new Shout({ text: 'hi' }));

    worker.fail('Uncaught SyntaxError');
    await expect(reply).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.Panic));
    await expect(host.closeEvent).resolves.toBe(ErrorCode.Panic);
    await expect(host.channels.echo.closeEvent).resolves.toBe(ErrorCode.Panic);
    expect(worker.listenerCount).toBe(0);
  });

  it('should_fail_a_request_the_worker_does_not_route', async () => {
    const worker = createFakeWorker();
    const { echo } = createEchoHost(worker).channels;

    new WorkerChannel((await acceptScope(worker.scope)).transport, NO_CHECKS);

    const reply = echo.send(new Shout({ text: 'hi' }));

    await expect(reply).rejects.toEqual(ChannelError.reject(ErrorCode.UnhandledMessage));
  });

  it('should_close_a_channel_the_worker_closed', async () => {
    const worker = createFakeWorker();
    const { echo } = createEchoHost(worker).channels;
    const workerChannel = new WorkerChannel((await acceptScope(worker.scope)).transport, NO_CHECKS);

    await echo.send(new Shout({ text: 'hi' })).catch(() => undefined);
    workerChannel.close(ErrorCode.Panic);
    await expect(echo.closeEvent).resolves.toBe(ErrorCode.Panic);
  });

  it('should_terminate_the_worker_and_close_its_channels', async () => {
    const worker = createFakeWorker();
    const host = createEchoHost(worker);
    const { echo } = host.channels;
    const port = await waitForPort(worker.scope);
    const receivedBatches: Uint8Array[] = [];

    port.addEventListener('message', ({ data }) => {
      if (!(data instanceof Uint8Array)) return;
      receivedBatches.push(data);
    });
    new WorkerChannel(startTransport(createDriver(port)), { ...NO_CHECKS, routers: [new Echoer()] });
    await echo.send(new Shout({ text: 'hi' }));

    const pendingReply = echo.send(new Shout({ text: 'again' }));

    host.close();
    host.close();
    expect(worker.terminationState).toBe(true);
    await expect(pendingReply).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await vi.waitFor(() => expect(parseFrames(receivedBatches.at(-1)!).at(-1)?.kind).toBe(CLOSE));
    expect([...(parseFrames(receivedBatches.at(-1)!).at(-1)?.payload ?? [])]).toEqual([ErrorCode.ClosedChannel]);
  });

  it('should_hand_the_worker_a_port_of_its_own_apart_from_what_else_is_posted_to_it', async () => {
    const worker = createFakeWorker();
    const { echo } = createEchoHost(worker).channels;

    new WorkerChannel((await acceptScope(worker.scope)).transport, { ...NO_CHECKS, routers: [new Echoer()] });
    worker.postMessage(Uint8Array.of(0xff, 0xff, 0xff));

    const reply = echo.send(new Shout({ text: 'hi' }));

    await expect(reply).resolves.toBe('hi');
    expect(worker.postedMessages[0]).toEqual(new Uint32Array());
  });

  it('should_type_its_channels_by_their_factory', () => {
    const host = createEchoHost(createFakeWorker());

    onTestFinished(() => host.close());

    // @ts-expect-error: no channel is declared as `echoes`.
    const echoes = host.channels.echoes;

    expect(echoes).toBeUndefined();
  });

  it('should_reject_routers_that_do_not_fit_their_channel', () => {
    const worker = createFakeWorker();
    const declare = () =>
      createHost(worker, {
        // @ts-expect-error: the worker's router doesn't route the page's channel.
        echo: (transport) => new PageChannel(transport, { routers: [new Echoer()] })
      });

    expect(declare).toBeTypeOf('function');
  });

  it('should_close_created_channels_and_relays_and_detach_listeners_when_a_factory_throws', async () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const remoteTransport = startTransport(createDriver(port2));
    let createdChannel: PageChannel | undefined;

    onTestFinished(() => {
      port1.close();
      port2.close();
    });

    expect(() =>
      createHost(
        worker,
        {
          first: (transport) => {
            createdChannel = new PageChannel(transport, NO_CHECKS);

            return createdChannel;
          },
          broken: () => {
            throw new Error('factory failed');
          }
        },
        { ports: [declareRelay(remoteTransport, Echo.channelId, Role.Provider)] }
      )
    ).toThrow('factory failed');

    expect(worker.listenerCount).toBe(0);
    expect(createdChannel).toBeDefined();
    await expect(createdChannel!.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);

    const recovered = Relay.attach(remoteTransport, Echo.channelId, Role.Provider);

    recovered.close(ErrorCode.ClosedChannel);
    recovered.port.close();
  });

  it('should_validate_port_declarations_before_posting_to_the_worker', () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const other = new MessageChannel();
    const owner = { close: vi.fn() };
    const create = vi.fn(() => ({ close() {} }));
    const declare = (...ports: PortDeclaration[]) => createHost(worker, { create }, { ports });

    startTransport(createDriver(port1));
    onTestFinished(() => {
      for (const port of [port1, port2, other.port1, other.port2]) port.close();
    });

    const first = { channelId: 1, port: port2, owner };

    expect(() => declare({ channelId: -1, port: port2, owner })).toThrow(RangeError);
    expect(() => declare(first, { channelId: 0x1_0000_0000, port: other.port1 })).toThrow(RangeError);
    expect(() => declare(first, { channelId: 1, port: other.port1 })).toThrow('more than one port');
    expect(() => declare(first, { channelId: 2, port: port2 })).toThrow('declared twice');
    expect(() => declare(first, { channelId: 2, port: port1 })).toThrow('active transport');
    expect(create).not.toHaveBeenCalled();
    expect(owner.close).not.toHaveBeenCalled();
    expect(worker.postedMessages).toEqual([]);
    expect(worker.listenerCount).toBe(0);
  });

  it('should_release_transferred_ports_when_scope_configuration_fails', async () => {
    const worker = createFakeWorker();
    const { port1, port2 } = new MessageChannel();
    const remote = startTransport(createDriver(port1));
    const host = createHost(worker, {}, { ports: [{ channelId: Echo.channelId, port: port2 }] });
    let calls = 0;

    onTestFinished(() => {
      host.close();
      port1.close();
    });

    await expect(
      acceptScope(worker.scope, () => {
        if (++calls === 2) throw new Error('configuration failed');

        return { metrics: collectTransportMetrics };
      })
    ).rejects.toThrow('configuration failed');
    await vi.waitFor(() => {
      expect(remote.endReason).toBe(ErrorCode.ConnectionLoss);
      expect(host.transport.endReason).toBe(ErrorCode.ConnectionLoss);
    });
  });

  it('should_enable_independent_monitoring_handles_via_host_and_scope_options', async () => {
    const worker = createFakeWorker();
    const host = createHost(
      worker,
      { echo: (transport) => new PageChannel(transport, NO_CHECKS) },
      {
        transport: { metrics: collectTransportMetrics, logging: createEventLog({ level: 'information', capacity: 16 }) }
      }
    );

    onTestFinished(() => host.close());

    const scopeOptions = {
      metrics: collectTransportMetrics,
      logging: createEventLog({ level: 'information', capacity: 16 })
    };
    const scope = await acceptScope(worker.scope, scopeOptions);
    const workerChannel = new WorkerChannel(scope.transport, {
      ...NO_CHECKS,
      metrics: collectChannelMetrics
    }).use(new Echoer());

    await expect(host.channels.echo.send(new Shout({ text: 'monitored' }))).resolves.toBe('monitored');

    const hostMetrics = getTransportMetrics(host.transport)!.read();
    const scopeMetrics = getTransportMetrics(scope.transport)!.read();
    const hostLog = takeLogReader(host.transport)!;
    const scopeLog = takeLogReader(scope.transport)!;

    expect(hostMetrics.recordsSubmitted).toBeGreaterThan(0);
    expect(scopeMetrics.recordsSubmitted).toBeGreaterThan(0);
    expect(getChannelMetrics(workerChannel)!.read().sessionsStarted).toBe(1);
    expect(hostLog.read(16).some((event) => event.kind === 'sessionActivated')).toBe(true);
    expect(scopeLog.read(16).some((event) => event.kind === 'sessionActivated')).toBe(true);
  });

  it('should_create_independent_monitoring_handles_per_accepted_listener_scope', async () => {
    const server = createFakeWorker();
    const serverHost = createHost(server, {});
    const scopes: WorkerScope[] = [];
    let factoryCalls = 0;
    const stop = WorkerBootstrap.listen(server.scope, {
      setup: (ports) =>
        claimAll(ports, () => {
          factoryCalls++;

          return { metrics: collectTransportMetrics, logging: createEventLog({ level: 'information', capacity: 8 }) };
        }),
      handleScope: (scope) => {
        new WorkerChannel(scope.transport, NO_CHECKS).use(new Echoer());
        scopes.push(scope);
      }
    });

    onTestFinished(() => {
      stop();
      serverHost.close();
    });

    const client = createFakeWorker();

    createHost(client, {}, { ports: [{ channelId: Echo.channelId, port: serverHost.open() }] });

    const clientScope = await acceptScope(client.scope, { metrics: collectTransportMetrics });
    const channel = new PageChannel(clientScope.findPortTransport(Echo)!, NO_CHECKS);

    await expect(channel.send(new Shout({ text: 'listener-metrics' }))).resolves.toBe('listener-metrics');
    expect(factoryCalls).toBe(2);
    expect(scopes).toHaveLength(2);
    expect(getTransportMetrics(scopes[0]!.transport)!.read().recordsReceived).toBe(0);
    expect(getTransportMetrics(scopes[1]!.transport)!.read().recordsReceived).toBeGreaterThan(0);
    expect(getTransportMetrics(clientScope.findPortTransport(Echo)!)!.read().recordsSubmitted).toBeGreaterThan(0);
  });
});
