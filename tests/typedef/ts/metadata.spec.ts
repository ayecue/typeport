import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { FieldMetadata, Tag } from '@typeport/typedef-core';
import { Settings } from '../../../libs/typedef/ts/typedef-core/test/declarations.generated.js';

describe('field metadata', () => {
  it('should find the setting field by its exact tag', () => {
    const field = FieldMetadata.findByTag(Settings.fields, 'setting');

    expect.assert(field);
    expect(field.name).toBe('name');
    expect(FieldMetadata.findByTag(Settings.fields, 'Setting')).toBeUndefined();

    const key = Tag.find(field.tags, 'setting')?.value;
    const folder = process.env.TYPEPORT_EXCHANGE;

    expect.assert(typeof key === 'string');
    expect(key).toBe('tool.name');
    expect(field.property).toBe('name');
    expect(new Settings({}).name).toBe('tool');

    if (!folder) return;

    expect(readFileSync(join(folder, 'default.txt'), 'utf8')).toBe(new Settings({}).name);
    writeFileSync(join(folder, 'typescript/setting.txt'), key);
  });
});
