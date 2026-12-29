import { describe, expect, it } from 'vitest';
import { Bundle } from '@typeport/duplex-strategy';

import { Flush } from './support/flush.js';
import { FIRST, MetadataOutbox, SECOND } from './support/outbox.js';

const COMMON = Bundle.getId(Bundle.COMMON);

describe('bundle scheduling in BatchStrategy', () => {
  it('should send bundles in the order they first appear', () => {
    const flush = new Flush([
      MetadataOutbox.withFrames([
        [SECOND, 10],
        [FIRST, 20]
      ]),
      MetadataOutbox.withFrames([
        [FIRST, 30],
        [COMMON, 40]
      ])
    ]);

    flush.begin();
    expect(flush.commitNext()).toEqual([[0, SECOND, 10]]);
    expect(flush.commitNext()).toEqual([
      [0, FIRST, 20],
      [1, FIRST, 30]
    ]);
    expect(flush.commitNext()).toEqual([[1, COMMON, 40]]);
    expect(flush.commitNext()).toBeUndefined();
  });

  it('should order the outboxes of a bundle by readiness', () => {
    const flush = new Flush([
      MetadataOutbox.withFrames([[FIRST, 10]]),
      MetadataOutbox.withFrames([[FIRST, 10]]),
      MetadataOutbox.withFrames([
        [SECOND, 10],
        [FIRST, 20]
      ])
    ]);

    flush.beginWith([2, 1, 0]);
    expect(flush.commitNext()).toEqual([[2, SECOND, 10]]);
    expect(flush.commitNext()).toEqual([
      [2, FIRST, 20],
      [1, FIRST, 10],
      [0, FIRST, 10]
    ]);
  });

  it('should send a bundle once per pass', () => {
    const flush = new Flush([
      MetadataOutbox.withFrames([
        [FIRST, 10],
        [SECOND, 10],
        [FIRST, 10]
      ])
    ]);

    flush.begin();
    expect(flush.commitNext()).toEqual([[0, FIRST, 10]]);
    expect(flush.commitNext()).toEqual([[0, SECOND, 10]]);
    expect(flush.commitNext()).toBeUndefined();

    flush.begin();
    expect(flush.commitNext()).toEqual([[0, FIRST, 10]]);
  });

  it('should resume an interrupted pass before later bundles', () => {
    const flush = new Flush([
      MetadataOutbox.withFrames([
        [FIRST, 10],
        [SECOND, 10]
      ]),
      MetadataOutbox.withFrames([
        [FIRST, 10],
        [SECOND, 10]
      ])
    ]);

    flush.begin();
    expect(flush.commitNext()).toEqual([
      [0, FIRST, 10],
      [1, FIRST, 10]
    ]);

    flush.outboxes.push(MetadataOutbox.withFrames([[FIRST, 10]]));
    flush.begin();
    expect(flush.commitNext()).toEqual([
      [0, SECOND, 10],
      [1, SECOND, 10]
    ]);
    expect(flush.commitNext()).toBeUndefined();

    flush.begin();
    expect(flush.commitNext()).toEqual([[2, FIRST, 10]]);
  });

  it('should exclude a separately sent route from the pass', () => {
    const flush = new Flush([
      MetadataOutbox.withFrames([[FIRST, 10]]),
      MetadataOutbox.withFrames([
        [FIRST, 10],
        [SECOND, 10]
      ])
    ]);

    flush.begin();
    expect(flush.commitRoute(1)).toEqual([1, FIRST, 10]);
    expect(flush.commitNext()).toEqual([[0, FIRST, 10]]);
    expect(flush.commitNext()).toBeUndefined();
  });
});
