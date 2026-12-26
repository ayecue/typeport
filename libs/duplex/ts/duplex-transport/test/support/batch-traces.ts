import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { inject } from 'vitest';

interface Turn {
  sends: { channel: number; connection: number; size: number; bundle?: number }[];
  batches: (string | number)[][];
}

export const traces = JSON.parse(readFileSync(join(inject('duplex'), 'fixtures/batches.json'), 'utf8')) as Record<
  string,
  Turn[]
>;
