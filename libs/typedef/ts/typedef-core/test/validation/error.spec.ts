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

  it('should describe every requirement consistently in messages', () => {
    expect(Requirement.MinLength).toBe(1);
    expect(Requirement.MaxLength).toBe(2);
    expect(Requirement.Minimum).toBe(3);
    expect(Requirement.Maximum).toBe(4);
    expect(Requirement.Pattern).toBe(5);

    expect(ValidationError.describeRequirement(Requirement.MinLength)).toBe(
      'fewer bytes, items or entries than required'
    );
    expect(ValidationError.describeRequirement(Requirement.MaxLength)).toBe(
      'more bytes, items or entries than allowed'
    );
    expect(ValidationError.describeRequirement(Requirement.Minimum)).toBe('below the minimum');
    expect(ValidationError.describeRequirement(Requirement.Maximum)).toBe('above the maximum');
    expect(ValidationError.describeRequirement(Requirement.Pattern)).toBe("doesn't match the pattern");

    for (const requirement of [
      Requirement.MinLength,
      Requirement.MaxLength,
      Requirement.Minimum,
      Requirement.Maximum,
      Requirement.Pattern
    ]) {
      const error = new ValidationError(requirement, [4]);

      expect(error.message).toBe(`${ValidationError.describeRequirement(requirement)} at [4]`);
      expect(error).toBeInstanceOf(Error);
      expect(error.name).toBe('ValidationError');
    }
  });

  it('should default to an empty root path with independent arrays per error', () => {
    const first = new ValidationError(Requirement.Minimum);
    const second = new ValidationError(Requirement.Minimum);

    expect(first.path).toEqual([]);
    expect(second.path).toEqual([]);
    expect(first.path).not.toBe(second.path);
    expect(first.message).toBe('below the minimum at []');
    expect(first.requirement).toBe(Requirement.Minimum);
  });

  it('should format nested and large index paths', () => {
    const path = [0, 12, 3];
    const error = new ValidationError(Requirement.Pattern, path);

    expect(error.message).toBe("doesn't match the pattern at [0, 12, 3]");
    expect(error.path).toBe(path);
    expect(new ValidationError(Requirement.Maximum, [Number.MAX_SAFE_INTEGER]).message).toContain('[9007199254740991]');
  });

  it('should describe bounds for numbers and bigints and ignore bounds for patterns', () => {
    expect(ValidationError.describeBound(Requirement.MinLength, 10)).toBe(
      'fewer bytes, items or entries than the 10 required'
    );
    expect(ValidationError.describeBound(Requirement.MaxLength, 0)).toBe(
      'more bytes, items or entries than the 0 allowed'
    );
    expect(ValidationError.describeBound(Requirement.Minimum, -5)).toBe('below the minimum of -5');
    expect(ValidationError.describeBound(Requirement.Maximum, 99n)).toBe('above the maximum of 99');
    expect(ValidationError.describeBound(Requirement.Maximum, 0n)).toBe('above the maximum of 0');
    expect(ValidationError.describeBound(Requirement.Minimum, BigInt(Number.MAX_SAFE_INTEGER) + 1n)).toBe(
      'below the minimum of 9007199254740992'
    );
    expect(ValidationError.describeBound(Requirement.Pattern, 42)).toBe("doesn't match the pattern");
    expect(ValidationError.describeBound(Requirement.Pattern, 42n)).toBe("doesn't match the pattern");
  });
});
