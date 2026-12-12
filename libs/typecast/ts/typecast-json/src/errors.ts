import { ValidationError } from '@typeport/typedef-core';

/** `path` is like `programs[1].name`; `line` and `column` start at 1. */
export class JsonLocation {
  static readonly DOCUMENT_START = new JsonLocation('', 1, 1);

  constructor(
    readonly path: string,
    readonly line?: number,
    readonly column?: number
  ) {}

  describe(): string {
    if (this.line === undefined) return this.path === '' ? 'the value' : `\`${this.path}\``;

    const position = `line ${this.line}, column ${this.column}`;

    return this.path === '' ? position : `\`${this.path}\` at ${position}`;
  }
}

export enum JsonEncodeFailure {
  NonFinite,
  Unavailable,
  /** Also a char that is not one code point. */
  OutOfRange
}

const ENCODE_FAILURE_MESSAGES: Readonly<Record<JsonEncodeFailure, string>> = {
  [JsonEncodeFailure.NonFinite]: "a number is NaN or infinite, which JSON can't represent",
  [JsonEncodeFailure.Unavailable]: 'the minor written does not declare the value',
  [JsonEncodeFailure.OutOfRange]: 'a value is outside the values of its type'
};

export class JsonEncodeError extends Error {
  override readonly name = 'JsonEncodeError';

  constructor(readonly failure: JsonEncodeFailure) {
    super(`a value couldn't be encoded: ${ENCODE_FAILURE_MESSAGES[failure]}`);
  }
}

export class JsonDecodeError extends Error {
  override readonly name = 'JsonDecodeError';

  constructor(
    readonly failure: string,
    readonly location: JsonLocation
  ) {
    super(`${location.describe()}: ${failure}`);
  }
}

export class JsonValidationError extends Error {
  override readonly name = 'JsonValidationError';

  constructor(
    readonly error: ValidationError,
    readonly location: JsonLocation,
    description: string = ValidationError.describeRequirement(error.requirement)
  ) {
    super(`${location.describe()}: ${description}`);
  }
}
