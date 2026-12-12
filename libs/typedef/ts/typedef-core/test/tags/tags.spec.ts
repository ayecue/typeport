import { describe, expect, it } from 'vitest';

import { FieldMetadata, Tag } from '../../src/index.js';
import { tags } from '../support/tags.js';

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
      { name: 'name', property: 'name', type: { kind: 'string' }, tags: [] },
      { name: 'secret_key', property: 'secretKey', type: { kind: 'string' }, tags: [{ name: 'hidden' }] }
    ];

    expect(FieldMetadata.findByTag(fields, 'hidden')?.property).toBe('secretKey');
  });
});
