import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { FieldMetadata, Tag } from '@typeport/typedef-core';
import { Settings } from '@typeport/typedef-test-support/declarations';

interface MetadataVector {
  readonly tag: string;
  readonly wrongCaseTag: string;
  readonly expectedField: string;
  readonly expectedValue: string;
  readonly expectedDefault: string;
}

const vector = (
  JSON.parse(readFileSync(resolve('tests/typedef/vectors/compatibility.json'), 'utf8')) as {
    readonly metadata: MetadataVector;
  }
).metadata;

describe('field metadata', () => {
  it('should find the setting field by its exact tag', () => {
    const field = FieldMetadata.findByTag(Settings.fields, vector.tag);

    expect.assert(field);
    expect(field.name).toBe(vector.expectedField);
    expect(FieldMetadata.findByTag(Settings.fields, vector.wrongCaseTag)).toBeUndefined();

    const key = Tag.find(field.tags, vector.tag)?.value;
    const folder = process.env.TYPEPORT_EXCHANGE;

    expect.assert(typeof key === 'string');
    expect(key).toBe(vector.expectedValue);
    expect(field.property).toBe(vector.expectedField);
    expect(new Settings({}).name).toBe(vector.expectedDefault);

    if (!folder) return;

    expect(readFileSync(join(folder, 'default.txt'), 'utf8')).toBe(new Settings({}).name);
    writeFileSync(join(folder, 'typescript/setting.txt'), key);
  });
});
