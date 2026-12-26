import { ErrorCode } from '@typeport/duplex-core';
import { handleError } from '@typeport/handle-error';
import { afterEach, expect, it, vi } from 'vitest';

import { Bundle, Submission } from '../../src/index.js';
import { Egress } from '../../src/output/batch/egress.js';
import { DeliveryRegistry } from '../../src/output/delivery/registry.js';
import { collectPayloads, flushAll, OTHER, PROVIDER_ROUTE, write } from '../support/egress.js';
import { createInterruptedOutput, encodeDelivery, InterruptedSelection } from '../support/interrupted-selection.js';
import { FREE, FULL } from '../support/record-capacity.js';

afterEach(() => {
  vi.restoreAllMocks();
});

it.each(['is_absent', 'declines', 'throws'])(
  'should_finish_a_scheduled_batch_when_the_error_handler_%s',
  async (behavior) => {
    const { transport, failure, strategy, offer, scheduler, takeValues } = createInterruptedOutput();
    const handlerFailure = new Error('handler failed');
    const report = vi.spyOn(console, 'error').mockImplementation(() => {});

    if (behavior !== 'is_absent') {
      handleError.add(strategy, () => {
        if (behavior === 'throws') throw handlerFailure;

        return false;
      });
    }

    offer(1);
    scheduler.drainDeferred();
    await transport.drain();
    expect(takeValues()).toEqual([1]);
    expect(report.mock.calls).toEqual(behavior === 'throws' ? [[failure, handlerFailure]] : [[failure]]);
  }
);

it('should_flush_after_a_synchronous_selection_failure_without_another_write_or_drain', () => {
  const { writer, failure, offer, scheduler, takeValues } = createInterruptedOutput();

  offer(1);
  expect(() => writer.flush()).toThrow(failure);
  expect(takeValues()).toEqual([]);
  scheduler.drainDeferred();
  expect(takeValues()).toEqual([1]);
  expect(writer.isIdle).toBe(true);
});

it('should_finish_a_ready_sibling_even_if_the_first_strategy_never_selects', () => {
  const { failure, strategy, sibling, offer, offerSibling, scheduler, takeValues } = createInterruptedOutput();
  const report = vi.fn(() => true);

  handleError.add(strategy, report);
  vi.spyOn(strategy, 'select').mockImplementation(() => {
    throw failure;
  });
  offer(1);
  offerSibling(2);
  scheduler.drainDeferred();
  expect(takeValues()).toEqual([2]);
  expect(sibling.getStats()).toBe(1);
  expect(report).toHaveBeenCalledWith(failure);
  expect(scheduler.timerCount).toBe(0);
});

it('should_send_the_accepted_frames_once_after_the_selection_throws', async () => {
  const { driver, transport, writer, failure, strategy, offer, takeValues } = createInterruptedOutput();

  offer(1);
  offer(2);
  expect(() => writer.flush()).toThrow(failure);
  expect([strategy.getStats(), writer.pendingStrategyBytes]).toEqual([2, 0]);
  expect(writer.orderedBytes).toBe(encodeDelivery(1).length * 2);

  await transport.drain();
  expect(takeValues()).toEqual([1, 2]);
  await transport.drain();
  expect(driver.postedBatches).toEqual([]);
  expect(writer.isIdle).toBe(true);
});

it('should_reject_a_drain_with_the_exception_and_finish_the_next_one', async () => {
  const { transport, failure, strategy, offer, send, takeValues } = createInterruptedOutput();

  offer(1);
  send(2);
  await expect(transport.drain()).rejects.toBe(failure);
  strategy.interrupt = undefined;
  await transport.drain();
  expect(takeValues().sort()).toEqual([1, 2]);
});

it('should_send_an_accepted_frame_that_needs_several_batches', async () => {
  const { driver, transport, writer, failure, offer } = createInterruptedOutput();

  offer(1, 150_000);
  expect(() => writer.flush()).toThrow(failure);
  await transport.drain();
  expect(driver.postedBatches.length).toBeGreaterThan(1);
  expect(collectPayloads(driver.postedBatches)).toEqual([new Uint8Array(150_000).fill(1)]);
});

it('should_give_ordered_output_and_other_strategies_a_turn_after_the_exception', () => {
  const { writer, failure, strategy, sibling, offer, offerSibling, send, takeValues } = createInterruptedOutput();
  const select = vi.spyOn(strategy, 'select').mockImplementation(() => {
    throw failure;
  });

  offer(1);
  offerSibling(2);
  send(3);
  expect(() => writer.flush()).toThrow(failure);
  writer.flush();
  expect(takeValues()).toEqual([3]);
  writer.flush();
  expect(takeValues()).toEqual([2]);
  expect([select.mock.calls.length, sibling.getStats()]).toEqual([1, 1]);
});

it('should_send_the_accepted_frames_once_when_the_driver_has_capacity_again', () => {
  const { driver, scheduler, writer, failure, offer, takeValues } = createInterruptedOutput();

  driver.capacity = FULL;
  driver.notifies = true;
  offer(1);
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

it('should_not_repeat_a_refused_write_of_the_accepted_frames', () => {
  const { driver, scheduler, transport, writer, failure, offer } = createInterruptedOutput();
  const submit = vi.spyOn(driver, 'submit').mockReturnValue(Submission.fail(ErrorCode.Overload));

  offer(1);
  expect(() => writer.flush()).toThrow(failure);
  writer.flushAll();
  expect(transport.endReason).toBe(ErrorCode.Overload);
  driver.resumeWrites();
  writer.flushAll();
  scheduler.drainDeferred();
  expect(submit).toHaveBeenCalledOnce();
});

it.each([true, false])(
  'should_discard_the_accepted_frames_if_the_selection_ends_the_transport (throws %s)',
  (throws) => {
    const { driver, scheduler, transport, writer, failure, strategy, offer } = createInterruptedOutput();

    strategy.interrupt = () => {
      driver.disconnect();
      if (throws) throw failure;
    };

    offer(1);
    if (throws) expect(() => writer.flush()).toThrow(failure);
    else writer.flush();
    writer.flushAll();
    scheduler.drainDeferred();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect([writer.orderedBytes, writer.pendingStrategyBytes]).toEqual([0, 0]);
    expect(driver.postedBatches).toEqual([]);
  }
);

it('should_select_nothing_if_the_capacity_check_ends_the_transport', () => {
  const { driver, writer, strategy, offer } = createInterruptedOutput();

  offer(1);
  vi.spyOn(driver, 'recordCapacity', 'get').mockImplementationOnce(() => {
    driver.disconnect();

    return FREE;
  });
  strategy.interrupt = undefined;
  expect(() => writer.flush()).not.toThrow();
  expect([strategy.getStats(), driver.postedBatches.length]).toEqual([0, 0]);
});

it('should_drop_the_accepted_frames_if_the_selection_clears_the_output', () => {
  const egress = new Egress();
  const registry = new DeliveryRegistry();
  const strategy = new InterruptedSelection();
  const sent: Uint8Array[] = [];

  egress.delivery = registry;
  registry.register(strategy);
  registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 1000);
  registry.offer(PROVIDER_ROUTE, 1, 1, encodeDelivery(1), 0, () => 0);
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

it('should_move_the_boundaries_of_the_other_frames_past_the_accepted_ones', () => {
  const registry = new DeliveryRegistry();
  const strategy = new InterruptedSelection();
  const append = vi.fn();
  const select = (byteOffset: number, queueBytes: number) =>
    registry.select(1000, { getProgress: () => ({ byteOffset, queueBytes, fragmented: false }), append });

  registry.register(strategy);
  registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 80);
  registry.offer(PROVIDER_ROUTE, 1, 1, Uint8Array.of(1, 1, 1), 0, () => 0);
  registry.offer(PROVIDER_ROUTE, 1, 2, Uint8Array.of(2), 0, () => 0);
  select(0, 10);
  strategy.interrupt = () => {
    throw new Error('selection failed');
  };

  expect(() => select(10, 20)).toThrow('selection failed');
  strategy.interrupt = undefined;
  select(12, 21);
  select(13, 20);
  expect(strategy.results).toEqual(['blocked', 'blocked', 'accepted', 'full', 'blocked', 'accepted']);
  expect(append.mock.calls.map(([, , bytes]) => bytes[0])).toEqual([1, 2]);
});

it('should_resume_an_unfinished_bundle_pass_without_the_accepted_frames', () => {
  const egress = new Egress();
  const registry = new DeliveryRegistry();
  const strategy = new InterruptedSelection();
  const sent: Uint8Array[] = [];
  const send = (batch: Uint8Array) => sent.push(batch);
  const takeValues = () => collectPayloads(sent.splice(0)).map((payload) => payload[0]);
  const bundles = [Bundle.createWithKey(1), Bundle.createWithKey(2)];
  let isWritable = true;

  egress.delivery = registry;
  registry.register(strategy);
  registry.bind(PROVIDER_ROUTE, 1, Bundle.COMMON, InterruptedSelection, 1000);
  write(egress, PROVIDER_ROUTE, Uint8Array.of(10), undefined, bundles[0]);
  registry.offer(PROVIDER_ROUTE, 1, 1, encodeDelivery(1), 0, () => 0);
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
  egress.flush(send);
  expect(takeValues()).toEqual([21]);
  sent.push(...flushAll(egress));
  expect(takeValues()).toEqual([1, 11]);
});
