import { ErrorCode, Role } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { BATCH_RECEIVE_TAG } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { PortDriver } from '../src/index.js';
import { CLIENT, createDriver, createHost, declareRelay, PROVIDER, startTransport } from './support/attach.js';
import { PageChannel, Shout } from '@typeport/duplex-test-support/fixtures/echo.client';
import { createFakeWorker, Echoer, NO_CHECKS } from './support/echo.js';
import { Echo, WorkerChannel } from '@typeport/duplex-test-support/fixtures/echo.provider';
import { collectTransportMetrics, getTransportMetrics } from './support/monitoring.js';
import { createPorts } from '@typeport/duplex-test-support/harness/ports';
import { TestTarget } from './support/target.js';

describe('PortDriver.prepare', () => {
  it.each(['reserved', 'direct'])('should start a %s port paused without reading or acknowledging', async (mode) => {
    const target = new TestTarget();
    const options = { metrics: collectTransportMetrics };
    const owner =
      mode === 'reserved'
        ? PortDriver.prepare(target, [PROVIDER], options)
        : Transport.prepare(new PortDriver(target, [PROVIDER]), options);
    const metrics = getTransportMetrics(owner.transport)!;

    target.start.mockImplementationOnce(() => target.dispatch(Uint8Array.of(1, 0)));
    owner.transport.pause();
    owner.transport.pause();
    owner.start();
    await Promise.resolve();
    owner.transport.resume();
    expect(metrics.read().recordsReceived).toBe(0);
    expect(target.postMessage).not.toHaveBeenCalled();
    expect(() => PortDriver.prepare(target, [CLIENT])).toThrow('active transport');
    owner.transport.resume();
    expect(metrics.read().recordsReceived).toBe(1);
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVE_TAG);
    owner.dispose();
  });

  it('should discard a batch held during startup on disposal', () => {
    const target = new TestTarget();
    const owner = PortDriver.prepare(target, [PROVIDER], { metrics: collectTransportMetrics });

    owner.transport.pause();
    owner.start();
    target.dispatch(Uint8Array.of(1, 0));
    owner.dispose();
    owner.transport.resume();
    expect(getTransportMetrics(owner.transport)!.read().recordsReceived).toBe(0);
    expect(target.postMessage).not.toHaveBeenCalledWith(BATCH_RECEIVE_TAG);
    PortDriver.prepare(target, [CLIENT]).dispose();
  });

  it('should process receipts on a real port while the first inbound batch waits', async () => {
    const { port1, port2 } = createPorts();
    const driver = new PortDriver(port1, [CLIENT]);
    const owner = Transport.prepare(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(owner.transport)!;
    const received = vi.fn();

    onTestFinished(owner.dispose);
    port2.onmessage = ({ data }) => {
      received(data);
      if (!(data instanceof Uint8Array)) return;
      port2.postMessage(BATCH_RECEIVE_TAG);
    };

    port2.postMessage(Uint8Array.of(1, 0));
    owner.transport.pause();
    new PageChannel(owner.transport, NO_CHECKS);
    owner.start();
    await owner.transport.drain();
    expect(driver.isWritable).toBe(true);
    expect(received).toHaveBeenCalledExactlyOnceWith(expect.any(Uint8Array));
    expect(metrics.read().recordsReceived).toBe(0);
    owner.transport.resume();
    expect(metrics.read().recordsReceived).toBe(1);
    await vi.waitFor(() => expect(received).toHaveBeenLastCalledWith(BATCH_RECEIVE_TAG));
  });

  it('should reserve a constructed driver before preparation and refuse transfer until disposal', () => {
    const { port1 } = createPorts();
    const worker = createFakeWorker();
    const driver = new PortDriver(port1, [CLIENT]);

    expect(() => PortDriver.prepare(port1, [PROVIDER])).toThrow('active transport');

    const owner = Transport.prepare(driver);

    expect(() => new PortDriver(port1, [PROVIDER])).toThrow('active transport');
    expect(() => createHost(worker, {}, { ports: [{ channelId: 7, port: port1 }] })).toThrow('active transport');
    expect(worker.postedMessages).toEqual([]);
    owner.dispose();
    PortDriver.prepare(port1, [PROVIDER]).dispose();
  });

  it('should prevent replacement until the receipt deferred during start is posted', async () => {
    const target = new TestTarget();
    const owner = Transport.prepare(new PortDriver(target, [CLIENT]));

    target.start.mockImplementationOnce(() => target.dispatch(Uint8Array.of(1, 2)));
    owner.start();
    expect(() => new PortDriver(target, [PROVIDER])).toThrow('active transport');
    await Promise.resolve();
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVE_TAG);

    const next = new PortDriver(target, [PROVIDER]);

    expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(target.listeners.size).toBe(0);
    next.dispose();
  });

  it('should not transfer a port claimed by a channel factory', () => {
    const { port1 } = createPorts();
    const worker = createFakeWorker();
    const close = vi.fn();
    const createChannel = () => {
      const owner = Transport.prepare(new PortDriver(port1, [CLIENT]));

      onTestFinished(() => owner.dispose());

      return { close };
    };

    expect(() => createHost(worker, { channel: createChannel }, { ports: [{ channelId: 7, port: port1 }] })).toThrow(
      'active transport'
    );
    expect(worker.postedMessages).toEqual([]);
    expect(worker.listenerCount).toBe(0);
    expect(close).toHaveBeenCalledOnce();
    expect(() => new PortDriver(port1, [PROVIDER])).toThrow('active transport');
  });

  it('should own the port but stay silent until start', async () => {
    const target = new TestTarget();
    const owner = PortDriver.prepare(target, [CLIENT]);

    new PageChannel(owner.transport, NO_CHECKS);
    await new Promise((resolve) => setTimeout(resolve));
    expect(target.listeners.size).toBe(0);
    expect(target.start).not.toHaveBeenCalled();
    expect(target.postMessage).not.toHaveBeenCalled();
    expect(() => PortDriver.prepare(target, [PROVIDER])).toThrow('active transport');

    owner.start();
    await vi.waitFor(() => expect(target.postMessage).toHaveBeenCalledOnce());
    expect(target.listeners.size).toBe(1);
    expect(() => owner.start()).toThrow();
    owner.dispose();
    expect(target.listeners.size).toBe(0);
  });

  it('should return an unstarted port without telling its peer', () => {
    const target = new TestTarget();
    const owner = PortDriver.prepare(target, [CLIENT]);

    owner.dispose();
    owner.dispose();
    expect(target.postMessage).not.toHaveBeenCalled();
    expect(() => owner.start()).toThrow();
    PortDriver.prepare(target, [PROVIDER]).dispose();
  });

  it('should return the port if the transport options are invalid', () => {
    const target = new TestTarget();
    const logger = defineObservation('events', () => {
      throw new RangeError('invalid log');
    });

    expect(() => PortDriver.prepare(target, [CLIENT], { logger })).toThrow(RangeError);
    PortDriver.prepare(target, [CLIENT]).dispose();
  });

  it('should deliver input that arrives during start to the registered channel', async () => {
    const { port1, port2 } = createPorts();
    const client = PortDriver.prepare(port1, [CLIENT]);
    const reply = new PageChannel(client.transport, NO_CHECKS).send(new Shout({ text: 'early' }));

    client.start();
    await new Promise((resolve) => setTimeout(resolve, 10));

    const provider = PortDriver.prepare(port2, [PROVIDER]);

    new WorkerChannel(provider.transport, { ...NO_CHECKS, routers: [new Echoer()] });
    provider.start();
    await expect(reply).resolves.toBe('early');
  });

  it('should keep a full sender waiting until the reader resumes', async () => {
    const { port1, port2 } = createPorts();
    const driver = new PortDriver(port1, [CLIENT]);
    const client = Transport.prepare(driver, { metrics: collectTransportMetrics });
    const provider = PortDriver.prepare(port2, [PROVIDER], { metrics: collectTransportMetrics });
    const page = new PageChannel(client.transport, NO_CHECKS);

    new WorkerChannel(provider.transport, { ...NO_CHECKS, routers: [new Echoer()] });
    provider.start();
    client.start();
    await page.send(new Shout({ text: 'open' }));
    provider.transport.pause();

    const before = getTransportMetrics(provider.transport)!.read().recordsReceived;
    const replies: Promise<string>[] = [];

    for (let index = 0; index < 20; index++) {
      replies.push(page.send(new Shout({ text: String(index) })));
      await new Promise((resolve) => setTimeout(resolve));
    }

    expect(getTransportMetrics(provider.transport)!.read().recordsReceived - before).toBeLessThanOrEqual(1);
    expect(driver.isWritable).toBe(false);
    provider.transport.resume();
    await expect(Promise.all(replies)).resolves.toEqual(Array.from({ length: 20 }, (_, index) => String(index)));
    expect(client.transport.endReason).toBeUndefined();
  });

  it('should withhold the receipt of a relayed batch until its destination takes it', async () => {
    const { port1, port2 } = createPorts();
    const driver = new PortDriver(port1, [CLIENT]);
    const client = Transport.prepare(driver);
    const { port, owner } = declareRelay(startTransport(createDriver(port2)), Echo.channelId, Role.Provider);
    const received = vi.fn();

    onTestFinished(() => {
      owner!.close(ErrorCode.ClosedChannel);
      port.close();
      client.dispose();
    });
    port.addEventListener('message', received);
    port.start();
    new PageChannel(client.transport, NO_CHECKS);
    client.start();
    await vi.waitFor(() => expect(received).toHaveBeenCalledOnce());
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(driver.isWritable).toBe(false);
    port.postMessage(BATCH_RECEIVE_TAG);
    await vi.waitFor(() => expect(driver.isWritable).toBe(true));
  });
});
