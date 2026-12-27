import { describe, expect, it } from 'vitest';

import { EncodeError, EncodeFailure } from '../src/index.js';

describe('EncodeError', () => {
  it('should report unavailable values with its failure enum and name', () => {
    expect(EncodeFailure.Unavailable).toBe(0);

    const error = new EncodeError(EncodeFailure.Unavailable);

    expect(error).toBeInstanceOf(Error);
    expect(error).toBeInstanceOf(EncodeError);
    expect(error.name).toBe('EncodeError');
    expect(error.failure).toBe(EncodeFailure.Unavailable);
    expect(error.message).toBe('the minor written does not declare the value');
    expect(String(error)).toBe('EncodeError: the minor written does not declare the value');
    expect(new EncodeError(EncodeFailure.Unavailable)).not.toBe(error);
  });
});
