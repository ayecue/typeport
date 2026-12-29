export const SIZES = [32, 1 << 10, 1 << 20] as const;

export const TEXTS = { ascii: 'abcdefgh', latin: 'éàüñ', multilingual: 'abé東🙂' } as const;

/** Repeats an operation that is shorter than the clock's resolution. */
export function repeat(count: number, operation: () => void): () => void {
  return () => {
    for (let round = 0; round < count; round++) operation();
  };
}

export function countRounds(bytes: number): number {
  return bytes < 64 * 1024 ? 100 : 1;
}

export function createText(pattern: string, bytes: number): string {
  const size = Buffer.byteLength(pattern);

  return pattern.repeat(Math.floor(bytes / size)) + 'a'.repeat(bytes % size);
}

export function createBytes(length: number): Uint8Array {
  return Uint8Array.from({ length }, (_, index) => index);
}
