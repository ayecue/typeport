import { ChunkOutcomeKind, type ChunkAssembler } from '../../src/index.js';

export const CHUNK_LENGTH = 4096;
export const U32_MAX = 0xffff_ffff;

export function addAll(
  assembler: ChunkAssembler,
  chunks: [number[], boolean][],
  readLimit: (firstChunk: Uint8Array) => number | undefined
) {
  return chunks.map(([chunk, isFinal]) => {
    const outcome = assembler.add(new Uint8Array(chunk), isFinal, readLimit);

    return outcome.kind === ChunkOutcomeKind.Complete ? [...outcome.bytes] : ChunkOutcomeKind[outcome.kind];
  });
}
