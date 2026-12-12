import { describe, expect, it } from 'vitest';

import { StreamError } from '../../src/index.js';

describe('StreamError', () => {
  it('should be a range error naming the limit a record broke', () => {
    const error = StreamError.createRecordSize(300, 200);

    expect(error).toBeInstanceOf(RangeError);
    expect(error.message).toBe('a record of 300 bytes is longer than 200');
  });
});
