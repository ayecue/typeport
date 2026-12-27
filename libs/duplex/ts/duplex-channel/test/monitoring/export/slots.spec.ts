import { RegistrationStatus } from '../../../examples/monitoring/sampler/registration.js';
import { createEventLog } from '@typeport/duplex-event-log';
import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { describe, expect, it, vi } from 'vitest';

import { SlotPool } from '../../../examples/monitoring/sinks/slots/pool.js';
import { UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { NO_CHECKS, MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import { ExportSetup } from '../../support/export.js';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

describe('export slots shared by several owners', () => {
  it('should export every sampler that shares a sink with default options', () => {
    const setup = new ExportSetup();
    const samplers = Array.from({ length: 3 }, () => setup.createSampler());

    for (const sampler of samplers) sampler.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    expect(samplers.map((sampler) => sampler.sampleNow())).toEqual([true, false, false]);
    setup.sink.resume();
    expect(samplers.map((sampler) => sampler.sampleNow())).toEqual([false, true, true]);
    expect(new Set(setup.batches.map((batch) => batch.ownerId)).size).toBe(3);
  });

  it('should release the turn of an owner that unregisters its last reader', () => {
    const setup = new ExportSetup();
    const active = setup.createSampler();
    const idle = setup.createSampler();

    active.registerTransport(ExportSetup.createTransport());

    const handle = idle.registerTransport(ExportSetup.createTransport());

    setup.sink.pause();
    active.sampleNow();
    expect(idle.sampleNow()).toBe(false);
    setup.sink.resume();
    handle.unregister();
    expect(active.sampleNow()).toBe(true);
  });

  it('should release the turn of an owner that stops', async () => {
    const setup = new ExportSetup();
    const active = setup.createSampler();
    const stopped = setup.createSampler();

    active.registerTransport(ExportSetup.createTransport());
    stopped.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    active.sampleNow();
    expect(stopped.sampleNow()).toBe(false);

    const report = await stopped.stop(0);

    expect(report).toMatchObject({ drained: false, omittedSamples: 1 });
    setup.sink.resume();
    expect(active.sampleNow()).toBe(true);
  });

  it('should expire the turn of an owner that no longer ticks', () => {
    const setup = new ExportSetup();
    const active = setup.createSampler({ intervalMs: 100 });
    const silent = setup.createSampler({ intervalMs: 1000 });

    active.registerTransport(ExportSetup.createTransport());
    silent.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    active.sampleNow();
    silent.sampleNow();
    setup.sink.resume();
    setup.now = 1999;
    expect(active.sampleNow()).toBe(false);
    setup.now = 2000;
    expect(active.sampleNow()).toBe(true);
  });

  it('should keep the turn of a slow owner that still ticks', () => {
    const setup = new ExportSetup();
    const fast = setup.createSampler({ intervalMs: 100 });
    const slow = setup.createSampler({ intervalMs: 1000 });

    fast.registerTransport(ExportSetup.createTransport());
    slow.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    fast.sampleNow();
    slow.sampleNow();
    setup.sink.resume();
    for (setup.now = 100; setup.now < 1000; setup.now += 100) expect(fast.sampleNow()).toBe(false);
    expect(slow.sampleNow()).toBe(true);
    expect(fast.sampleNow()).toBe(true);
  });

  it('should grant slots beyond those that waiting owners need', () => {
    const pool = new SlotPool({ maxSlots: 2, clock: () => 0 });
    const [first, second, third, fourth] = Array.from({ length: 4 }, () => pool.registerOwner(1000)!);
    const slots = [pool.tryReserve(first!, false)!, pool.tryReserve(second!, false)!];

    expect(pool.tryReserve(third!, false)).toBeUndefined();
    for (const slot of slots) pool.release(slot);
    expect(pool.tryReserve(fourth!, false)).toBeDefined();
    expect(pool.tryReserve(first!, false)).toBeUndefined();
    expect(pool.tryReserve(third!, false)).toBeDefined();
  });

  it('should let a stopping owner pass waiting owners', async () => {
    const setup = new ExportSetup();
    const stopping = setup.createSampler();
    const waiting = setup.createSampler();

    stopping.registerTransport(ExportSetup.createTransport());
    waiting.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    stopping.sampleNow();
    waiting.sampleNow();
    setup.sink.resume();
    expect((await stopping.stop(0)).drained).toBe(true);
    expect(waiting.sampleNow()).toBe(true);
  });

  it('should bound owners and leave the log reader of a rejected transport', async () => {
    const setup = new ExportSetup({ maxOwners: 1 });
    const first = setup.createSampler();
    const second = setup.createSampler();
    const transport = ExportSetup.createTransport({ logger: createEventLog() });

    first.registerTransport(ExportSetup.createTransport());
    expect(second.registerTransport(transport).status).toBe(RegistrationStatus.Full);
    await first.stop();
    expect(second.registerTransport(transport).status).toBe(RegistrationStatus.Registered);
  });

  it('should return the place of an owner whose last transport unregistered or ended', () => {
    const setup = new ExportSetup({ maxOwners: 1 });
    const [first, second, third] = Array.from({ length: 3 }, () => setup.createSampler());
    const driver = new MemoryDriver();
    const ended = startTransport(driver, { metrics: collectTransportMetrics });

    new UserChannel(ended, NO_CHECKS);

    first!.registerTransport(ExportSetup.createTransport()).unregister();
    expect(second!.registerTransport(ended).status).toBe(RegistrationStatus.Registered);
    expect(third!.registerTransport(ExportSetup.createTransport()).status).toBe(RegistrationStatus.Full);
    driver.disconnect();
    second!.sampleNow();
    expect(third!.registerTransport(ExportSetup.createTransport()).status).toBe(RegistrationStatus.Registered);
    expect(first!.registerTransport(ExportSetup.createTransport()).status).toBe(RegistrationStatus.Full);
  });

  it('should return the place that a transport without monitoring never used', () => {
    const setup = new ExportSetup({ maxOwners: 1 });
    const scheduleInterval = vi.fn(() => () => {});
    const first = setup.createSampler({ scheduleInterval });

    expect(first.registerTransport(ExportSetup.createTransport({})).status).toBe(RegistrationStatus.Disabled);
    expect(scheduleInterval).not.toHaveBeenCalled();
    expect(setup.createSampler().registerTransport(ExportSetup.createTransport()).status).toBe(
      RegistrationStatus.Registered
    );
  });

  it('should count an outstanding batch towards an owner that was idle', () => {
    const setup = new ExportSetup({ maxSlots: 2, maxOwners: 2 });
    const returning = setup.createSampler();
    const waiting = setup.createSampler();
    const handle = returning.registerTransport(ExportSetup.createTransport());

    waiting.registerTransport(ExportSetup.createTransport());
    setup.sink.pause();
    expect(returning.sampleNow()).toBe(true);
    handle.unregister();
    expect(setup.sink.getStatistics().inFlightSlots).toBe(1);
    expect(returning.registerTransport(ExportSetup.createTransport()).status).toBe(RegistrationStatus.Registered);
    expect(returning.sampleNow()).toBe(false);
    expect(waiting.sampleNow()).toBe(true);
    setup.sink.resume();
    expect(returning.sampleNow()).toBe(true);
    expect(setup.batches.map(({ ownerId, sequence }) => [ownerId, sequence])).toEqual([
      [1, 1],
      [2, 1],
      [1, 2]
    ]);
  });

  it('should queue an owner that was idle behind waiting owners', () => {
    const setup = new ExportSetup();
    const [active, returning, waiting] = Array.from({ length: 3 }, () => setup.createSampler());

    active!.registerTransport(ExportSetup.createTransport());
    waiting!.registerTransport(ExportSetup.createTransport());

    const handle = returning!.registerTransport(ExportSetup.createTransport());

    setup.sink.pause();
    expect([active, returning, waiting].map((sampler) => sampler!.sampleNow())).toEqual([true, false, false]);
    handle.unregister();
    returning!.registerTransport(ExportSetup.createTransport());
    setup.sink.resume();
    expect([returning, waiting, returning].map((sampler) => sampler!.sampleNow())).toEqual([false, true, true]);
  });
});
