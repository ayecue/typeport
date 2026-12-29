import { ValueKind } from '../../src/tags/metadata.js';
import { describe, expect, it } from 'vitest';

import { FieldMetadata, Tag } from '../../src/index.js';
import { tags } from '@typeport/typedef-test-support';

describe('tags', () => {
  it('should find the first tag of a name', () => {
    expect(Tag.find(tags, 'alias')).toEqual({ name: 'alias', value: 'a' });
    expect(Tag.find(tags, 'range')).toBeUndefined();
  });

  it('should find every tag of a name in order', () => {
    expect(Tag.findAll(tags, 'alias').map((tag) => tag.value)).toEqual(['a', 'b']);
  });

  it('should find the first field with a tag', () => {
    const fields: readonly FieldMetadata[] = [
      { name: 'name', property: 'name', type: { kind: ValueKind.String }, tags: [] },
      { name: 'secret_key', property: 'secretKey', type: { kind: ValueKind.String }, tags: [{ name: 'hidden' }] }
    ];

    expect(FieldMetadata.findByTag(fields, 'hidden')?.property).toBe('secretKey');
  });

  it('should return exact instances from find and find all without mutating inputs', () => {
    const input = Object.freeze(tags);
    const firstAlias = input[0]!;
    const alias = Tag.find(input, 'alias');
    const all = Tag.findAll(input, 'alias');

    expect(alias).toBe(firstAlias);
    expect(all).toHaveLength(2);
    expect(all[0]).toBe(input[0]);
    expect(all[1]).toBe(input[2]);
    expect(all).not.toBe(input);

    all.length = 0;
    expect(input).toHaveLength(3);
    expect(Tag.find([], 'alias')).toBeUndefined();
    expect(Tag.findAll([], 'alias')).toEqual([]);
    expect(Tag.findAll(input, 'absent')).toEqual([]);
  });

  it('should treat marker false zero and empty string tag values as present tags', () => {
    const values = [undefined, false, 0, ''];

    for (const value of values) {
      const tag = value === undefined ? new Tag('hidden') : new Tag('hidden', value);
      const field = new FieldMetadata('secret', 'secretKey', { kind: ValueKind.String }, [tag]);
      const other = new FieldMetadata('plain', 'plain', { kind: ValueKind.String }, []);

      expect(tag.value).toBe(value);
      expect(Tag.find([tag], 'hidden')).toBe(tag);
      expect(FieldMetadata.findByTag([other, field], 'hidden')).toBe(field);
    }
  });

  it('should return first matching field by identity and match tag names exactly', () => {
    const tag = new Tag('alias', 'first');
    const secondTag = new Tag('alias', 'second');
    const first = new FieldMetadata('a', 'aProp', { kind: ValueKind.String }, [tag], 'docs for a');
    const second = new FieldMetadata('b', 'bProp', { kind: ValueKind.String }, [secondTag]);
    const similar = new FieldMetadata('c', 'cProp', { kind: ValueKind.String }, [new Tag('aliases')]);

    expect(FieldMetadata.findByTag([similar, first, second], 'alias')).toBe(first);
    expect(FieldMetadata.findByTag([similar], 'alias')).toBeUndefined();
    expect(FieldMetadata.findByTag([], 'alias')).toBeUndefined();
    expect(first.name).toBe('a');
    expect(first.property).toBe('aProp');
    expect(first.type).toEqual({ kind: ValueKind.String });
    expect(first.tags).toEqual([tag]);
    expect(first.docs).toBe('docs for a');
    expect(second.docs).toBeUndefined();
  });

  it('should preserve nested record and bigint tag values by reference', () => {
    const value = { limit: 5, nested: { enabled: true, ratio: 0.5 } };
    const tag = new Tag('meta', value);
    const bigintTag = new Tag('wide', 123_456_789_012_345_678n);

    expect(tag.value).toBe(value);
    expect(Tag.find([tag], 'meta')?.value).toBe(value);
    expect(bigintTag.value).toBe(123_456_789_012_345_678n);
  });
});
