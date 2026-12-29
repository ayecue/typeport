import { describe, expect, it } from 'vitest';
import { StreamError } from '@typeport/typecast-core';

import { NewlineEnvelope } from '../../src/index.js';
import { encodeText } from '@typeport/typecast-test-support';

describe('NewlineEnvelope', () => {
  it('should find the record before a newline', () => {
    const bytes = encodeText('{"a":1}\n{');

    expect(NewlineEnvelope.instance.findRecord(bytes, 0, bytes.length, 64)).toEqual({ start: 0, end: 7, next: 8 });
    expect(NewlineEnvelope.instance.findRecord(encodeText('{"a":'), 0, 5, 64)).toBeUndefined();
  });

  it('should refuse a record longer than the limit', () => {
    expect(() => NewlineEnvelope.instance.findRecord(encodeText('12345'), 0, 5, 4)).toThrow(StreamError);
    expect(NewlineEnvelope.instance.findRecord(encodeText('1234\n'), 0, 5, 4)?.end).toBe(4);
  });
});
