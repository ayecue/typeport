import { Requirement, ValidationError, type Pattern } from '@typeport/typedef-core';

const utf8Encoder = new TextEncoder();
const getByteLength = (globalThis as { Buffer?: { byteLength?(text: string): number } }).Buffer?.byteLength;

export class FieldValidation {
  static validateText(path: number[] | undefined, value: string, min: number, max: number, pattern?: Pattern): void {
    if (pattern === undefined && getByteLength !== undefined) {
      FieldValidation.validateLength(path, getByteLength(value), min, max);

      return;
    }

    const bytes = utf8Encoder.encode(value);

    FieldValidation.validateLength(path, bytes.length, min, max);
    FieldValidation.validatePattern(path, pattern, bytes, 0, bytes.length);
  }

  static enterField(path: number[] | undefined, position: number): number[] {
    const fieldPath = path ?? [];

    fieldPath.push(position);

    return fieldPath;
  }

  static advance(path: number[] | undefined): void {
    if (path === undefined) return;
    path[path.length - 1]!++;
  }

  static createError(path: number[] | undefined, requirement: Requirement): ValidationError {
    return new ValidationError(requirement, path === undefined ? [] : [...path]);
  }

  static validateLength(path: number[] | undefined, length: number, min: number, max: number): void {
    if (length < min) throw FieldValidation.createError(path, Requirement.MinLength);
    if (length > max) throw FieldValidation.createError(path, Requirement.MaxLength);
  }

  static validateRange<T extends number | bigint>(
    path: number[] | undefined,
    value: T,
    min: number | bigint,
    max: number | bigint
  ): T {
    if (!(value >= min)) throw FieldValidation.createError(path, Requirement.Minimum);
    if (value > max) throw FieldValidation.createError(path, Requirement.Maximum);

    return value;
  }

  static validatePattern(
    path: number[] | undefined,
    pattern: Pattern | undefined,
    bytes: Uint8Array,
    start: number,
    end: number
  ): void {
    if (pattern !== undefined && !pattern.matches(bytes, start, end))
      throw FieldValidation.createError(path, Requirement.Pattern);
  }
}
