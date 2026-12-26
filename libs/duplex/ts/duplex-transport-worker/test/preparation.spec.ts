import { ErrorCode, Role } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import { defineObservation } from '@typeport/duplex-transport/observation';
import { BATCH_RECEIVED } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { PortDriver } from '../src/index.js';
import { CLIENT, createDriver, createHost, declareRelay, PROVIDER, startTransport } from './support/attach.js';
import { PageChannel, Shout } from './support/echo.client.generated.js';
import { createFakeWorker, Echoer, NO_CHECKS } from './support/echo.js';
import { Echo, WorkerChannel } from './support/echo.provider.generated.js';
import { collectTransportMetrics, getTransportMetrics } from './support/monitoring.js';
import { createPorts } from './support/ports.js';
import { TestTarget } from './support/target.js';

describe('PortDriver.prepare', () => {
  it.each(['reserved', 'direct'])('should_start_a_%s_port_paused_without_reading_or_acknowledging', async (mode) => {
    const target = new TestTarget();
    const options = { metrics: collectTransportMetrics };
    const owner =
      mode === 'reserved'
        ? PortDriver.prepare(target, [PROVIDER], options)
        : Transport.prepare(new PortDriver(target, [PROVIDER]), options);
    const metrics = getTransportMetrics(owner.transport)!;

    target.start.mockImplementationOnce(() => target.dispatch(Uint8Array.of(1, 0)));
    owner.transport.pauseReading();
    owner.transport.pauseReading();
    owner.start();
    await Promise.resolve();
    owner.transport.resumeReading();
    expect(metrics.read().recordsReceived).toBe(0);
    expect(target.postMessage).not.toHaveBeenCalled();
    expect(() => PortDriver.prepare(target, [CLIENT])).toThrow('active transport');
    owner.transport.resumeReading();
    expect(metrics.read().recordsReceived).toBe(1);
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVED);
    owner.dispose();
  });

  it('should_discard_a_batch_held_during_startup_on_disposal', () => {
    const target = new TestTarget();
    const owner = PortDriver.prepare(target, [PROVIDER], { metrics: collectTransportMetrics });

    owner.transport.pauseReading();
    owner.start();
    target.dispatch(Uint8Array.of(1, 0));
    owner.dispose();
    owner.transport.resumeReading();
    expect(getTransportMetrics(owner.transport)!.read().recordsReceived).toBe(0);
    expect(target.postMessage).not.toHaveBeenCalledWith(BATCH_RECEIVED);
    PortDriver.prepare(target, [CLIENT]).dispose();
  });

  it('should_process_receipts_on_a_real_port_while_the_first_inbound_batch_waits', async () => {
    const { port1, port2 } = createPorts();
    const driver = new PortDriver(port1, [CLIENT]);
    const owner = Transport.prepare(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(owner.transport)!;
    const received = vi.fn();

    onTestFinished(owner.dispose);
    port2.onmessage = ({ data }) => {
      received(data);
      if (!(data instanceof Uint8Array)) return;
      port2.postMessage(BATCH_RECEIVED);
    };

    port2.postMessage(Uint8Array.of(1, 0));
    owner.transport.pauseReading();
    new PageChannel(owner.transport, NO_CHECKS);
    owner.start();
    await owner.transport.drain();
    expect(driver.isWritable).toBe(true);
    expect(received).toHaveBeenCalledExactlyOnceWith(expect.any(Uint8Array));
    expect(metrics.read().recordsReceived).toBe(0);
    owner.transport.resumeReading();
    expect(metrics.read().recordsReceived).toBe(1);
    await vi.waitFor(() => expect(received).toHaveBeenLastCalledWith(BATCH_RECEIVED));
  });

  it('should_reserve_a_constructed_driver_before_preparation_and_refuse_transfer_until_disposal', () => {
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

  it('should_prevent_replacement_until_the_receipt_deferred_during_start_is_posted', async () => {
    const target = new TestTarget();
    const owner = Transport.prepare(new PortDriver(target, [CLIENT]));

    target.start.mockImplementationOnce(() => target.dispatch(Uint8Array.of(1, 2)));
    owner.start();
    expect(() => new PortDriver(target, [PROVIDER])).toThrow('active transport');
    await Promise.resolve();
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVED);

    const next = new PortDriver(target, [PROVIDER]);

    expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(target.listeners.size).toBe(0);
    next.dispose();
  });

  it('should_not_transfer_a_port_claimed_by_a_channel_factory', () => {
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

  it('should_own_the_port_but_stay_silent_until_start', async () => {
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

  it('should_return_an_unstarted_port_without_telling_its_peer', () => {
    const target = new TestTarget();
    const owner = PortDriver.prepare(target, [CLIENT]);

    owner.dispose();
    owner.dispose();
    expect(target.postMessage).not.toHaveBeenCalled();
    expect(() => owner.start()).toThrow();
    PortDriver.prepare(target, [PROVIDER]).dispose();
  });

  it('should_return_the_port_if_the_transport_options_are_invalid', () => {
    const target = new TestTarget();
    const logging = defineObservation('events', () => {
      throw new RangeError('invalid log');
    });

    expect(() => PortDriver.prepare(target, [CLIENT], { logging })).toThrow(RangeError);
    PortDriver.prepare(target, [CLIENT]).dispose();
  });

  it('should_deliver_input_that_arrives_during_start_to_the_registered_channel', async () => {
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

  it('should_keep_a_full_sender_waiting_until_the_reader_resumes', async () => {
    const { port1, port2 } = createPorts();
    const driver = new PortDriver(port1, [CLIENT]);
    const client = Transport.prepare(driver, { metrics: collectTransportMetrics });
    const provider = PortDriver.prepare(port2, [PROVIDER], { metrics: collectTransportMetrics });
    const page = new PageChannel(client.transport, NO_CHECKS);

    new WorkerChannel(provider.transport, { ...NO_CHECKS, routers: [new Echoer()] });
    provider.start();
    client.start();
    await page.send(new Shout({ text: 'open' }));
    provider.transport.pauseReading();

    const before = getTransportMetrics(provider.transport)!.read().recordsReceived;
    const replies: Promise<string>[] = [];

    for (let index = 0; index < 20; index++) {
      replies.push(page.send(new Shout({ text: String(index) })));
      await new Promise((resolve) => setTimeout(resolve));
    }

    expect(getTransportMetrics(provider.transport)!.read().recordsReceived - before).toBeLessThanOrEqual(1);
    expect(driver.isWritable).toBe(false);
    provider.transport.resumeReading();
    await expect(Promise.all(replies)).resolves.toEqual(Array.from({ length: 20 }, (_, index) => String(index)));
    expect(client.transport.endReason).toBeUndefined();
  });

  it('should_withhold_the_receipt_of_a_relayed_batch_until_its_destination_takes_it', async () => {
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
    port.postMessage(BATCH_RECEIVED);
    await vi.waitFor(() => expect(driver.isWritable).toBe(true));
  });
});
