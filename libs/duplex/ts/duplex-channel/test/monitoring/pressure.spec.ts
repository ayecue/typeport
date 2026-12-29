import { ErrorCode, Role } from '@typeport/duplex-core';
import { BATCH_RECEIVE_TAG } from '@typeport/duplex-local-messaging';
import { Relay } from '@typeport/duplex-relay';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { LogEventKind, takeLogReader } from '@typeport/duplex-event-log';
import { getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CHANNEL,
  CONNECTION,
  createBatch,
  logFrame,
  MemoryDriver,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { decode, encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { CONFIGURATIONS, monitoring } from '../support/monitoring.js';
import { deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { Status, TrackerChannel } from '@typeport/duplex-test-support/fixtures/tracking.provider';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe.each(CONFIGURATIONS)('pressure: transport=$transport channel=$channel events=$events', (config) => {
  it('should expire only overdue snapshots while output is blocked', () => {
    const { transportOptions, channelOptions } = monitoring(config);
    const driver = new MemoryDriver();
    const scheduler = new TurnScheduler();
    const transport = startTransport(driver, { ...transportOptions, scheduler });
    const metrics = getTransportMetrics(transport);
    const limits = { keys: 2, bytes: 160, updateBytes: 80 };
    const snapshots = new SnapshotStrategy(limits);
    const tracker = new TrackerChannel(transport, channelOptions);
    const fresh = new Status({ entityId: 2, text: 'fresh' });

    transport.registerStrategy(snapshots);
    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    scheduler.drainDeferred();
    driver.take();
    tracker.bindDelivery(Status, SnapshotStrategy, { limits, interval: 40, maxAge: 100 });
    tracker.submitDelivery(new Status({ entityId: 1, text: 'stale' }));
    scheduler.advanceTime(10);
    tracker.submitDelivery(fresh);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    scheduler.advanceTime(89);
    scheduler.drainDeferred();
    expect(snapshots.getStats()).toMatchObject({ expired: 0, pendingKeys: 2 });
    expect(metrics?.read().pendingStrategyBytes).toBe(config.transport ? snapshots.getStats().pendingBytes : undefined);

    scheduler.advanceTime(1);
    scheduler.drainDeferred();
    expect(snapshots.getStats()).toMatchObject({ expired: 1, pendingKeys: 1, committed: 0 });
    expect(driver.take()).toEqual([]);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([{ body: encodeBody(fresh) }]);
    expect(snapshots.getStats()).toMatchObject({ expired: 1, pendingBytes: 0, committed: 1 });
    expect(metrics?.read().pendingStrategyBytes).toBe(config.transport ? 0 : undefined);
    expect(getChannelMetrics(tracker)?.read().overloadReturns).toBe(config.channel ? 0 : undefined);
    driver.disconnect();
    expect(scheduler.timerCount).toBe(0);
  });

  it('should pause until the relay receipt and never replay rejected sends', async () => {
    const { transportOptions, channelOptions } = monitoring(config, 2);
    const driver = new MemoryDriver();
    const transport = startTransport(driver, transportOptions);
    const metrics = getTransportMetrics(transport);
    const log = takeLogReader(transport);
    const user = new UserChannel(transport, channelOptions);
    const relay = Relay.attach(transport, CHANNEL, Role.Provider);
    const pause = vi.spyOn(driver, 'pause');
    const resume = vi.spyOn(driver, 'resume');
    const resumed = new Promise<void>((resolve) => resume.mockImplementationOnce(resolve));
    const received = new Promise<unknown>((resolve) => {
      relay.port.onmessage = ({ data }) => resolve(data);
    });

    try {
      await settle();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      await settle();
      driver.take();

      const frame = logFrame('forward once');

      driver.deliver(Role.Provider, CONNECTION, frame);
      expect(decode(await received)).toEqual(createBatch(Role.Client, CONNECTION, frame));
      expect(pause).toHaveBeenCalledOnce();
      expect(metrics?.read().readPauseActive).toBe(config.transport ? true : undefined);
      driver.queuedBytes = MAX_BUFFERED_BYTES;
      for (let i = 0; i < 3; i++) {
        expect(() => user.send(new Log({ text: `drop:${i}` }))).toThrow(
          expect.objectContaining({ code: ErrorCode.Overload })
        );
      }

      driver.queuedBytes = 0;
      driver.resumeWrites();
      await settle();
      expect(driver.take()).toEqual([]);
      expect(resume).not.toHaveBeenCalled();
      relay.port.postMessage(BATCH_RECEIVE_TAG);
      await resumed;
      expect(resume).toHaveBeenCalledOnce();
      expect(metrics?.read().readPauseActive).toBe(config.transport ? false : undefined);
      expect(metrics?.read().readPauses).toBe(config.transport ? 1 : undefined);
      expect(getChannelMetrics(user)?.read().overloadReturns).toBe(config.channel ? 3 : undefined);
      user.send(new Log({ text: 'accepted' }));
      await transport.drain();
      expect(driver.take().flatMap(({ frames }) => frames)).toEqual([logFrame('accepted')]);
      driver.disconnect();
      expect(log?.lostEvents).toBe(config.events ? 1 : undefined);
      expect(log?.read().map(({ kind }) => kind)).toEqual(
        config.events ? [LogEventKind.ChannelClosure, LogEventKind.TransportError] : undefined
      );
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });
});
