import { describe, expect, it } from 'vitest';

import { ChunkAssembler, ChunkOutcomeKind, type ChunkOutcome } from '../../src/index.js';
import { recordAllocations } from '../support/allocations.js';
import { addAll } from '../support/chunks.js';

const CHUNK_LENGTH = 4096;
const U32_MAX = 0xffff_ffff;

describe('ChunkAssembler memory', () => {
  it.each([NaN, Infinity, -1, 0.5])('should_refuse_an_invalid_byte_limit (%s)', (limit) => {
    const assembler = new ChunkAssembler();

    expect(assembler.add(new Uint8Array(), true, () => limit)).toEqual({ kind: ChunkOutcomeKind.Refusal });
  });

  it.each([CHUNK_LENGTH, U32_MAX, Number.MAX_SAFE_INTEGER])(
    'should_allocate_for_the_first_chunk_instead_of_its_limit (%i)',
    (limit) => {
      const assembler = new ChunkAssembler();
      const chunk = new Uint8Array([1, 2, 3, 4, 5]);

      expect(recordAllocations(() => assembler.add(chunk, false, () => limit))).toEqual([5]);
      expect(addAll(assembler, [[[6], true]], () => undefined)).toEqual([[1, 2, 3, 4, 5, 6]]);
    }
  );

  it('should_join_single_byte_chunks_in_linear_memory', () => {
    const assembler = new ChunkAssembler();
    const chunks = Array.from({ length: CHUNK_LENGTH }, (_, index) => new Uint8Array([index]));
    let outcome: ChunkOutcome | undefined;

    const lengths = recordAllocations(() => {
      for (const [index, chunk] of chunks.entries())
        outcome = assembler.add(chunk, index === chunks.length - 1, () => U32_MAX);
    });

    expect(outcome).toEqual({
      kind: ChunkOutcomeKind.Complete,
      bytes: Uint8Array.from({ length: CHUNK_LENGTH }, (_, index) => index)
    });
    expect(lengths.reduce((total, length) => total + length, 0)).toBeLessThan(CHUNK_LENGTH * 2);
  });

  it('should_allocate_the_limit_once_half_the_record_has_arrived', () => {
    const assembler = new ChunkAssembler();
    const chunk = new Uint8Array(CHUNK_LENGTH);
    const limit = CHUNK_LENGTH * 4 + 1;

    const lengths = recordAllocations(() => {
      for (let count = 0; count < 4; count++) assembler.add(chunk, false, () => limit);
      assembler.add(chunk.subarray(0, 1), true, () => undefined);
    });

    expect(lengths).toEqual([CHUNK_LENGTH, CHUNK_LENGTH * 2, limit]);
  });

  it('should_allocate_only_the_record_length_for_a_final_chunk', () => {
    const assembler = new ChunkAssembler();
    const chunk = new Uint8Array(CHUNK_LENGTH);

    const lengths = recordAllocations(() => {
      for (let count = 0; count < 2; count++) assembler.add(chunk, false, () => U32_MAX);
      assembler.add(chunk.subarray(0, 1), true, () => undefined);
    });

    expect(lengths).toEqual([CHUNK_LENGTH, CHUNK_LENGTH * 2, CHUNK_LENGTH * 2 + 1]);
  });

  it('should_refuse_a_chunk_over_the_limit_without_allocating', () => {
    const assembler = new ChunkAssembler();
    const chunk = new Uint8Array(CHUNK_LENGTH);
    let outcome: ChunkOutcome | undefined;

    const lengths = recordAllocations(() => {
      outcome = assembler.add(chunk, false, () => CHUNK_LENGTH - 1);
    });

    expect(outcome).toEqual({ kind: ChunkOutcomeKind.Refusal });
    expect(lengths).toEqual([]);
    expect(
      addAll(
        assembler,
        [
          [[1], true],
          [[2], true]
        ],
        () => 1
      )
    ).toEqual(['Refusal', [2]]);
  });

  it('should_keep_the_record_when_the_caller_reuses_its_chunk', () => {
    const assembler = new ChunkAssembler();
    const chunk = new Uint8Array([1]);

    assembler.add(chunk, false, () => U32_MAX);
    chunk[0] = 2;

    const outcome = assembler.add(chunk, true, () => undefined);

    chunk[0] = 3;

    const single = assembler.add(chunk, true, () => 1);

    chunk[0] = 4;
    expect(outcome).toEqual({ kind: ChunkOutcomeKind.Complete, bytes: new Uint8Array([1, 2]) });
    expect(single).toEqual({ kind: ChunkOutcomeKind.Complete, bytes: new Uint8Array([3]) });
  });

  it('should_accept_empty_chunks', () => {
    const outcomes = addAll(
      new ChunkAssembler(),
      [
        [[], false],
        [[], true],
        [[1], true]
      ],
      () => 0
    );

    expect(outcomes).toEqual(['Incomplete', [], 'Refusal']);
  });
});
