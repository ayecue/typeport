import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { inject } from 'vitest';

export function getVersions(): [number, number][] {
  const history = join(inject('duplex'), 'core', '.history');

  return readdirSync(history)
    .filter((file) => file.endsWith('.notes'))
    .flatMap((file) => [...readFileSync(join(history, file), 'utf8').matchAll(/^# (\d+)\.(\d+)/gm)])
    .map((match): [number, number] => [Number(match[1]), Number(match[2])])
    .sort(([major, minor], [otherMajor, otherMinor]) => major - otherMajor || minor - otherMinor);
}
