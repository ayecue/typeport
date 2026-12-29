import { SchedulerOperation } from '@typeport/duplex-test-support/harness/scheduler';
import { describe, expect, it, vi } from 'vitest';

import { ErrorCode } from '@typeport/duplex-core';
import { DeliveryStatus, MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';
import { Bundle, Submission, Transport, type RecordCapacity } from '../../src/index.js';
import { Egress } from '../../src/output/ordered/egress.js';
import { MemoryDriver } from '../support/drivers.js';
import { BATCH_BYTES, collectPayloads, OTHER, PROVIDER_ROUTE, ROUTE, write } from '../support/egress.js';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { CONNECTED, createSealer, createWriter, FREE, FULL, LIMIT } from '../support/record-capacity.js';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';

describe('egress with a record capacity', () => {
  function createOutput() {
    const egress = new Egress();
    const sent: Uint8Array[] = [];
    const flush = (capacity: RecordCapacity | undefined) =>
      egress.flush(
        (batch) => sent.push(batch),
        () => !egress.hasDeferredRecord,
        () => capacity
      );

    return { egress, sent, flush };
  }

  it('should accept a record of exactly the available size', () => {
    const reference = createOutput();

    write(reference.egress, CONNECTED, new Uint8Array(100));
    reference.flush(undefined);

    const { length } = reference.sent[0]!;
    const { egress, sent, flush } = createOutput();

    write(egress, CONNECTED, new Uint8Array(100));

    const { pendingBytes } = egress;

    flush({ available: length - 1, limit: length });
    expect(sent).toEqual([]);
    expect(egress.hasDeferredRecord).toBe(true);
    expect(egress.pendingBytes).toBe(pendingBytes);
    flush({ available: length, limit: length });
    expect(sent).toEqual(reference.sent);
    expect(egress.isEmpty).toBe(true);
    expect(egress.hasDeferredRecord).toBe(false);
  });

  it('should send a record over the limit so the driver can reject it', () => {
    const { egress, sent, flush } = createOutput();

    write(egress, ROUTE, new Uint8Array(100));
    flush({ available: 0, limit: 50 });
    expect(sent).toHaveLength(1);
  });

  it('should keep the wire unchanged when each record waits', () => {
    const fill = (egress: Egress) => {
      const connections = [1, 2, 3].map((connection) => ({ ...ROUTE, connection }));

      connections.forEach((route, index) => {
        write(egress, route, new Uint8Array(200).fill(index), undefined, Bundle.createWithKey(index + 1));
        write(egress, { ...OTHER, connection: index }, new Uint8Array(BATCH_BYTES * 2 + 9).fill(index + 10));
      });
    };

    const reference = createOutput();
    const { egress, sent, flush } = createOutput();

    fill(reference.egress);
    fill(egress);
    while (!reference.egress.isEmpty) reference.flush(undefined);
    while (!egress.isEmpty) {
      flush(FULL);
      flush(FULL);
      flush(FREE);
    }

    expect(sent).toEqual(reference.sent);
  });

  it('should not enlarge a deferred record with later writes', () => {
    const { egress, sent, flush } = createOutput();

    write(egress, CONNECTED, Uint8Array.of(1));
    flush(FULL);
    write(egress, CONNECTED, Uint8Array.of(2));
    egress.release(CONNECTED);
    flush(FREE);
    expect(collectPayloads(sent)).toEqual([Uint8Array.of(1)]);
    flush(FREE);
    expect(collectPayloads(sent)).toEqual([Uint8Array.of(1), Uint8Array.of(2)]);
    expect(egress.isEmpty).toBe(true);
  });

  it('should discard a deferred record on clear', () => {
    const { egress, sent, flush } = createOutput();

    write(egress, CONNECTED, Uint8Array.of(1));
    flush(FULL);
    egress.clear();
    expect([egress.hasDeferredRecord, egress.isEmpty]).toEqual([false, true]);
    write(egress, CONNECTED, Uint8Array.of(2));
    flush(FREE);
    expect(collectPayloads(sent)).toEqual([Uint8Array.of(2)]);
  });
});

describe('a transport whose driver bounds records', () => {
  it('should wait for a notification without a timer or a submission', () => {
    const { driver, scheduler, transport, writer, send, takeValues } = createWriter();

    driver.capacity = FULL;
    driver.notifies = true;
    send(1);
    scheduler.drainDeferred();
    send(2);
    writer.flushAll();
    scheduler.drainDeferred();
    expect([driver.postedBatches.length, scheduler.timerCount]).toEqual([0, 0]);
    expect(writer.orderedBytes).toBeGreaterThan(200);

    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1, 2]);
    expect(writer.isIdle).toBe(true);
    expect(transport.endReason).toBeUndefined();
  });

  it('should retry with one timer if the driver does not notify', () => {
    const { driver, scheduler, send, takeValues } = createWriter();

    driver.capacity = FULL;
    send(1);
    scheduler.drainDeferred();
    send(2);
    scheduler.drainDeferred();
    expect(scheduler.timerCount).toBe(1);
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    expect([driver.postedBatches.length, scheduler.timerCount]).toEqual([0, 1]);
    driver.capacity = FREE;
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1, 2]);
    expect(scheduler.timerCount).toBe(0);
  });

  it('should keep the timer when a capacity request is cancelled', () => {
    const { driver, scheduler, writer, send, takeValues } = createWriter();

    driver.capacity = FULL;
    send(1);
    scheduler.drainDeferred();
    writer.requestCapacity();
    writer.refreshCapacity();
    expect([writer.isWaitingForCapacity, scheduler.timerCount]).toEqual([false, 1]);
    driver.capacity = FREE;
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1]);
  });

  it('should schedule the timer again after scheduling it failed', () => {
    const { driver, scheduler, writer, send, takeValues } = createWriter();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    driver.capacity = FULL;
    send(1);
    scheduler.failsNext = SchedulerOperation.Timeout;
    scheduler.drainDeferred();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(scheduler.timerCount).toBe(0);
    writer.flush();
    expect(scheduler.timerCount).toBe(1);
    driver.capacity = FREE;
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1]);
  });

  it('should end with overload if a record can never fit', () => {
    const { driver, scheduler, transport, send } = createWriter();

    driver.capacity = { available: 50, limit: 50 };
    send(1);
    scheduler.drainDeferred();
    expect(transport.endReason).toBe(ErrorCode.Overload);
    expect(scheduler.timerCount).toBe(0);
  });

  it('should reject new writes once the waiting output is full', () => {
    const { driver, scheduler, transport, writer, send } = createWriter();

    driver.capacity = FULL;
    send(1);
    scheduler.drainDeferred();
    send(2, ROUTE, 16 * LIMIT);
    expect(writer.hasCapacity).toBe(false);
    expect(() => send(3)).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
    expect(transport.endReason).toBeUndefined();
    expect(driver.postedBatches).toEqual([]);
  });

  it('should keep a drain pending until the waiting record is sent', async () => {
    const { driver, scheduler, transport, send } = createWriter();
    const finish = vi.fn();

    driver.capacity = FULL;
    driver.notifies = true;
    send(1);

    const drained = transport.drain().then(finish);

    await Promise.resolve();
    expect(finish).not.toHaveBeenCalled();
    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    await drained;
    expect(finish).toHaveBeenCalledOnce();
  });

  it('should cancel the wait when the transport ends', () => {
    const { driver, scheduler, writer, send } = createWriter();

    driver.capacity = FULL;
    send(1);
    scheduler.drainDeferred();
    driver.disconnect();
    expect([scheduler.timerCount, writer.orderedBytes]).toEqual([0, 0]);
    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(driver.postedBatches).toEqual([]);
  });

  it('should keep the order when submit writes and flushes again', () => {
    const { driver, scheduler, writer, send, takeValues } = createWriter();
    const submit = driver.submit.bind(driver);

    driver.capacity = FULL;
    driver.notifies = true;
    send(1);
    scheduler.drainDeferred();
    send(2);
    driver.submit = (batch, sequence) => {
      driver.submit = submit;
      send(3);
      writer.flushAll();
      driver.resumeWrites();

      return submit(batch, sequence);
    };

    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1, 2, 3]);
  });
});

describe('sealed records', () => {
  it('should seal once and only after the sealed record fits', () => {
    const reference = createSealer();
    const plain = createWriter(reference.security);

    plain.send(1);
    plain.scheduler.drainDeferred();

    const { length } = plain.driver.postedBatches[0]!;
    const { seal, security } = createSealer();
    const { driver, scheduler, transport, send } = createWriter(security);

    driver.notifies = true;
    // The batch fits without its overhead.
    driver.capacity = { available: length - 1, limit: length };
    send(1);
    scheduler.drainDeferred();
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(seal).not.toHaveBeenCalled();
    driver.capacity = { available: length, limit: length };
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(seal).toHaveBeenCalledOnce();
    expect(driver.postedBatches).toEqual(plain.driver.postedBatches);
    expect(transport.endReason).toBeUndefined();
  });

  it.each([-1, 0.5, NaN, Infinity, undefined])('should fail closed on an invalid overhead (%s)', (overhead) => {
    const { security } = createSealer();
    const owner = Transport.prepare(new MemoryDriver(), {
      security: { ...security, batchOverhead: overhead as number }
    });

    owner.start();
    expect(owner.transport.endReason).toBe(ErrorCode.Insecure);
  });
});

describe('deliveries with a record capacity', () => {
  function createDelivery() {
    const output = createWriter();
    const strategy = new FirstValue();

    output.transport.registerStrategy(strategy);
    output.writer.bindDelivery(PROVIDER_ROUTE, 1, Bundle.COMMON, FirstValue, 1000);

    const frameSource = new Egress();
    const batches: Uint8Array[] = [];

    write(frameSource, PROVIDER_ROUTE, new Uint8Array(100).fill(9));

    const { pendingBytes } = frameSource;

    frameSource.flush((batch) => batches.push(batch));

    const frame = batches[0]!.slice(-pendingBytes);

    return { ...output, strategy, submit: () => output.writer.submitDelivery(PROVIDER_ROUTE, 1, 1, frame) };
  }

  it('should wait for a submission started during the writability check', () => {
    const { driver, writer, scheduler, strategy, submit, send, takeValues } = createDelivery();

    send(1);
    submit();

    const submitRecord = vi.spyOn(driver, 'submit').mockImplementationOnce((batch) => {
      driver.postedBatches.push(batch);

      return Submission.PENDING;
    });

    vi.spyOn(driver, 'isWritable', 'get').mockImplementationOnce(() => {
      writer.flush(true);

      return true;
    });
    writer.flush();
    expect(takeValues()).toEqual([1]);
    expect(strategy.isReady).toBe(true);

    writer.completeWrite(submitRecord.mock.calls[0]![1]);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([9]);
    expect(strategy.getStats()).toBe(1);
    expect(writer.isIdle).toBe(true);
  });

  it('should keep a selected delivery until it fits', () => {
    const { driver, scheduler, writer, strategy, submit, send, takeValues } = createDelivery();

    driver.capacity = FULL;
    driver.notifies = true;
    expect(submit()).toBe(DeliveryStatus.Stored);
    scheduler.drainDeferred();
    expect(driver.postedBatches).toEqual([]);
    expect([strategy.getStats(), writer.pendingStrategyBytes]).toEqual([1, 0]);
    expect(writer.orderedBytes).toBeGreaterThan(0);
    send(1);
    submit();
    scheduler.drainDeferred();
    expect(strategy.getStats()).toBe(1);

    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    // The ordered write takes its turn between the two deliveries.
    expect(takeValues()).toEqual([9, 1, 9]);
    expect([writer.isIdle, scheduler.timerCount]).toEqual([true, 0]);
  });

  it('should charge ordered bytes committed during a delivery capacity check', () => {
    const { driver, writer, submit, send, scheduler, takeValues } = createDelivery();

    const read = vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      send(1);

      const driverBytes = MAX_BUFFERED_BYTES - writer.orderedBytes;

      read.mockReturnValue(driverBytes);

      return driverBytes;
    });

    expect(submit).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
    expect(writer.pendingStrategyBytes).toBe(0);
    read.mockRestore();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1]);
  });

  it('should respect a build slot acquired during a delivery capacity check', () => {
    const { driver, writer, submit, scheduler, takeValues } = createDelivery();

    vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      expect(writer.tryAcquireBuildSlot()).toBe(true);

      return 0;
    });
    expect(submit).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
    writer.releaseBuildSlot();
    scheduler.drainDeferred();
    expect([writer.pendingStrategyBytes, takeValues()]).toEqual([0, []]);
    expect(submit()).toBe(DeliveryStatus.Stored);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([9]);
  });

  it('should send a waiting ordered record before a later delivery', () => {
    const { driver, scheduler, writer, strategy, submit, send, takeValues } = createDelivery();

    driver.capacity = FULL;
    driver.notifies = true;
    send(1);
    scheduler.drainDeferred();
    submit();
    scheduler.drainDeferred();
    expect(strategy.getStats()).toBe(0);
    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1, 9]);
    expect(writer.isIdle).toBe(true);
  });

  it('should leave a delivery in its strategy if reading the capacity throws', () => {
    const { driver, scheduler, writer, strategy, submit, takeValues } = createDelivery();
    const failure = new Error('capacity failed');

    submit();
    vi.spyOn(driver, 'recordCapacity', 'get').mockImplementationOnce(() => {
      throw failure;
    });
    expect(() => writer.flush()).toThrow(failure);
    expect([strategy.getStats(), writer.orderedBytes]).toEqual([0, 0]);
    writer.flush();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([9]);
  });

  it.each(['defer', 'stream', 'fallback'] as const)(
    'should finish committed output and report a scheduled selection failure once (%s)',
    async (source) => {
      const { driver, writer, scheduler, transport, submit, strategy, takeValues } = createDelivery();
      const failure = new Error('selection failed after committing');
      const report = vi.fn(() => true);
      const select = strategy.select.bind(strategy);

      handleError.add(strategy, report);
      vi.spyOn(strategy, 'select').mockImplementation((include) => {
        select(include);
        throw failure;
      });
      if (source === 'fallback') {
        captureReportedErrors(scheduler.failure);
        scheduler.failsNext = SchedulerOperation.Defer;
      }

      if (source === 'stream') {
        Object.assign(driver, { deferStreamFlush: (task: () => void) => scheduler.scheduleNextTurn(task) });
        writer.begin(ROUTE, Bundle.COMMON, 0).writeRawFrame(0, Uint8Array.of(1));
        writer.commit(true);
      }

      submit();
      driver.capacity = FULL;
      driver.notifies = true;
      await Promise.resolve();
      scheduler.drainDeferred();
      if (source === 'stream') scheduler.runCycle();
      expect(report).toHaveBeenCalledExactlyOnceWith(failure);
      expect(strategy.getStats()).toBe(1);
      expect(writer.pendingStrategyBytes).toBe(0);
      expect(takeValues()).toEqual([]);

      const drained = transport.drain();

      driver.capacity = FREE;
      driver.resumeWrites();
      scheduler.drainDeferred();
      await drained;
      expect(takeValues()).toEqual(source === 'stream' ? [9, 1] : [9]);
      expect(strategy.select).toHaveBeenCalledOnce();
      expect(writer.isIdle).toBe(true);
      expect(scheduler.timerCount).toBe(0);
    }
  );

  it('should propagate an inline selection error to the caller', () => {
    const { scheduler, strategy, submit } = createDelivery();
    const failure = new Error('selection failed');
    const report = vi.fn(() => true);

    handleError.add(strategy, report);
    scheduler.defer = (task) => task();
    vi.spyOn(strategy, 'select').mockImplementationOnce(() => {
      throw failure;
    });
    expect(submit).toThrow(failure);
    expect(report).not.toHaveBeenCalled();
  });
});
