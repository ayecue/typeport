import { ErrorCode, Role } from '@typeport/duplex-core';
import { BATCH_RECEIVED } from '@typeport/duplex-local-messaging';
import { Relay } from '@typeport/duplex-relay';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { Snapshots } from '@typeport/duplex-strategy-snapshot';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { takeLogReader } from '@typeport/duplex-event-log';
import { getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { TurnScheduler } from '../../../duplex-transport/test/support/scheduler.js';
import { Log, UserChannel } from '../calculator.client.generated.js';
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
} from '../support/channel.js';
import { decode, encodeBody } from '../support/frames.js';
import { CONFIGURATIONS, monitoring } from '../support/monitoring.js';
import { deliverTracking } from '../support/tracking.js';
import { startTransport } from '../support/transport.js';
import { Status, TrackerChannel } from '../tracking.provider.generated.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe.each(CONFIGURATIONS)('pressure: transport=$transport channel=$channel events=$events', (config) => {
  it('should_expire_only_overdue_snapshots_while_output_is_blocked', () => {
    const { transportOptions, channelOptions } = monitoring(config);
    const driver = new MemoryDriver();
    const scheduler = new TurnScheduler();
    const transport = startTransport(driver, { ...transportOptions, scheduler });
    const metrics = getTransportMetrics(transport);
    const limits = { keys: 2, bytes: 160, updateBytes: 80 };
    const snapshots = new Snapshots(limits);
    const tracker = new TrackerChannel(transport, channelOptions);
    const fresh = new Status({ entityId: 2, text: 'fresh' });

    transport.registerStrategy(snapshots);
    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    scheduler.drainDeferred();
    driver.take();
    tracker.bindDelivery(Status, Snapshots, { limits, interval: 40, maxAge: 100 });
    tracker.offerDelivery(new Status({ entityId: 1, text: 'stale' }));
    scheduler.advanceTime(10);
    tracker.offerDelivery(fresh);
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

  it('should_pause_until_the_relay_receipt_and_never_replay_rejected_sends', async () => {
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
      relay.port.postMessage(BATCH_RECEIVED);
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
        config.events ? ['channelClosed', 'transportError'] : undefined
      );
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });
});
