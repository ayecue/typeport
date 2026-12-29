import { describe, expect, it } from 'vitest';
import { Bundle } from '@typeport/duplex-strategy';

import { BatchStrategy, MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES } from '../src/index.js';
import { Flush } from './support/flush.js';
import { MetadataOutbox, QueueSet } from './support/outbox.js';

const COMMON = Bundle.getId(Bundle.COMMON);

describe('budget shares and thresholds in BatchStrategy', () => {
  it('should round each share down', () => {
    const share = Math.floor(MAX_BATCH_BYTES / 3);
    const flush = new Flush(
      Array.from({ length: 3 }, () =>
        MetadataOutbox.withFrames([
          [COMMON, share],
          [COMMON, 1]
        ])
      )
    );

    flush.begin();
    expect(flush.strategy.plan(new QueueSet(flush.outboxes), flush.grants)).toBe(true);
    expect(flush.grants).toHaveLength(3);
    expect(flush.grants.every((grant) => grant.byteBudget === share)).toBe(true);
  });

  it('should clamp fragment size to MIN_FRAGMENT_BYTES for small shares', () => {
    const flush = new Flush(Array.from({ length: 8 }, () => MetadataOutbox.withFrames([[COMMON, MAX_BATCH_BYTES]])));

    flush.begin();
    expect(flush.strategy.plan(new QueueSet(flush.outboxes), flush.grants)).toBe(true);
    expect(flush.grants).toHaveLength(8);
    expect(
      flush.grants.every(
        (grant) =>
          grant.byteBudget === MAX_BATCH_BYTES / 8 &&
          grant.fragmentSize === MIN_FRAGMENT_BYTES &&
          grant.minFragment === MIN_FRAGMENT_BYTES
      )
    ).toBe(true);
  });

  it('should await another batch after a full one', () => {
    const strategy = new BatchStrategy();

    expect(strategy.targetBytes).toBe(MAX_BATCH_BYTES);
    expect(strategy.getFlushThreshold(0)).toBe(MAX_BATCH_BYTES);
    expect(strategy.getFlushThreshold(MAX_BATCH_BYTES - 1)).toBe(MAX_BATCH_BYTES);
    expect(strategy.getFlushThreshold(MAX_BATCH_BYTES)).toBe(2 * MAX_BATCH_BYTES);
  });
});
