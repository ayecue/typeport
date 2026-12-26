import { COMMON_BUNDLE_ID } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { Flush } from './support/flush.js';
import { MetadataOutbox } from './support/outbox.js';

describe('bundles', () => {
  it('should_send_bundles_in_the_order_they_first_appear', () => {
    const flush = new Flush(
      MetadataOutbox.withFrames('a', [
        [2, 10],
        [1, 20]
      ]),
      MetadataOutbox.withFrames('b', [
        [1, 30],
        [COMMON_BUNDLE_ID, 40]
      ])
    );

    flush.start();

    expect(flush.commitNext()).toEqual([['a', 0, 10]]);
    expect(flush.commitNext()).toEqual([
      ['a', 10, 30],
      ['b', 0, 30]
    ]);
    expect(flush.commitNext()).toEqual([['b', 30, 70]]);
    expect(flush.commitNext()).toBeUndefined();
  });

  it('should_order_the_outboxes_of_a_bundle_by_readiness', () => {
    const a = MetadataOutbox.withFrames('a', [[1, 10]]);
    const b = MetadataOutbox.withFrames('b', [[1, 10]]);
    const c = MetadataOutbox.withFrames('c', [
      [2, 10],
      [1, 20]
    ]);
    const flush = new Flush(a, b, c);

    flush.start([c, b, a]);

    expect(flush.commitNext()).toEqual([['c', 0, 10]]);
    expect(flush.commitNext()).toEqual([
      ['c', 10, 30],
      ['b', 0, 10],
      ['a', 0, 10]
    ]);
  });

  it('should_send_a_bundle_once_per_pass', () => {
    const flush = new Flush(
      MetadataOutbox.withFrames('a', [
        [1, 10],
        [2, 10],
        [1, 10]
      ])
    );

    flush.start();
    expect(flush.commitNext()).toEqual([['a', 0, 10]]);
    expect(flush.commitNext()).toEqual([['a', 10, 20]]);
    expect(flush.commitNext()).toBeUndefined();

    flush.start();
    expect(flush.commitNext()).toEqual([['a', 20, 30]]);
  });

  it('should_resume_an_interrupted_pass_then_start_a_fresh_one', () => {
    const frames = [
      [1, 10],
      [2, 10]
    ] as const;
    const flush = new Flush(MetadataOutbox.withFrames('a', frames), MetadataOutbox.withFrames('b', frames));

    flush.start();
    expect(flush.commitNext()).toEqual([
      ['a', 0, 10],
      ['b', 0, 10]
    ]);

    flush.outboxes.push(MetadataOutbox.withFrames('c', [[1, 10]]));
    flush.start();
    expect(flush.commitNext()).toEqual([
      ['a', 10, 20],
      ['b', 10, 20]
    ]);

    flush.start();
    expect(flush.commitNext()).toEqual([['c', 0, 10]]);
  });

  it('should_exclude_a_separately_sent_route_from_the_pass', () => {
    const route = MetadataOutbox.withFrames('b', [
      [1, 10],
      [2, 10]
    ]);
    const flush = new Flush(MetadataOutbox.withFrames('a', [[1, 10]]), route);

    flush.start();

    expect(flush.commitRoute(route)).toEqual([['b', 0, 10]]);
    expect(flush.commitNext()).toEqual([['a', 0, 10]]);
    expect(flush.commitNext()).toBeUndefined();
  });
});
