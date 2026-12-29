import { Selection } from '@typeport/duplex-strategy';
import { ErrorCode } from '@typeport/duplex-core';
import { handleError } from '@typeport/handle-error';
import { describe, afterEach, expect, it, vi } from 'vitest';

import { Bundle, Submission } from '../../src/index.js';
import { Egress } from '../../src/output/ordered/egress.js';
import { Outbox } from '../../src/output/ordered/outbox.js';
import { DeliveryRegistry } from '../../src/output/delivery/registry.js';
import { collectPayloads, flushAll, OTHER, PROVIDER_ROUTE, write } from '../support/egress.js';
import { createInterruptedOutput, encodeDelivery, InterruptedSelection } from '../support/interrupted-selection.js';
import { FREE, FULL } from '../support/record-capacity.js';

describe('delivery selection failures', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it.each(['is absent', 'declines', 'throws'])(
    'should finish a scheduled batch when the error handler %s',
    async (behavior) => {
      const { transport, failure, strategy, submit, scheduler, takeValues } = createInterruptedOutput();
      const handlerFailure = new Error('handler failed');
      const report = vi.spyOn(console, 'error').mockImplementation(() => {});

      if (behavior !== 'is absent') {
        handleError.add(strategy, () => {
          if (behavior === 'throws') throw handlerFailure;

          return false;
        });
      }

      submit(1);
      scheduler.drainDeferred();
      await transport.drain();
      expect(takeValues()).toEqual([1]);
      expect(report.mock.calls).toEqual(behavior === 'throws' ? [[failure, handlerFailure]] : [[failure]]);
    }
  );

  it('should flush after a synchronous selection failure without another write or drain', () => {
    const { writer, failure, submit, scheduler, takeValues } = createInterruptedOutput();

    submit(1);
    expect(() => writer.flush()).toThrow(failure);
    expect(takeValues()).toEqual([]);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1]);
    expect(writer.isIdle).toBe(true);
  });

  it('should finish a ready sibling even if the first strategy never selects', () => {
    const { failure, strategy, sibling, submit, submitSibling, scheduler, takeValues } = createInterruptedOutput();
    const report = vi.fn(() => true);

    handleError.add(strategy, report);
    vi.spyOn(strategy, 'select').mockImplementation(() => {
      throw failure;
    });
    submit(1);
    submitSibling(2);
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([2]);
    expect(sibling.getStats()).toBe(1);
    expect(report).toHaveBeenCalledWith(failure);
    expect(scheduler.timerCount).toBe(0);
  });

  it('should send the accepted frames once after the selection throws', async () => {
    const { driver, transport, writer, failure, strategy, submit, takeValues } = createInterruptedOutput();

    submit(1);
    submit(2);
    expect(() => writer.flush()).toThrow(failure);
    expect([strategy.getStats(), writer.pendingStrategyBytes]).toEqual([2, 0]);
    expect(writer.orderedBytes).toBe(encodeDelivery(1).length * 2);

    await transport.drain();
    expect(takeValues()).toEqual([1, 2]);
    await transport.drain();
    expect(driver.postedBatches).toEqual([]);
    expect(writer.isIdle).toBe(true);
  });

  it('should reject a drain with the exception and finish the next one', async () => {
    const { transport, failure, strategy, submit, send, takeValues } = createInterruptedOutput();

    submit(1);
    send(2);
    await expect(transport.drain()).rejects.toBe(failure);
    strategy.interrupt = undefined;
    await transport.drain();
    expect(takeValues().sort()).toEqual([1, 2]);
  });

  it('should send an accepted frame that needs several batches', async () => {
    const { driver, transport, writer, failure, submit } = createInterruptedOutput();

    submit(1, 150_000);
    expect(() => writer.flush()).toThrow(failure);
    await transport.drain();
    expect(driver.postedBatches.length).toBeGreaterThan(1);
    expect(collectPayloads(driver.postedBatches)).toEqual([new Uint8Array(150_000).fill(1)]);
  });

  it('should give ordered output and other strategies a turn after the exception', () => {
    const { writer, failure, strategy, sibling, submit, submitSibling, send, takeValues } = createInterruptedOutput();
    const select = vi.spyOn(strategy, 'select').mockImplementation(() => {
      throw failure;
    });

    submit(1);
    submitSibling(2);
    send(3);
    expect(() => writer.flush()).toThrow(failure);
    writer.flush();
    expect(takeValues()).toEqual([3]);
    writer.flush();
    expect(takeValues()).toEqual([2]);
    expect([select.mock.calls.length, sibling.getStats()]).toEqual([1, 1]);
  });

  it('should send the accepted frames once when the driver has capacity again', () => {
    const { driver, scheduler, writer, failure, submit, takeValues } = createInterruptedOutput();

    driver.capacity = FULL;
    driver.notifies = true;
    submit(1);
    expect(() => writer.flush()).toThrow(failure);
    writer.flushAll();
    scheduler.drainDeferred();
    expect(driver.postedBatches).toEqual([]);

    driver.capacity = FREE;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(takeValues()).toEqual([1]);
    expect([writer.isIdle, scheduler.timerCount]).toEqual([true, 0]);
  });

  it('should not repeat a refused write of the accepted frames', () => {
    const { driver, scheduler, transport, writer, failure, submit } = createInterruptedOutput();
    const submitRecord = vi.spyOn(driver, 'submit').mockReturnValue(Submission.fail(ErrorCode.Overload));

    submit(1);
    expect(() => writer.flush()).toThrow(failure);
    writer.flushAll();
    expect(transport.endReason).toBe(ErrorCode.Overload);
    driver.resumeWrites();
    writer.flushAll();
    scheduler.drainDeferred();
    expect(submitRecord).toHaveBeenCalledOnce();
  });

  it.each([true, false])(
    'should discard the accepted frames if the selection ends the transport (throws %s)',
    (throws) => {
      const { driver, scheduler, transport, writer, failure, strategy, submit } = createInterruptedOutput();

      strategy.interrupt = () => {
        driver.disconnect();
        if (throws) throw failure;
      };

      submit(1);
      if (throws) expect(() => writer.flush()).toThrow(failure);
      else writer.flush();
      writer.flushAll();
      scheduler.drainDeferred();
      expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
      expect([writer.orderedBytes, writer.pendingStrategyBytes]).toEqual([0, 0]);
      expect(driver.postedBatches).toEqual([]);
    }
  );

  it('should select nothing if the capacity check ends the transport', () => {
    const { driver, writer, strategy, submit } = createInterruptedOutput();

    submit(1);
    vi.spyOn(driver, 'recordCapacity', 'get').mockImplementationOnce(() => {
      driver.disconnect();

      return FREE;
    });
    strategy.interrupt = undefined;
    expect(() => writer.flush()).not.toThrow();
    expect([strategy.getStats(), driver.postedBatches.length]).toEqual([0, 0]);
  });

  it('should drop the accepted frames if the selection clears the output', () => {
    const egress = new Egress();
    const registry = new DeliveryRegistry();
    const strategy = new InterruptedSelection();
    const sent: Uint8Array[] = [];

    egress.delivery = registry;
    registry.register(strategy);
    registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 1000);
    registry.submit(PROVIDER_ROUTE, 1, 1, encodeDelivery(1), 0, () => 0);
    strategy.interrupt = () => {
      egress.clear();
      throw new Error('selection failed');
    };

    expect(() => egress.flushDelivery(vi.fn())).toThrow('selection failed');
    write(egress, OTHER, Uint8Array.of(2));
    egress.flush((batch) => sent.push(batch));
    expect(collectPayloads(sent)).toEqual([Uint8Array.of(2)]);
    expect(egress.isEmpty).toBe(true);
  });

  it.each([1, 2])('should advance the ordered boundary for type %i after accepting a type 1 frame', (type) => {
    const registry = new DeliveryRegistry();
    const strategy = new InterruptedSelection();
    const outbox = new Outbox(0);
    const append = vi.fn((route, bundle, bytes) => outbox.appendDelivery(route, bundle, bytes, true));
    const select = () => registry.select(1000, { getProgress: () => outbox.progress, append });

    registry.register(strategy);
    registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 80);
    registry.bind({ ...PROVIDER_ROUTE }, 2, Bundle.COMMON, InterruptedSelection, 80);
    registry.submit(PROVIDER_ROUTE, 1, 1, Uint8Array.of(1, 1, 1), 0, () => 0);
    registry.submit(PROVIDER_ROUTE, type, 2, Uint8Array.of(2), 0, () => 0);
    outbox.frames.writeRaw(new Uint8Array(10));
    outbox.append(PROVIDER_ROUTE, 1, 10, 0);
    select();
    outbox.advanceSendPosition(10);
    outbox.frames.writeRaw(new Uint8Array(20));
    outbox.append(PROVIDER_ROUTE, 1, 30, 10);
    strategy.interrupt = () => {
      throw new Error('selection failed');
    };

    expect(select).toThrow('selection failed');
    strategy.interrupt = undefined;
    outbox.advanceSendPosition(12);
    select();
    outbox.advanceSendPosition(13);
    select();
    expect(strategy.results).toEqual([
      Selection.Blocked,
      Selection.Blocked,
      Selection.Accepted,
      Selection.Full,
      Selection.Blocked,
      Selection.Accepted
    ]);
    expect(append.mock.calls.map(([, , bytes]) => bytes[0])).toEqual([1, 2]);
  });

  it('should finish a selection when the strategy writes an ordered frame on the same peer', () => {
    const egress = new Egress();
    const registry = new DeliveryRegistry();
    const strategy = new InterruptedSelection();
    const batches: Uint8Array[] = [];
    const send = (batch: Uint8Array) => batches.push(batch);
    const submit = (key: number) =>
      registry.submit(PROVIDER_ROUTE, 1, key, encodeDelivery(key), 0, () => egress.pendingBytes);

    egress.delivery = registry;
    registry.register(strategy);
    registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 1000);
    submit(1);
    strategy.interrupt = (include) => {
      strategy.interrupt = undefined;
      write(egress, PROVIDER_ROUTE, Uint8Array.of(2));
      submit(3);
      strategy.select(include);
    };

    expect(egress.flushDelivery(send)).toBe(true);
    expect(strategy.results).toEqual([Selection.Accepted, Selection.Full]);
    expect(registry.pendingBytes).toBe(encodeDelivery(3).length);
    egress.flush(send);
    expect(egress.flushDelivery(send)).toBe(true);
    expect(collectPayloads(batches).map((payload) => payload[0])).toEqual([1, 2, 3]);
    expect(registry.pendingBytes).toBe(0);
  });

  it.each(['release', 'clear'])('should isolate a replacement route during selection after %s', (action) => {
    const registry = new DeliveryRegistry();
    const strategy = new InterruptedSelection();
    const append = vi.fn();
    const select = (orderedOffset: bigint) =>
      registry.select(80, { getProgress: () => ({ orderedOffset, orderedBytes: 10, isBlocked: false }), append });

    registry.register(strategy);
    registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 80);
    registry.submit(PROVIDER_ROUTE, 1, 1, Uint8Array.of(1, 1, 1), 0, () => 0);
    strategy.interrupt = (include) => {
      strategy.interrupt = undefined;
      if (action === 'clear') registry.clear();
      else registry.release(PROVIDER_ROUTE);
      registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 80);
      registry.submit(PROVIDER_ROUTE, 1, 1, Uint8Array.of(2), 0, () => 0);
      select(0n);
      strategy.select(include);
    };

    registry.select(80, { getProgress: () => undefined, append });
    expect(registry.pendingBytes).toBe(1);
    select(10n);
    expect(strategy.results).toEqual([Selection.Accepted, Selection.Blocked, Selection.Blocked, Selection.Accepted]);
    expect(append.mock.calls.map(([, , bytes]) => bytes[0])).toEqual([1, 2]);
    expect(registry.pendingBytes).toBe(0);
  });

  it.each([1, 2])('should finish a committed frame before selecting for connection %i', (connection) => {
    const egress = new Egress();
    const registry = new DeliveryRegistry();
    const strategy = new InterruptedSelection();
    const second = { ...PROVIDER_ROUTE, connection };
    const sent: Uint8Array[] = [];
    const send = (batch: Uint8Array) => sent.push(batch);
    const takeValues = () => collectPayloads(sent.splice(0)).map((payload) => payload[0]);
    const bundles = [Bundle.createWithKey(1), Bundle.createWithKey(2)];
    let isWritable = true;

    egress.delivery = registry;
    registry.register(strategy);
    registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 1000);
    registry.bind(second, 2, Bundle.COMMON, InterruptedSelection, 1000);
    write(egress, PROVIDER_ROUTE, Uint8Array.of(10), undefined, bundles[0]);
    registry.submit(PROVIDER_ROUTE, 1, 1, encodeDelivery(1), 0, () => 0);
    registry.submit(second, 2, 1, encodeDelivery(2), 0, () => 0);
    expect(egress.flushDelivery(send)).toBe(false);
    write(egress, OTHER, Uint8Array.of(20), undefined, bundles[0]);
    write(egress, PROVIDER_ROUTE, Uint8Array.of(11), undefined, bundles[1]);
    write(egress, OTHER, Uint8Array.of(21), undefined, bundles[1]);
    egress.flush(
      (batch) => {
        send(batch);
        isWritable = false;
      },
      () => isWritable
    );
    expect(takeValues()).toEqual([10, 20]);

    strategy.interrupt = () => {
      throw new Error('selection failed');
    };

    expect(() => egress.flushDelivery(send)).toThrow('selection failed');
    strategy.interrupt = undefined;
    egress.flush(send);
    expect(takeValues()).toEqual([21]);
    expect(egress.flushDelivery(send)).toBe(false);
    sent.push(...flushAll(egress));
    expect(takeValues()).toEqual([1, 11]);
    expect(egress.flushDelivery(send)).toBe(true);
    expect(takeValues()).toEqual([2]);
  });
});
