import { Requirement, ValidationError } from '@typeport/typedef-core';

import { hasLoneSurrogate } from '../encoding/surrogates.js';
import { JsonDecodeError, JsonLocation, JsonValidationError } from '../errors.js';
import { JsonDocument } from './document.js';
import { JsonPath } from './path.js';

const UTF8_DECODER = new TextDecoder('utf-8', { fatal: true });
const NEWEST_MINOR = 0xffff;

export interface JsonReaderOptions {
  readonly minor?: number;
  readonly validates?: boolean;
  /** Unknown object entries are otherwise skipped as fields of a newer minor. */
  readonly rejectsUnknownFields?: boolean;
}

/** Reads with `JSON.parse`: a repeated key replaces the earlier entry, and error positions are computed on failure. */
export class JsonReader {
  readonly minor: number;
  readonly validates: boolean;
  readonly rejectsUnknownFields: boolean;
  readonly #document: JsonDocument;
  readonly #value: unknown;
  readonly #path: JsonPath;
  readonly #key: boolean;

  private constructor(
    document: JsonDocument,
    value: unknown,
    path: JsonPath,
    key: boolean,
    options: Required<JsonReaderOptions>
  ) {
    this.#document = document;
    this.#value = value;
    this.#path = path;
    this.#key = key;
    this.minor = options.minor;
    this.validates = options.validates;
    this.rejectsUnknownFields = options.rejectsUnknownFields;
  }

  /** Malformed JSON fails the first read, not this call. */
  static parse(input: Uint8Array | string, options: JsonReaderOptions = {}): JsonReader {
    return JsonReader.#create(JsonReader.#readDocument(input), options);
  }

  /** Object entries with `undefined` values are absent, as with `JSON.stringify`; errors omit line and column. */
  static createFromValue(value: unknown, options: JsonReaderOptions = {}): JsonReader {
    return JsonReader.#create(JsonDocument.createFromValue(value), options);
  }

  static #create(document: JsonDocument, options: JsonReaderOptions): JsonReader {
    return new JsonReader(document, document.value, JsonPath.DOCUMENT, false, {
      minor: options.minor ?? NEWEST_MINOR,
      validates: options.validates ?? false,
      rejectsUnknownFields: options.rejectsUnknownFields ?? false
    });
  }

  isNull(): boolean {
    return this.#getValue() === null;
  }

  readNull(): null {
    if (this.#getValue() !== null) throw this.#failType('null');

    return null;
  }

  readBool(): boolean {
    const value = this.#getValue();

    if (typeof value !== 'boolean') throw this.#failType('a boolean');

    return value;
  }

  readString(): string {
    const value = this.#getValue();

    if (typeof value !== 'string') throw this.#failType('a string');

    if (hasLoneSurrogate(value)) throw this.#document.createStringError(this.#path);

    return value;
  }

  readNumber(): number {
    const value = this.#getValue();

    if (typeof value !== 'number') throw this.#failType('a number');

    return value;
  }

  readArray(): JsonReader[] {
    const value = this.#getValue();

    if (!Array.isArray(value)) throw this.#failType('an array');

    return value.map((item: unknown, index) => this.#createChild(item, index, false));
  }

  readObject(): JsonObject {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    return new JsonObject(
      this,
      Object.keys(value)
        .filter((key) => value[key] !== undefined)
        .map((key) => [this.#createChild(key, key, true), this.#createChild(value[key], key, false)])
    );
  }

  fail(failure: string): JsonDecodeError {
    return new JsonDecodeError(failure, this.getLocation());
  }

  failValidation(requirement: Requirement, bound?: number | bigint): JsonValidationError {
    return new JsonValidationError(
      new ValidationError(requirement),
      this.getLocation(),
      bound === undefined
        ? ValidationError.describeRequirement(requirement)
        : ValidationError.describeBound(requirement, bound)
    );
  }

  getLocation(): JsonLocation {
    return this.#document.locate(this.#path, this.#key);
  }

  #createChild(value: unknown, segment: string | number, key: boolean): JsonReader {
    return new JsonReader(this.#document, value, new JsonPath(this.#path, segment), key, this);
  }

  #getValue(): unknown {
    const error = this.#document.syntaxError;

    if (error !== undefined) throw error;

    return this.#value;
  }

  #failType(target: string): JsonDecodeError {
    return this.fail(`expected ${target}, not ${JsonReader.#describeKind(this.#value)}`);
  }

  static #describeKind(value: unknown): string {
    if (value === null) return 'null';

    if (value === undefined) return 'undefined';

    if (Array.isArray(value)) return 'an array';

    switch (typeof value) {
      case 'boolean':
        return 'a boolean';
      case 'number':
        return 'a number';
      case 'string':
        return 'a string';
      case 'object':
        if (JsonReader.#isObject(value)) return 'an object';

        return value.constructor === undefined ? 'an object of a class' : `a ${value.constructor.name}`;
      default:
        return `a ${typeof value}`;
    }
  }

  static #isObject(value: unknown): value is Readonly<Record<string, unknown>> {
    if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;

    const prototype: unknown = Object.getPrototypeOf(value);

    return prototype === Object.prototype || prototype === null;
  }

  static #readDocument(input: Uint8Array | string): JsonDocument {
    if (typeof input === 'string') return JsonDocument.parse(input);

    let text: string;

    try {
      text = UTF8_DECODER.decode(input);
    } catch {
      return JsonDocument.createFromError(new JsonDecodeError("the input isn't UTF-8", JsonLocation.DOCUMENT_START));
    }

    return JsonDocument.parse(text);
  }
}

export class JsonObject {
  readonly #reader: JsonReader;
  readonly #entries: readonly (readonly [JsonReader, JsonReader])[];

  constructor(reader: JsonReader, entries: readonly (readonly [JsonReader, JsonReader])[]) {
    this.#reader = reader;
    this.#entries = entries;
  }

  get size(): number {
    return this.#entries.length;
  }

  /** In `Object.keys` order: integer keys first. */
  getEntries(): readonly (readonly [JsonReader, JsonReader])[] {
    return this.#entries;
  }

  fail(failure: string): JsonDecodeError {
    return this.#reader.fail(failure);
  }
}
