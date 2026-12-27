import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { LineLimits, LineLimitsOverlay } from '../../../libs/typedef/ts/typedef-core/test/declarations.generated.js';

describe('overlay values', () => {
  it('should distinguish omitted null and numeric overlay values', () => {
    const original = new LineLimits({ textPerLine: 80, tagsPerLine: 4 });
    const changes = [{}, { tagsPerLine: null }, { tagsPerLine: 0 }, { tagsPerLine: 0xffff_ffff }];
    const tags = changes.map((change) => {
      const updated = new LineLimitsOverlay(change).apply(original);

      expect(updated.textPerLine).toBe(80);

      return updated.tagsPerLine;
    });

    expect(tags).toEqual([4, null, 0, 0xffff_ffff]);
    expect(original.tagsPerLine).toBe(4);

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (!folder) return;

    expect(JSON.parse(readFileSync(join(folder, 'tags.json'), 'utf8'))).toEqual(tags);
    writeFileSync(join(folder, 'typescript/overlay.json'), JSON.stringify(tags));
  });
});
