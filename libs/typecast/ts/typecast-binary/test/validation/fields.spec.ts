import { Requirement, ValidationError, type Pattern } from '@typeport/typedef-core';
import { describe, expect, it, vi } from 'vitest';

import { FieldValidation } from '../../src/values/validation.js';

describe('FieldValidation', () => {
  it('should create or extend paths in place on enter field and advance last index', () => {
    const path = FieldValidation.enterField(undefined, 0);

    expect(path).toEqual([0]);
    expect(FieldValidation.enterField(undefined, 3)).toEqual([3]);
    expect(FieldValidation.enterField(undefined, 3)).not.toBe(path);

    const result = FieldValidation.enterField(path, 2);

    expect(result).toBe(path);
    expect(path).toEqual([0, 2]);

    FieldValidation.advance(path);
    expect(path).toEqual([0, 3]);

    FieldValidation.advance(path);
    expect(path).toEqual([0, 4]);

    expect(() => FieldValidation.advance(undefined)).not.toThrow();
  });

  it('should snapshot paths when creating errors so later traversal does not change them', () => {
    const path = [2, 0];
    const error = FieldValidation.createError(path, Requirement.Maximum);

    expect(error).toBeInstanceOf(ValidationError);
    expect(error.path).toEqual([2, 0]);
    expect(error.path).not.toBe(path);

    FieldValidation.advance(path);
    FieldValidation.enterField(path, 5);

    expect(path).toEqual([2, 1, 5]);
    expect(error.path).toEqual([2, 0]);

    const rootError = FieldValidation.createError(undefined, Requirement.Minimum);

    expect(rootError.path).toEqual([]);
    expect(rootError.requirement).toBe(Requirement.Minimum);
  });

  it('should enforce length bounds at exact min and max and allow equal limits', () => {
    expect(() => FieldValidation.validateLength([1], 3, 3, 6)).not.toThrow();
    expect(() => FieldValidation.validateLength([1], 6, 3, 6)).not.toThrow();
    expect(() => FieldValidation.validateLength(undefined, 0, 0, 0)).not.toThrow();

    expect(() => FieldValidation.validateLength([2], 2, 3, 6)).toThrowError(ValidationError);
    expect(() => FieldValidation.validateLength([2], 7, 3, 6)).toThrowError(ValidationError);

    const path = [2, 4];

    try {
      FieldValidation.validateLength(path, 2, 3, 6);
      expect.fail('expected a minimum length error');
    } catch (error) {
      expect(error).toBeInstanceOf(ValidationError);
      expect((error as ValidationError).requirement).toBe(Requirement.MinLength);
      expect((error as ValidationError).path).toEqual([2, 4]);
      expect((error as ValidationError).path).not.toBe(path);
    }

    try {
      FieldValidation.validateLength([2, 4], 7, 3, 6);
      expect.fail('expected a maximum length error');
    } catch (error) {
      expect((error as ValidationError).requirement).toBe(Requirement.MaxLength);
      expect((error as ValidationError).path).toEqual([2, 4]);
    }
  });

  it('should validate ranges inclusively and return values for numbers and bigints', () => {
    expect(FieldValidation.validateRange(undefined, 5, 5, 10)).toBe(5);
    expect(FieldValidation.validateRange(undefined, 10, 5, 10)).toBe(10);
    expect(FieldValidation.validateRange(undefined, 5n, 5n, 10n)).toBe(5n);
    expect(FieldValidation.validateRange(undefined, 5n, 5, 10)).toBe(5n);
    expect(FieldValidation.validateRange(undefined, -5, -5, 0)).toBe(-5);

    expect(() => FieldValidation.validateRange([3], 4, 5, 10)).toThrowError(ValidationError);
    expect(() => FieldValidation.validateRange([3], 11, 5, 10)).toThrowError(ValidationError);

    for (const [value, expected] of [
      [4, Requirement.Minimum],
      [11, Requirement.Maximum],
      [Number.NaN, Requirement.Minimum]
    ] as const) {
      try {
        FieldValidation.validateRange([3, 1], value, 5, 10);
        expect.fail('expected a range validation error');
      } catch (error) {
        expect(error).toBeInstanceOf(ValidationError);
        expect((error as ValidationError).requirement).toBe(expected);
        expect((error as ValidationError).path).toEqual([3, 1]);
      }
    }

    try {
      FieldValidation.validateRange<bigint>(undefined, 4n, 5n, 10n);
      expect.fail('expected a bigint minimum error');
    } catch (error) {
      expect((error as ValidationError).requirement).toBe(Requirement.Minimum);
    }

    expect(() => FieldValidation.validateRange<bigint>(undefined, 11n, 5n, 10n)).toThrowError(ValidationError);
  });

  it('should measure text limits in UTF-8 bytes rather than UTF-16 code units', () => {
    expect('é').toHaveLength(1);
    expect('😀').toHaveLength(2);

    expect(() => FieldValidation.validateText(undefined, 'é', 2, 2)).not.toThrow();
    expect(() => FieldValidation.validateText(undefined, 'é', 1, 1)).toThrowError(ValidationError);
    expect(() => FieldValidation.validateText(undefined, '😀', 4, 4)).not.toThrow();
    expect(() => FieldValidation.validateText(undefined, '😀', 1, 3)).toThrowError(ValidationError);
    expect(() => FieldValidation.validateText(undefined, '😀', 5, 8)).toThrowError(ValidationError);
    expect(() => FieldValidation.validateText(undefined, '', 0, 0)).not.toThrow();

    try {
      FieldValidation.validateText([0], '😀', 1, 3);
      expect.fail('expected a max length error for UTF-8 byte length');
    } catch (error) {
      expect((error as ValidationError).requirement).toBe(Requirement.MaxLength);
      expect((error as ValidationError).path).toEqual([0]);
    }
  });

  it('should check pattern on full UTF-8 bytes after length succeeds and skip pattern on bad length', () => {
    const encoder = new TextEncoder();
    const matching = { matches: vi.fn(() => true) } as unknown as Pattern;
    const failing = { matches: vi.fn(() => false) } as unknown as Pattern;
    const path = [1];

    FieldValidation.validateText(path, 'aé', 1, 10, matching);
    expect(matching.matches).toHaveBeenCalledTimes(1);
    expect(matching.matches).toHaveBeenCalledWith(expect.any(Uint8Array), 0, encoder.encode('aé').byteLength);

    try {
      FieldValidation.validateText(path, 'aé', 1, 10, failing);
      expect.fail('expected a pattern validation error');
    } catch (error) {
      expect(error).toBeInstanceOf(ValidationError);
      expect((error as ValidationError).requirement).toBe(Requirement.Pattern);
      expect((error as ValidationError).path).toEqual([1]);
      expect((error as ValidationError).path).not.toBe(path);
    }

    const pattern = { matches: vi.fn(() => true) } as unknown as Pattern;

    expect(() => FieldValidation.validateText(path, 'abcd', 1, 2, pattern)).toThrowError(ValidationError);
    expect(pattern.matches).not.toHaveBeenCalled();
  });

  it('should forward exact byte slice bounds in validate pattern and ignore missing patterns', () => {
    const pattern = { matches: vi.fn(() => true) } as unknown as Pattern;
    const failing = { matches: vi.fn(() => false) } as unknown as Pattern;
    const bytes = Uint8Array.of(1, 2, 3, 4);

    FieldValidation.validatePattern([0], pattern, bytes, 1, 3);
    expect(pattern.matches).toHaveBeenCalledWith(bytes, 1, 3);

    expect(() => FieldValidation.validatePattern([0], undefined, bytes, 0, 4)).not.toThrow();
    expect(() => FieldValidation.validatePattern(undefined, failing, bytes, 2, 2)).toThrowError(ValidationError);
    expect(failing.matches).toHaveBeenCalledWith(bytes, 2, 2);
  });
});
