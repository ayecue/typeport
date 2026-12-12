import { Requirement, ValidationError, type Pattern } from '@typeport/typedef-core';

export class FieldValidation {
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
