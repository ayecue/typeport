import { describe, expect, it } from 'vitest';

import { ChunkAssembler, ChunkOutcomeKind } from '../../src/index.js';
import { addAll } from '../support/chunks.js';

describe('ChunkAssembler', () => {
  it('should join the chunks of a record', () => {
    const outcomes = addAll(
      new ChunkAssembler(),
      [
        [[1, 2], false],
        [[3], false],
        [[4], true]
      ],
      () => 4
    );

    expect(outcomes).toEqual(['Incomplete', 'Incomplete', [1, 2, 3, 4]]);
  });

  it('should read the limit from only the first chunk of each record', () => {
    const firstChunks: number[][] = [];

    addAll(
      new ChunkAssembler(),
      [
        [[1], false],
        [[2], true],
        [[3], true]
      ],
      (firstChunk) => {
        firstChunks.push([...firstChunk]);

        return 8;
      }
    );

    expect(firstChunks).toEqual([[1], [3]]);
  });

  it('should drop a refused record up to its last chunk', () => {
    const outcomes = addAll(
      new ChunkAssembler(),
      [
        [[9], false],
        [[9], true],
        [[5], true]
      ],
      (firstChunk) => (firstChunk[0] === 9 ? undefined : 8)
    );

    expect(outcomes).toEqual(['Refusal', 'Refusal', [5]]);
  });

  it('should drop a record that outgrows its limit up to its last chunk', () => {
    const outcomes = addAll(
      new ChunkAssembler(),
      [
        [[1, 2], false],
        [[3, 4], false],
        [[5], true],
        [[6], true]
      ],
      () => 3
    );

    expect(outcomes).toEqual(['Incomplete', 'Refusal', 'Refusal', [6]]);
  });

  it('should start a new record once cleared', () => {
    const assembler = new ChunkAssembler();

    assembler.add(new Uint8Array([1]), false, () => 8);
    assembler.clear();

    expect(addAll(assembler, [[[2], true]], () => 8)).toEqual([[2]]);
  });
});
