import { describe, expect, it } from 'vitest';

import { Requirement, ValidationError } from '../../src/index.js';

describe('ValidationError', () => {
  it('should name the requirement and the path', () => {
    const error = new ValidationError(Requirement.MaxLength, [1, 2]);

    expect([error.message, error.path, error.requirement]).toEqual([
      'more bytes, items or entries than allowed at [1, 2]',
      [1, 2],
      Requirement.MaxLength
    ]);
  });
});
