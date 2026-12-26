import { describe, expect, it } from 'vitest';
import { BATCH_BYTES, Flush, MIN_FRAGMENT_BYTES } from './support/flush.js';
import { MetadataOutbox } from './support/outbox.js';

describe('shares', () => {
  it('should_round_each_share_down', () => {
    const share = Math.floor(BATCH_BYTES / 3);
    const names = ['a', 'b', 'c'];
    const flush = new Flush(
      ...names.map((name) =>
        MetadataOutbox.withFrames(name, [
          [1, share],
          [1, 1]
        ])
      )
    );

    flush.start();

    expect(flush.commitNext()).toEqual(names.map((name) => [name, 0, share]));
  });

  it('should_send_a_first_frame_that_exceeds_its_share', () => {
    const size = MIN_FRAGMENT_BYTES - 1;
    const names = [...'abcdefgh'];
    const flush = new Flush(
      ...names.map((name) =>
        MetadataOutbox.withFrames(name, [
          [1, size],
          [1, 1]
        ])
      )
    );

    flush.start();

    expect(size).toBeGreaterThan(BATCH_BYTES / names.length);
    expect(flush.commitNext()).toEqual(names.map((name) => [name, 0, size]));
  });

  it('should_reuse_the_slices_of_earlier_batches', () => {
    const flush = new Flush(MetadataOutbox.withFrames('a', [[1, 10]]));
    const { slices } = flush.planner;

    flush.start();
    flush.commitNext();

    expect(flush.planned).toHaveLength(1);
    expect(flush.planner.slices).toBe(slices);
    expect(slices).toHaveLength(0);
  });

  it('should_write_a_single_run_of_up_to_a_batch_directly', () => {
    const { planner } = new Flush();

    expect(planner.canWriteDirectly(MetadataOutbox.withFrames('a', [[1, BATCH_BYTES]]))).toBe(true);
    expect(planner.canWriteDirectly(MetadataOutbox.withFrames('a', [[1, BATCH_BYTES + 1]]))).toBe(false);
    expect(
      planner.canWriteDirectly(
        MetadataOutbox.withFrames('a', [
          [1, 10],
          [2, 10]
        ])
      )
    ).toBe(false);
  });

  it('should_wait_for_another_batch_after_a_full_one', () => {
    const { planner } = new Flush();

    expect(planner.targetBytes).toBe(BATCH_BYTES);
    expect(planner.getFlushThreshold(0)).toBe(BATCH_BYTES);
    expect(planner.getFlushThreshold(BATCH_BYTES - 1)).toBe(BATCH_BYTES);
    expect(planner.getFlushThreshold(BATCH_BYTES)).toBe(2 * BATCH_BYTES);
  });
});
