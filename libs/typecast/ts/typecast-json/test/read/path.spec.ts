import { describe, expect, it } from 'vitest';

import { JsonPath } from '../../src/read/path.js';
import { joinPath } from '../support/path.js';

describe('JsonPath', () => {
  it('should describe document and segmentless nodes as empty root', () => {
    expect(JsonPath.DOCUMENT.parent).toBeUndefined();
    expect(JsonPath.DOCUMENT.segment).toBeUndefined();
    expect(JsonPath.DOCUMENT.describe()).toBe('');
    expect(JsonPath.DOCUMENT.getSegments()).toEqual([]);
    expect(joinPath(undefined, undefined).describe()).toBe('');
  });

  it('should return fresh segment arrays each call in outermost first order', () => {
    const path = joinPath('programs', 1, 'name');
    const segments = path.getSegments();

    expect(segments).toEqual(['programs', 1, 'name']);
    expect(path.getSegments()).not.toBe(segments);

    segments.length = 0;
    segments.push('changed');
    expect(path.getSegments()).toEqual(['programs', 1, 'name']);
  });

  it('should include falsy zero indices and empty string keys', () => {
    expect(joinPath(0).getSegments()).toEqual([0]);
    expect(joinPath(0).describe()).toBe('[0]');
    expect(joinPath('items', 0).describe()).toBe('items[0]');
    expect(joinPath('aliases', '').getSegments()).toEqual(['aliases', '']);
    expect(joinPath('aliases', '').describe()).toBe('aliases[""]');
    expect(joinPath('').describe()).toBe('[""]');
  });

  it('should format plain ASCII unicode and hyphenated keys with dots after first segment', () => {
    expect(joinPath('name').describe()).toBe('name');
    expect(joinPath('programs', 'name').describe()).toBe('programs.name');
    expect(joinPath('user_name-1', '2nd-item').describe()).toBe('user_name-1.2nd-item');
    expect(joinPath('café', '名前').describe()).toBe('café.名前');
    expect(joinPath('0abc').describe()).toBe('0abc');
    expect(joinPath('parent', '0abc').describe()).toBe('parent.0abc');
  });

  it('should quote non plain keys with JSON stringify and mix indices correctly', () => {
    expect(joinPath('a b').describe()).toBe('["a b"]');
    expect(joinPath('a.b').describe()).toBe('["a.b"]');
    expect(joinPath('parent', 'a.b').describe()).toBe('parent["a.b"]');
    expect(joinPath('a"b').describe()).toBe('["a\\"b"]');
    expect(joinPath('key\nline').describe()).toBe('["key\\nline"]');
    expect(joinPath('💡').describe()).toBe('["💡"]');
    expect(joinPath('a b', 'c', 'd e', 2).describe()).toBe('["a b"].c["d e"][2]');

    expect(joinPath('programs', 1, 'name').describe()).toBe('programs[1].name');
    expect(joinPath(0, 'items').describe()).toBe('[0].items');
    expect(joinPath(0, 1, 'x').describe()).toBe('[0][1].x');
  });
});
