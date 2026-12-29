import { SampleState } from '@typeport/duplex-transport/observation';
import { HandshakeState } from '@typeport/duplex-transport';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import type { MetricsReader } from '@typeport/duplex-metrics-transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics, getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { LogLevel, LogEventKind, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { PortDriver } from '@typeport/duplex-transport-worker';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { SecurityRole } from '@typeport/duplex-security';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Collector } from '@typeport/duplex-test-support/collector';
import {
  FailureCategory,
  RuntimeScheduler,
  Submission,
  SubmissionKind,
  WriteCompletion,
  type Receiver,
  type TransportOptions
} from '@typeport/duplex-transport';
import { Add, Calculation, Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CalculatorChannel,
  CalculatorRouter,
  Confirm
} from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  CONNECTION,
  createBatch,
  logFrame,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encode, encodeFrame, encodeSlices } from '@typeport/duplex-test-support/harness/frames';
import { createSingleSliceBatch } from '../support/transport/batches.js';
import { CountedTransport } from '../support/monitoring/counted-transport.js';
import { ReportingDriver, UntrackedDriver } from '../support/monitoring/drivers.js';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { SchedulerOperation, FailingScheduler, TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import {
  CLIENT_IDENTITY,
  createIdentifiedSecurity,
  PROVIDER_IDENTITY
} from '@typeport/duplex-test-support/harness/security';

describe('transport metrics and late guards', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should show submission inside synchronous reply and count completion once', async () => {
    let seenDuringReply:
      { recordsSubmitted: number; bytesSubmitted: number; submittedRecordPending: boolean | undefined } | undefined;
    let metrics!: MetricsReader;

    class SyncReplyDriver extends MemoryDriver {
      override submit(batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;

        const snapshot = metrics.read();

        seenDuringReply = {
          recordsSubmitted: snapshot.recordsSubmitted,
          bytesSubmitted: snapshot.bytesSubmitted,
          submittedRecordPending: snapshot.submittedRecordPending
        };
        this.postedBatches.push(batch);
        this.deliver(Role.Client, NO_CONNECTION, ack());

        return Submission.COMPLETE;
      }
    }

    const driver = new SyncReplyDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    metrics = getTransportMetrics(transport)!;

    const user = new UserChannel(transport, NO_CHECKS);

    await settle();

    expect(seenDuringReply).toBeDefined();
    expect(seenDuringReply!.recordsSubmitted).toBe(1);
    expect(seenDuringReply!.bytesSubmitted).toBeGreaterThan(0);
    expect(seenDuringReply!.submittedRecordPending).toBe(true);

    const after = metrics.read();

    expect(after.recordsSubmitted).toBe(1);
    expect(after.recordsCompleted).toBe(1);
    expect(after.submittedRecordPending).toBe(false);
    expect(user.connection).toBe(CONNECTION);

    driver.completeWrite(driver.lastSequence);
    expect(metrics.read().recordsCompleted).toBe(1);
  });

  it('should measure byte length before port driver transfers buffer', async () => {
    const { port1, port2 } = new MessageChannel();

    onTestFinished(() => {
      port1.close();
      port2.close();
    });

    const receivedSizes: number[] = [];

    port2.addEventListener('message', ({ data }) => {
      if (!(data instanceof Uint8Array)) return;
      receivedSizes.push(data.byteLength);
      port2.postMessage('duplex:received');
    });
    port2.start();

    const transport = startTransport(new PortDriver(port1, [clientWorkerAttachment]), {
      metrics: collectTransportMetrics
    });
    const metrics = getTransportMetrics(transport)!;

    new UserChannel(transport, NO_CHECKS);
    await vi.waitFor(() => expect(receivedSizes.length).toBeGreaterThan(0));
    await vi.waitFor(() => expect(metrics.read().recordsCompleted).toBe(1));

    const snapshot = metrics.read();

    expect(snapshot.recordsSubmitted).toBe(1);
    expect(snapshot.bytesSubmitted).toBe(receivedSizes[0]);
    expect(snapshot.bytesSubmitted).toBeGreaterThan(0);
    expect(snapshot.recordsCompleted).toBe(1);
  });

  it.each(['throw', 'explicit'])('should omit failure counts for an undeclared write failure %s', async (source) => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics, logger: createEventLog() });

    expect(driver.reportsSubmissionFailures).toBe(false);
    expect(getTransportMetrics(transport)!.read().submissionFailures).toBeUndefined();
    driver.submit = () => {
      if (source === 'explicit') return Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
      throw new Error('driver stopped');
    };

    new UserChannel(transport, NO_CHECKS);
    await settle();
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      endReason: ErrorCode.ConnectionLoss,
      recordsCompleted: 0,
      submissionFailures: undefined,
      failureCategory: undefined
    });
    expect(takeLogReader(transport)!.endDetails?.failureCategory).toBeUndefined();
  });

  it('should count explicit write failures independently of completion tracking', async () => {
    const driver = new (class extends UntrackedDriver {
      override get reportsSubmissionFailures(): boolean {
        return true;
      }

      override submit(): Submission {
        return Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
      }
    })();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    expect(getTransportMetrics(transport)!.read().submissionFailures).toBe(0);
    new UserChannel(transport, NO_CHECKS);
    await settle();
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      recordsCompleted: undefined,
      submissionFailures: 1,
      failureCategory: FailureCategory.Write
    });
  });

  it.each([ErrorCode.Overload, ErrorCode.ConnectionLoss, ErrorCode.ClosedChannel])(
    'should preserve submit refusal %s without reporting a write failure',
    async (reason) => {
      const driver = new ReportingDriver();
      const transport = startTransport(driver, { metrics: collectTransportMetrics, logger: createEventLog() });

      driver.submit = () => Submission.fail(reason);
      new UserChannel(transport, NO_CHECKS);
      await settle();
      expect(getTransportMetrics(transport)!.read()).toMatchObject({
        endReason: reason,
        recordsSubmitted: 1,
        recordsCompleted: 0,
        submissionFailures: 0,
        failureCategory: undefined
      });
      expect(takeLogReader(transport)!.endDetails).toEqual({ reason, failureCategory: undefined });
    }
  );

  it('should count explicit failure once preserve reason and reject success after failure', async () => {
    class FailingDriver extends ReportingDriver {
      override submit(_batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;

        return Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
      }
    }

    const driver = new FailingDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;

    new UserChannel(transport, NO_CHECKS);
    await settle();

    const snapshot = metrics.read();

    expect(snapshot.state).toBe(SampleState.End);
    expect(snapshot.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(snapshot.failureCategory).toBe(FailureCategory.Write);
    expect(snapshot.recordsSubmitted).toBe(1);
    expect(snapshot.recordsCompleted).toBe(0);
    expect(snapshot.submissionFailures).toBe(1);

    driver.completeWrite(driver.lastSequence);
    expect(metrics.read().recordsCompleted).toBe(0);
  });

  it.each(['submit', 'kind', 'reason', 'failureCategory'])(
    'should attribute only a direct driver throw to write failure in %s',
    async (source) => {
      const driver = new ReportingDriver();
      const transport = startTransport(driver, { metrics: collectTransportMetrics, logger: createEventLog() });
      const error = new Error('test failure');

      driver.submit = () => {
        if (source === 'submit') throw error;

        return {
          get kind(): SubmissionKind.Failure {
            if (source === 'kind') throw error;

            return SubmissionKind.Failure;
          },
          get reason(): ErrorCode {
            if (source === 'reason') throw error;

            return ErrorCode.ConnectionLoss;
          },
          get failureCategory(): FailureCategory.Write {
            throw error;
          }
        };
      };

      const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });

      await settle();

      const failureCategory = source === 'submit' ? FailureCategory.Write : undefined;

      expect(getTransportMetrics(transport)!.read()).toMatchObject({
        state: SampleState.End,
        endReason: ErrorCode.ConnectionLoss,
        recordsSubmitted: 1,
        recordsCompleted: 0,
        submissionFailures: source === 'submit' ? 1 : 0,
        failureCategory
      });
      expect(takeLogReader(transport)!.endDetails).toEqual({ reason: ErrorCode.ConnectionLoss, failureCategory });
      expect(getChannelMetrics(user)!.read().state).toBe(SampleState.End);
    }
  );

  it.each([FailureCategory.Read, FailureCategory.Write, FailureCategory.Flush, FailureCategory.Framing] as const)(
    'should count only explicit write failure for pending submission on %s',
    async (category) => {
      let receiver!: Receiver;
      const driver = new (class extends ReportingDriver {
        override open(target: Receiver): () => void {
          receiver = target;

          return super.open(target);
        }

        override submit(): Submission {
          return Submission.PENDING;
        }
      })();
      const transport = startTransport(driver, { metrics: collectTransportMetrics, logger: createEventLog() });

      new UserChannel(transport, NO_CHECKS);
      await settle();
      expect(getTransportMetrics(transport)!.read().submittedRecordPending).toBe(true);
      receiver.handleDisconnect(undefined, category);
      receiver.handleDisconnect(undefined, FailureCategory.Write);
      receiver.completeWrite?.(1);
      expect(getTransportMetrics(transport)!.read()).toMatchObject({
        recordsSubmitted: 1,
        recordsCompleted: 0,
        submittedRecordPending: true,
        submissionFailures: category === FailureCategory.Write ? 1 : 0,
        failureCategory: category
      });
      expect(takeLogReader(transport)!.endDetails?.failureCategory).toBe(category);
    }
  );

  it('should count a synchronous write disconnect once before a failed return', async () => {
    let receiver!: Receiver;
    const driver = new (class extends ReportingDriver {
      override open(target: Receiver): () => void {
        receiver = target;

        return super.open(target);
      }

      override submit(): Submission {
        receiver.handleDisconnect(ErrorCode.Panic, FailureCategory.Write);

        return Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write);
      }
    })();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    new UserChannel(transport, NO_CHECKS);
    await settle();
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      endReason: ErrorCode.Panic,
      recordsSubmitted: 1,
      recordsCompleted: 0,
      submissionFailures: 1,
      failureCategory: FailureCategory.Write
    });
  });

  it('should ignore stale and premature sequence completions in metrics', async () => {
    class PendingSequenceDriver extends MemoryDriver {
      override submit(batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;
        this.postedBatches.push(batch);

        return Submission.PENDING;
      }
    }

    const driver = new PendingSequenceDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;
    const user = new UserChannel(transport, NO_CHECKS);

    await settle();
    expect(driver.lastSequence).toBe(1);
    expect(metrics.read().recordsCompleted).toBe(0);

    // Wrong sequence must not complete or increment recordsCompleted.
    driver.completeWrite(99);
    expect(metrics.read().recordsCompleted).toBe(0);
    expect(metrics.read().submittedRecordPending).toBe(true);

    // Matching sequence completes once; duplicate adds nothing.
    driver.completeWrite(1);
    expect(metrics.read().recordsCompleted).toBe(1);
    driver.completeWrite(1);
    expect(metrics.read().recordsCompleted).toBe(1);

    // Start write 2, send stale sequence 1 -> ignored; then complete 2 -> 2.
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    user.sendPrompt(new Log({ text: 'second' }));
    expect(driver.lastSequence).toBe(2);
    driver.completeWrite(1);
    expect(metrics.read().recordsCompleted).toBe(1);
    expect(metrics.read().submittedRecordPending).toBe(true);
    driver.completeWrite(2);
    expect(metrics.read().recordsCompleted).toBe(2);
    expect(metrics.read().submittedRecordPending).toBe(false);
    driver.disconnect();
  });

  it('should exclude nested receive errors across an inline flush on another transport', async () => {
    let throwInNestedReceive = false;
    let submittedInline = false;
    const otherDriver = new ReportingDriver();
    const scheduler = new RuntimeScheduler();

    scheduler.defer = (task) => task();

    const other = new UserChannel(
      startTransport(otherDriver, { metrics: collectTransportMetrics, scheduler }),
      NO_CHECKS
    );

    otherDriver.deliver(Role.Client, NO_CONNECTION, ack());
    otherDriver.take();

    class NestedReceiveThrowDriver extends ReportingDriver {
      override submit(batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;
        this.postedBatches.push(batch);
        if (throwInNestedReceive) {
          try {
            this.deliver(Role.Provider, CONNECTION, logFrame('nested-receive'));
          } finally {
            submittedInline = otherDriver.postedBatches.length === 1;
          }
        }

        return Submission.COMPLETE;
      }
    }

    class ThrowingTimeScheduler extends RuntimeScheduler {
      override getTime(): number {
        if (throwInNestedReceive) {
          other.send(new Log({ text: 'flush after event' }));
          throw new Error('nested receive application error');
        }

        return super.getTime();
      }
    }

    const driver = new NestedReceiveThrowDriver();
    const transport = startTransport(driver, {
      metrics: collectTransportMetrics,
      logger: createEventLog(),
      scheduler: new ThrowingTimeScheduler()
    });
    const metrics = getTransportMetrics(transport)!;
    const calculator = new CalculatorChannel(transport, NO_CHECKS);

    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    throwInNestedReceive = true;
    calculator.send(new Confirm({ question: 'ping?' })).catch(() => {});
    await settle();
    throwInNestedReceive = false;
    vi.runOnlyPendingTimers();

    const snapshot = metrics.read();

    expect(submittedInline).toBe(true);
    expect(snapshot.state).toBe(SampleState.End);
    expect(snapshot.recordsSubmitted).toBeGreaterThanOrEqual(2);
    expect(snapshot.submissionFailures).toBe(0);
    expect(snapshot.failureCategory).toBeUndefined();
    expect(takeLogReader(transport)!.endDetails?.failureCategory).toBeUndefined();
    otherDriver.disconnect();
  });

  it.each([true, false])('should exclude errors escaping end event with metrics %s', (metrics) => {
    const driver = new ReportingDriver();
    const scheduler = new FailingScheduler();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const transport = startTransport(driver, {
      metrics: metrics ? collectTransportMetrics : undefined,
      logger: createEventLog(),
      scheduler
    });
    const receivedLogs: string[] = [];
    const calculator = new CalculatorChannel(transport, NO_CHECKS).use(
      new (class extends CalculatorRouter {
        override handleLog(message: Log): void {
          receivedLogs.push(message.text);
          // Exhaust the time limit of the cycle, so that the second message needs another one.
          scheduler.now++;
        }
      })()
    );
    let escapedError: unknown;

    scheduler.drainDeferred();
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    scheduler.drainDeferred();

    driver.submit = () => {
      // Without a next turn, the end of the event defers the remaining work, which runs inline before the error.
      scheduler.failsNext = SchedulerOperation.NextTurn;
      scheduler.prepareFailure = () => {
        scheduler.failsNext = SchedulerOperation.Defer;
        scheduler.prepareFailure = (task) => task();
      };

      try {
        driver.deliver(Role.Provider, CONNECTION, logFrame('first'), logFrame('second'));
      } catch (error) {
        escapedError = error;
        throw error;
      }

      return Submission.COMPLETE;
    };

    calculator.send(new Confirm({ question: 'ok?' })).catch(() => {});
    scheduler.drainDeferred();
    expect(receivedLogs).toEqual(['first', 'second']);
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(escapedError).toBe(scheduler.failure);
    expect(takeLogReader(transport)!.endDetails).toEqual({
      reason: ErrorCode.ConnectionLoss,
      failureCategory: undefined
    });
    expect(getTransportMetrics(transport)?.read().submissionFailures).toBe(metrics ? 0 : undefined);
  });

  it('should not read the failure reporting of a driver when monitoring is disabled', async () => {
    const driver = new ReportingDriver();
    const reports = vi.spyOn(driver, 'reportsSubmissionFailures', 'get');

    new UserChannel(startTransport(driver), NO_CHECKS);
    await settle();
    expect(driver.postedBatches).toHaveLength(1);
    expect(reports).not.toHaveBeenCalled();
    driver.disconnect();
  });

  it('should leave pending record pending on writable and count capacity and pause once', async () => {
    class PendingDriver extends MemoryDriver {
      override submit(batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;
        this.postedBatches.push(batch);

        return Submission.PENDING;
      }
    }

    const driver = new PendingDriver();
    const scheduler = new TurnScheduler();
    const transport = startTransport(driver, { metrics: collectTransportMetrics, scheduler });
    const metrics = getTransportMetrics(transport)!;
    const user = new UserChannel(transport, NO_CHECKS);

    scheduler.drainDeferred();
    expect(metrics.read().submittedRecordPending).toBe(true);
    expect(metrics.read().recordsCompleted).toBe(0);

    // Writable signal without completion leaves the record pending.
    driver.resumeWrites();
    expect(metrics.read().submittedRecordPending).toBe(true);
    expect(metrics.read().recordsCompleted).toBe(0);

    // Nested pauses count only the outer 0 -> 1 transition.
    transport.pause();
    transport.pause();
    expect(metrics.read().readPauses).toBe(1);
    expect(metrics.read().readPauseActive).toBe(true);
    transport.resume();
    expect(metrics.read().readPauseActive).toBe(true);
    transport.resume();
    expect(metrics.read().readPauseActive).toBe(false);

    // Complete first write, then verify capacity request counts 0 -> 1 once even across retry polls.
    driver.completeWrite(driver.lastSequence);
    expect(metrics.read().recordsCompleted).toBe(1);
    expect(metrics.read().submittedRecordPending).toBe(false);

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    user.send(new Add({ a: 1n, b: 2n })).catch(() => {});

    const calculator = new CalculatorChannel(transport, NO_CHECKS);

    scheduler.drainDeferred();
    expect(metrics.read().waitingForCapacity).toBe(true);
    expect(metrics.read().capacityRequests).toBe(1);

    // Repeated capacity retry timer polls via substituted scheduler while flag stays set add nothing.
    scheduler.advanceTime(50);
    expect(metrics.read().capacityRequests).toBe(1);
    expect(calculator.connection).toBeUndefined();
  });

  it('should omit tracked counters for untracked drivers and never query driver on sample', async () => {
    const driver = new UntrackedDriver();
    const getQueuedBytesSpy = vi.spyOn(driver, 'getQueuedBytes');
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;

    expect(driver.writeCompletion).toBe(WriteCompletion.Untracked);
    expect(driver.reportsSubmissionFailures).toBe(false);
    expect(metrics.read().driverBytesLastObserved).toBeUndefined();
    expect(getQueuedBytesSpy).not.toHaveBeenCalled();
    expect(metrics.read().recordsCompleted).toBeUndefined();
    expect(metrics.read().submissionFailures).toBeUndefined();

    new UserChannel(transport, NO_CHECKS);
    await settle();

    const callsBeforeSample = getQueuedBytesSpy.mock.calls.length;

    expect(callsBeforeSample).toBeGreaterThan(0);

    const snapshot = metrics.read();

    expect(getQueuedBytesSpy.mock.calls.length).toBe(callsBeforeSample);
    expect(snapshot.driverBytesLastObserved).toBe(0);
    expect(snapshot.recordsSubmitted).toBe(1);
    expect(snapshot.recordsCompleted).toBeUndefined();
    expect(snapshot.submissionFailures).toBeUndefined();

    driver.disconnect();
    expect(metrics.read().submissionFailures).toBeUndefined();
    expect(metrics.read().recordsCompleted).toBeUndefined();
  });

  it('should deliver valid prefix and count unrouted slice and invalid batch once', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;
    const receivedLogs: string[] = [];
    const calculator = new CalculatorChannel(transport, NO_CHECKS).use(
      new (class extends CalculatorRouter {
        override handleLog(message: Log): void {
          receivedLogs.push(message.text);
        }
      })()
    );

    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    const route = { from: Role.Client, channel: Calculation.channelId, connection: CONNECTION };
    const truncated = new BinaryWriter();

    truncated.writeByte(0);
    truncated.writeLength(999);
    truncated.writeBytes(new Uint8Array([1, 2]));

    driver.dispatch(
      encodeSlices(
        [
          { route, bytes: encodeFrame(logFrame('prefix-ok')) },
          { route: { ...route, channel: 0xdeadbeef }, bytes: Uint8Array.of(0) }
        ],
        truncated.getBytes()
      )
    );
    await settle();

    expect(receivedLogs).toEqual(['prefix-ok']);
    expect(calculator.connection).toBe(CONNECTION);

    const snapshot = metrics.read();

    expect(snapshot.unroutedSlices).toBe(1);
    expect(snapshot.invalidBatches).toBe(1);
    expect(snapshot.malformedSlices).toBe(0);
  });

  it('should count malformed slice only on frame parse error and not handler throw', async () => {
    let routerInvoked = false;
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;

    new CalculatorChannel(transport, NO_CHECKS).use(
      new (class extends CalculatorRouter {
        override handleLog(): void {
          routerInvoked = true;
          throw new Error('router boom');
        }
      })()
    );

    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    // Valid slice whose handler throws during dispatch: must NOT increment malformedSlices.
    driver.dispatch(encode(createBatch(Role.Client, CONNECTION, logFrame('trigger-throw'))));
    expect(routerInvoked).toBe(true);
    expect(metrics.read().malformedSlices).toBe(0);

    // Valid slice containing a truncated frame header (frame kind Message with declared length 200, only 1 byte present).
    driver.dispatch(createSingleSliceBatch(Role.Client, CONNECTION, Uint8Array.of(FrameKind.Message, 200, 0)));
    expect(metrics.read().malformedSlices).toBe(1);
    expect(metrics.read().invalidBatches).toBe(0);
  });

  it('should preserve pre cleanup gauges on disconnect and finalize even on exception', async () => {
    let stateDuringTeardown: SampleState | undefined;
    let orderedDuringTeardown: number | undefined;
    let metrics!: MetricsReader;

    class ThrowingCloseDriver extends ReportingDriver {
      override open(receiver: Receiver): () => void {
        const stop = super.open(receiver);

        return () => {
          const during = metrics.read();

          stateDuringTeardown = during.state;
          orderedDuringTeardown = during.orderedBytes;
          stop();
          throw new Error('teardown close failure');
        };
      }

      override submit(batch: Uint8Array, sequence: number): Submission {
        this.lastSequence = sequence;
        this.postedBatches.push(batch);

        return Submission.PENDING;
      }
    }

    const driver = new ThrowingCloseDriver();
    const transport = startTransport(driver, {
      metrics: collectTransportMetrics,
      logger: createEventLog({ level: LogLevel.Information })
    });
    const log = takeLogReader(transport)!;

    metrics = getTransportMetrics(transport)!;

    const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });

    await settle();
    driver.completeWrite(driver.lastSequence);
    driver.deliver(Role.Client, NO_CONNECTION, ack());

    // Submit a frame so submittedRecordPending is true and ordered bytes accumulate.
    user.send(new Log({ text: 'first-in-flight' }));
    await settle();
    user.send(new Log({ text: 'queued-in-egress' }));

    expect(metrics.read().submittedRecordPending).toBe(true);
    expect(metrics.read().orderedBytes).toBeGreaterThan(0);

    expect(() => driver.disconnect()).toThrow('teardown close failure');

    expect(stateDuringTeardown).toBe(SampleState.EndTransition);
    expect(orderedDuringTeardown).toBeGreaterThan(0);

    const final = metrics.read();

    expect(final.state).toBe(SampleState.End);
    expect(final.gaugesAtTeardownStart).toBe(true);
    expect(final.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(final.submittedRecordPending).toBe(true);
    expect(final.orderedBytes).toBe(orderedDuringTeardown);
    expect(final.attachedChannels).toBe(1);
    expect(final.submissionFailures).toBe(0);
    expect(log.isEnded).toBe(true);
    expect(log.endDetails?.reason).toBe(ErrorCode.ConnectionLoss);
    expect(Object.isFrozen(log.endDetails)).toBe(true);
    expect(log.read().map((event) => event.kind)).toEqual([
      LogEventKind.SessionActivation,
      LogEventKind.ChannelClosure,
      LogEventKind.TransportError
    ]);
    expect(getChannelMetrics(user)!.read()).toMatchObject({
      state: SampleState.End,
      handshakeState: HandshakeState.Success,
      sessionsStarted: 1,
      sessionsEnded: 1,
      closeReason: ErrorCode.ConnectionLoss
    });
    expect(driver.isOpen).toBe(false);
    expect(() => startTransport(driver)).not.toThrow();
  });

  it.each([false, true])(
    'should drop late plain and protected records during and after teardown (monitoring: %s)',
    async (enabled) => {
      const options: TransportOptions = enabled
        ? { metrics: collectTransportMetrics, logger: createEventLog({ level: LogLevel.Information }) }
        : {};
      const lateBatch = encode(createBatch(Role.Client, CONNECTION, logFrame('late-plain')));
      let rawReceiver!: Receiver;
      const captureDriver = new (class extends MemoryDriver {
        override open(receiver: Receiver): () => void {
          rawReceiver = receiver;

          return super.open(receiver);
        }
      })();
      const guardedTransport = startTransport(captureDriver, options);
      const guardedMetrics = getTransportMetrics(guardedTransport);
      const guardedReceived: string[] = [];
      const guardedCalc = new CalculatorChannel(guardedTransport, NO_CHECKS).use(
        new (class extends CalculatorRouter {
          override handleLog(message: Log): void {
            guardedReceived.push(message.text);
          }
        })()
      );

      await settle();
      captureDriver.deliver(Role.Provider, NO_CONNECTION, open());
      await settle();
      captureDriver.take();

      // Deliver late record synchronously during teardown callback AND after teardown.
      guardedCalc.subscribeClose(() => {
        rawReceiver.receive(lateBatch);
      });
      captureDriver.disconnect();

      const snapshotAfterEnd = guardedMetrics?.read();

      rawReceiver.receive(lateBatch);
      rawReceiver.completeWrite?.(1);
      expect(guardedReceived).toEqual([]);
      expect(captureDriver.take()).toHaveLength(0);
      if (enabled) expect(guardedMetrics?.read()).toEqual(snapshotAfterEnd);

      // Protected transport: late ciphertext after teardown must not unseal, deliver, reply, or alter metrics.
      const link = new MemoryLink();
      const secureClient = startTransport(link.client, {
        ...options,
        scheduler: link.scheduler,
        security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY)
      });
      const secureProvider = startTransport(link.provider, {
        ...options,
        scheduler: link.scheduler,
        security: createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY)
      });
      const secureMetrics = getTransportMetrics(secureProvider);

      new UserChannel(secureClient, NO_CHECKS);
      new CalculatorChannel(secureProvider, NO_CHECKS);
      for (let round = 0; round < 6; round++) {
        link.deliver();
        await settle();
      }

      const providerReceiver = link.provider.receiver!;
      const capturedCiphertext = link.deliveredBatches.at(-1)!;

      providerReceiver.handleDisconnect();

      const secureEndSnapshot = secureMetrics?.read();
      const batchesBeforeLate = link.deliveredBatches.length;

      providerReceiver.receive(capturedCiphertext);
      expect(link.deliveredBatches.length).toBe(batchesBeforeLate);
      if (!enabled) return;
      expect(secureMetrics?.read()).toEqual(secureEndSnapshot);
    }
  );

  it('should preserve received bytes and saturation after collecting live transports', async () => {
    vi.useRealTimers();

    const collector = new Collector();
    const createReader = (saturate: boolean): MetricsReader => {
      const transport = new CountedTransport(100);

      if (saturate) transport.recordReceival(Number.MAX_SAFE_INTEGER);

      return transport.metrics;
    };

    const reader = createReader(false);
    const saturated = createReader(true);

    expect(reader.read().state).toBe(SampleState.Live);
    expect(saturated.read().state).toBe(SampleState.Live);
    await collector.collect();
    expect(reader.read()).toMatchObject({
      state: SampleState.Detached,
      endReason: undefined,
      failureCategory: undefined,
      recordsReceived: 1,
      bytesReceived: 100,
      orderedBytes: undefined,
      isSaturated: false
    });
    expect(saturated.read()).toMatchObject({
      state: SampleState.Detached,
      recordsReceived: 2,
      bytesReceived: Number.MAX_SAFE_INTEGER,
      isSaturated: true
    });
  });
});
