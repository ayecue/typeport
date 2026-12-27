import { Requirement, ValidationError } from '@typeport/typedef-core';
import { describe, expect, it } from 'vitest';

import {
  JsonDecodeError,
  JsonEncodeError,
  JsonEncodeFailure,
  JsonLocation,
  JsonValidationError
} from '../src/index.js';

describe('JsonLocation', () => {
  it('should describe root and field locations with and without line and column', () => {
    expect(new JsonLocation('').describe()).toBe('the value');
    expect(new JsonLocation('programs[1].name').describe()).toBe('`programs[1].name`');
    expect(new JsonLocation('name', undefined, 5).describe()).toBe('`name`');
    expect(new JsonLocation('', 3, 7).describe()).toBe('line 3, column 7');
    expect(new JsonLocation('items[0]', 2, 15).describe()).toBe('`items[0]` at line 2, column 15');
  });

  it('should expose document start location singleton', () => {
    const start = JsonLocation.DOCUMENT_START;

    expect(JsonLocation.DOCUMENT_START).toBe(start);
    expect(start.path).toBe('');
    expect(start.line).toBe(1);
    expect(start.column).toBe(1);
    expect(start.describe()).toBe('line 1, column 1');
  });
});

describe('JSON codec errors', () => {
  it('should number encode failures and format each encode error message', () => {
    expect(JsonEncodeFailure.NonFinite).toBe(0);
    expect(JsonEncodeFailure.Unavailable).toBe(1);
    expect(JsonEncodeFailure.OutOfRange).toBe(2);

    const nonFinite = new JsonEncodeError(JsonEncodeFailure.NonFinite);
    const unavailable = new JsonEncodeError(JsonEncodeFailure.Unavailable);
    const outOfRange = new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    expect(nonFinite.name).toBe('JsonEncodeError');
    expect(nonFinite).toBeInstanceOf(Error);
    expect(nonFinite.failure).toBe(JsonEncodeFailure.NonFinite);
    expect(nonFinite.message).toBe(
      "a value couldn't be encoded: a number is NaN or infinite, which JSON can't represent"
    );
    expect(unavailable.failure).toBe(JsonEncodeFailure.Unavailable);
    expect(unavailable.message).toBe("a value couldn't be encoded: the minor written does not declare the value");
    expect(outOfRange.failure).toBe(JsonEncodeFailure.OutOfRange);
    expect(outOfRange.message).toBe("a value couldn't be encoded: a value is outside the values of its type");
    expect(String(nonFinite)).toContain('JsonEncodeError:');
  });

  it('should format decode errors with location description and expose failure and location fields', () => {
    const location = new JsonLocation('a.b', 1, 4);
    const error = new JsonDecodeError('unexpected token', location);

    expect(error).toBeInstanceOf(Error);
    expect(error.name).toBe('JsonDecodeError');
    expect(error.failure).toBe('unexpected token');
    expect(error.location).toBe(location);
    expect(error.message).toBe('`a.b` at line 1, column 4: unexpected token');
    expect(new JsonDecodeError('bad value', new JsonLocation('x')).message).toBe('`x`: bad value');
  });

  it('should default validation error description to requirement text without inner index path', () => {
    const inner = new ValidationError(Requirement.MaxLength, [3, 1]);
    const location = new JsonLocation('aliases[3][1]', 4, 9);
    const error = new JsonValidationError(inner, location);

    expect(error).toBeInstanceOf(Error);
    expect(error.name).toBe('JsonValidationError');
    expect(error.error).toBe(inner);
    expect(error.location).toBe(location);
    expect(error.message).toBe('`aliases[3][1]` at line 4, column 9: more bytes, items or entries than allowed');
    expect(error.message).not.toContain('[3, 1]');
    expect(inner.message).toContain('at [3, 1]');
  });

  it('should accept custom bound descriptions and locations without line numbers', () => {
    const inner = new ValidationError(Requirement.Minimum, []);
    const boundError = new JsonValidationError(
      inner,
      new JsonLocation('count'),
      ValidationError.describeBound(Requirement.Minimum, 3)
    );

    expect(boundError.message).toBe('`count`: below the minimum of 3');

    const root = new JsonValidationError(inner, new JsonLocation('', 1, 1));

    expect(root.message).toBe('line 1, column 1: below the minimum');
  });
});
