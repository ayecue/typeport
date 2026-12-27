import { SampleState } from '@typeport/duplex-transport/observation';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { FailureCategory, type Receiver } from '@typeport/duplex-transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { LogEventKind, takeLogReader } from '@typeport/duplex-event-log';
import { getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { Add, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  CONNECTION,
  MemoryDriver,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { Collector } from '@typeport/duplex-test-support/collector';
import { CONFIGURATIONS, monitoring } from '../support/monitoring.js';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

describe('monitoring lifecycle', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  describe.each(CONFIGURATIONS)('lifecycle: transport=$transport channel=$channel events=$events', (config) => {
    it('should publish each activation before the ack hook even when the wire ID repeats', () => {
      const { transportOptions, channelOptions } = monitoring(config);
      const driver = new MemoryDriver();
      const scheduler = new TurnScheduler();
      const transport = startTransport(driver, { ...transportOptions, scheduler });
      const calculator = new CalculatorChannel(transport, channelOptions);
      const metrics = getChannelMetrics(calculator);
      const log = takeLogReader(transport);
      const activations: unknown[] = [];

      calculator.subscribeAck(() => {
        activations.push([
          calculator.connection,
          metrics?.read().sessionSequence,
          log?.read().map(({ kind, sessionSequence }) => [kind, sessionSequence])
        ]);
        if (activations.length !== 2) return;
        calculator.close();
      });
      driver.deliver(Role.Provider, NO_CONNECTION, open(1));
      scheduler.drainDeferred();
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
      driver.deliver(Role.Provider, NO_CONNECTION, open(2));
      scheduler.drainDeferred();

      expect(activations).toEqual([
        [CONNECTION, config.channel ? 1 : undefined, config.events ? [[LogEventKind.SessionActivation, 1]] : undefined],
        [
          CONNECTION,
          config.channel ? 2 : undefined,
          config.events
            ? [
                [LogEventKind.SessionEnd, 1],
                [LogEventKind.SessionActivation, 2]
              ]
            : undefined
        ]
      ]);
      expect(calculator.closeReason).toBe(ErrorCode.ClosedChannel);
      expect(metrics?.read().sessionsEnded).toBe(config.channel ? 2 : undefined);
      expect(log?.read().map(({ kind, sessionSequence }) => [kind, sessionSequence])).toEqual(
        config.events ? [[LogEventKind.ChannelClosure, 2]] : undefined
      );
    });

    it('should finish pending calls and freeze observations when write and cleanup throw', async () => {
      const { transportOptions, channelOptions } = monitoring(config);
      const driver = new MemoryDriver();
      const scheduler = new TurnScheduler();
      const subscribe = driver.open.bind(driver);
      let receiver!: Receiver;

      vi.spyOn(driver, 'reportsSubmissionFailures', 'get').mockReturnValue(true);
      driver.open = (target) => {
        receiver = target;

        const unsubscribe = subscribe(target);

        return () => {
          unsubscribe();
          throw new Error('cleanup');
        };
      };

      const transport = startTransport(driver, { ...transportOptions, scheduler });
      const user = new UserChannel(transport, channelOptions);
      const metrics = getTransportMetrics(transport);
      const channel = getChannelMetrics(user);
      const log = takeLogReader(transport);
      const reasons: ErrorCode[] = [];

      user.subscribeClose(({ reason }) => reasons.push(reason));
      scheduler.drainDeferred();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      scheduler.drainDeferred();
      driver.submit = () => {
        throw new Error('write');
      };

      const reply = user.send(new Add({ a: 2n, b: 3n }));

      expect(() => scheduler.drainDeferred()).toThrow('cleanup');
      await expect(reply).rejects.toMatchObject({ code: ErrorCode.ConnectionLoss });
      expect(driver.isOpen).toBe(false);
      expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);

      const final = metrics?.read();
      const closed = channel?.read();

      if (config.transport) {
        expect(final).toMatchObject({
          state: SampleState.End,
          failureCategory: FailureCategory.Write,
          recordsSubmitted: 2,
          recordsCompleted: 1,
          submissionFailures: 1,
          attachedChannels: 1,
          gaugesAtTeardownStart: true
        });
      }

      if (config.channel) {
        expect(closed).toMatchObject({
          state: SampleState.End,
          sessionsEnded: 1,
          outboundRequests: 1,
          closeReason: ErrorCode.ConnectionLoss
        });
      }

      if (config.events) {
        expect(log?.endDetails).toEqual({ reason: ErrorCode.ConnectionLoss, failureCategory: FailureCategory.Write });
        expect(log?.read().map(({ kind }) => kind)).toEqual([
          LogEventKind.SessionActivation,
          LogEventKind.ChannelClosure,
          LogEventKind.TransportError
        ]);
      }

      receiver.completeWrite?.(2);
      receiver.handleDisconnect(ErrorCode.Panic);
      receiver.receive(new Uint8Array());
      expect(reasons).toEqual([ErrorCode.ConnectionLoss]);
      expect(metrics?.read()).toEqual(final);
      expect(channel?.readDetailed()).toEqual(closed);
      expect(log?.unreadCount).toBe(config.events ? 0 : undefined);
      expect(scheduler.timerCount).toBe(0);
    });
  });

  it('should distinguish collected live owners from observed shutdown with shared options', async () => {
    const collector = new Collector();
    const { transportOptions, channelOptions } = monitoring({ transport: true, channel: true, events: true });

    function readers(disconnect: boolean) {
      const driver = new MemoryDriver();
      const scheduler = new TurnScheduler();
      const transport = startTransport(driver, { ...transportOptions, scheduler });
      const user = new UserChannel(transport, channelOptions);

      scheduler.drainDeferred();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      scheduler.drainDeferred();
      if (disconnect) driver.disconnect();

      return {
        transport: getTransportMetrics(transport)!,
        channel: getChannelMetrics(user)!,
        log: takeLogReader(transport)!
      };
    }

    const live = readers(false);
    const ended = readers(true);

    expect(live.transport.read().state).toBe(SampleState.Live);
    expect(live.channel.read().state).toBe(SampleState.Live);
    await collector.collect();
    expect(live.transport.read()).toMatchObject({
      state: SampleState.Detached,
      recordsReceived: 1,
      attachedChannels: undefined
    });
    expect(live.channel.readDetailed()).toMatchObject({
      state: SampleState.Detached,
      sessionsStarted: 1,
      handshakeState: undefined
    });
    expect(live.log.isDetached).toBe(true);
    expect(live.log.read().map(({ kind }) => kind)).toEqual([LogEventKind.SessionActivation]);
    expect(ended.transport.read()).toMatchObject({ state: SampleState.End, endReason: ErrorCode.ConnectionLoss });
    expect(ended.channel.read()).toMatchObject({ state: SampleState.End, closeReason: ErrorCode.ConnectionLoss });
    expect(ended.log.isEnded).toBe(true);
    expect(ended.log.isDetached).toBe(false);
  });
});
