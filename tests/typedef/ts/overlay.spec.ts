import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { LineLimits, LineLimitsOverlay } from '@typeport/typedef-test-support/declarations';

interface OverlayVector {
  readonly initialTextPerLine: number;
  readonly initialTagsPerLine: number;
  readonly expectedTagsPerLine: readonly (number | null)[];
}

const vector = (
  JSON.parse(readFileSync(resolve('tests/typedef/vectors/compatibility.json'), 'utf8')) as {
    readonly overlay: OverlayVector;
  }
).overlay;

describe('overlay values', () => {
  it('should distinguish omitted null and numeric overlay values', () => {
    const original = new LineLimits({
      textPerLine: vector.initialTextPerLine,
      tagsPerLine: vector.initialTagsPerLine
    });
    const changes = [{}, { tagsPerLine: null }, { tagsPerLine: 0 }, { tagsPerLine: 0xffff_ffff }];
    const tags = changes.map((change) => {
      const updated = new LineLimitsOverlay(change).apply(original);

      expect(updated.textPerLine).toBe(vector.initialTextPerLine);

      return updated.tagsPerLine;
    });

    expect(tags).toEqual(vector.expectedTagsPerLine);
    expect(original.tagsPerLine).toBe(vector.initialTagsPerLine);

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (!folder) return;

    expect(JSON.parse(readFileSync(join(folder, 'tags.json'), 'utf8'))).toEqual(tags);
    writeFileSync(join(folder, 'typescript/overlay.json'), JSON.stringify(tags));
  });
});
