import { describe, expect, it } from 'vitest';
import { BATCH_BYTES, Flush, MIN_FRAGMENT_BYTES } from './support/flush.js';
import { MetadataOutbox } from './support/outbox.js';

describe('fragments', () => {
  const { HEADER_BYTES } = MetadataOutbox;

  it('should_split_a_large_frame_into_fragments', () => {
    const size = HEADER_BYTES + BATCH_BYTES + 1;
    const flush = new Flush(MetadataOutbox.withFrames('a', [[1, size]]));

    flush.start();
    expect(flush.commitNext()).toEqual([['a', 0, HEADER_BYTES + BATCH_BYTES]]);
    expect(flush.planned[0]!.fragment).toEqual({ contentStart: HEADER_BYTES, endsInput: false, endsMessage: false });

    flush.start();
    expect(flush.commitNext()).toEqual([['a', HEADER_BYTES + BATCH_BYTES, size]]);
    expect(flush.planned[0]).toMatchObject({
      lastFrameStart: 0,
      fragment: { contentStart: HEADER_BYTES + BATCH_BYTES, endsInput: true, endsMessage: true }
    });
    expect(flush.outboxes[0]!.frontRun).toBeUndefined();
  });

  it('should_end_a_fragment_that_fills_its_batch_exactly', () => {
    const size = HEADER_BYTES + BATCH_BYTES;
    const flush = new Flush(MetadataOutbox.withFrames('a', [[1, size]]));

    flush.start();

    expect(flush.commitNext()).toEqual([['a', 0, size]]);
    expect(flush.planned[0]!.fragment).toEqual({ contentStart: HEADER_BYTES, endsInput: true, endsMessage: true });
  });

  it.each([
    [MIN_FRAGMENT_BYTES, 2],
    [MIN_FRAGMENT_BYTES - 1, 1]
  ])('should_fill_the_last_%i_bytes_of_a_batch_with_%i_slices_in_total', (left, count) => {
    const first = BATCH_BYTES - left;
    const flush = new Flush(
      MetadataOutbox.withFrames('a', [
        [1, first],
        [1, 2 * BATCH_BYTES]
      ])
    );
    const expected = [
      ['a', 0, first],
      ['a', first, first + HEADER_BYTES + left]
    ];

    flush.start();

    expect(flush.commitNext()).toEqual(expected.slice(0, count));
  });

  it('should_send_fragments_of_the_minimum_from_small_shares', () => {
    const names = [...'abcdefgh'];
    const flush = new Flush(...names.map((name) => MetadataOutbox.withFrames(name, [[1, BATCH_BYTES]])));

    flush.start();

    expect(flush.commitNext()).toEqual(names.map((name) => [name, 0, HEADER_BYTES + MIN_FRAGMENT_BYTES]));
  });
});
