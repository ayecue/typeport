import { Requirement, ValidationError } from '@typeport/typedef-core';

import { hasLoneSurrogate } from '../encoding/surrogates.js';
import { JsonDecodeError, JsonLocation, JsonValidationError } from '../errors.js';
import { isCursorSafe, KEY_SNAPSHOT_READER, READ_OBJECT_CURSOR, SNAPSHOT_READER } from './internal.js';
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
  readonly #segments: (string | number)[];
  readonly #mayHaveLoneSurrogate: boolean;
  readonly #isCursor: boolean;
  #value: unknown;
  #key: boolean;

  private constructor(
    document: JsonDocument,
    value: unknown,
    segments: (string | number)[],
    key: boolean,
    options: Required<JsonReaderOptions>,
    isCursor = false
  ) {
    this.#document = document;
    this.#value = value;
    this.#segments = segments;
    this.#mayHaveLoneSurrogate = document.mayHaveLoneSurrogate;
    this.#isCursor = isCursor;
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
    return new JsonReader(document, document.value, [], false, {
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

    if (this.#mayHaveLoneSurrogate && hasLoneSurrogate(value))
      throw this.#document.createStringError(JsonPath.fromSegments(this.#segments));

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

  mapArray<T>(readItem: (reader: JsonReader) => T): T[] {
    const value = this.#getValue();

    if (!Array.isArray(value)) throw this.#failType('an array');

    const length = value.length;
    const result = new Array<T>(length);

    for (let index = 0; index < length; index++)
      result[index] = readItem(this.#createChild(value[index], index, false));

    return result;
  }

  readObject(): JsonObject {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    return new JsonObject(
      this.#isCursor ? this.#snapshot() : this,
      Object.keys(value)
        .filter((key) => value[key] !== undefined)
        .map((key) => [this.#createChild(key, key, true), this.#createChild(value[key], key, false)])
    );
  }

  visitObject(visit: (key: string, valueReader: JsonReader) => void): void {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    const checkSurrogates = this.#mayHaveLoneSurrogate;

    for (const key in value) {
      if (!Object.hasOwn(value, key)) continue;

      const entryValue = value[key];

      if (entryValue === undefined) continue;
      if (checkSurrogates && hasLoneSurrogate(key))
        throw this.#document.createStringError(JsonPath.fromSegments([...this.#segments, key]));

      visit(key, this.#createChild(entryValue, key, false));
    }
  }

  /** Direct entry loop for struct/map/record codecs; external callers receive independent child readers. */
  readObjectFor<T>(state: T, onEntry: (state: T, key: string, valueReader: JsonReader) => void): void {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    const checkSurrogates = this.#mayHaveLoneSurrogate;

    for (const key in value) {
      if (!Object.hasOwn(value, key)) continue;

      const entryValue = value[key];

      if (entryValue === undefined) continue;
      if (checkSurrogates && hasLoneSurrogate(key))
        throw this.#document.createStringError(JsonPath.fromSegments([...this.#segments, key]));

      onEntry(state, key, this.#createChild(entryValue, key, false));
    }
  }

  /** Internal cursor-reusing entry loop for built-in codecs; never mutates an external reader. */
  [READ_OBJECT_CURSOR]<T>(state: T, onEntry: (state: T, key: string, valueReader: JsonReader) => void): void {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    const cursor = this.#isCursor ? this : this.#createCursor();
    const savedValue = cursor.#value;
    const savedKey = cursor.#key;
    const segments = cursor.#segments;
    const depth = segments.length;
    const checkSurrogates = cursor.#mayHaveLoneSurrogate;

    segments.push('');
    try {
      for (const key in value) {
        if (!Object.hasOwn(value, key)) continue;

        const entryValue = value[key];

        if (entryValue === undefined) continue;
        segments[depth] = key;
        if (checkSurrogates && hasLoneSurrogate(key)) {
          cursor.#key = true;
          throw cursor.#document.createStringError(JsonPath.fromSegments(segments));
        }

        cursor.#value = entryValue;
        cursor.#key = false;
        onEntry(state, key, cursor);
      }
    } finally {
      segments.length = depth;
      cursor.#value = savedValue;
      cursor.#key = savedKey;
    }
  }

  [SNAPSHOT_READER](): JsonReader {
    return this.#isCursor ? this.#snapshot() : this;
  }

  [KEY_SNAPSHOT_READER](key: string): JsonReader {
    return new JsonReader(this.#document, key, [...this.#segments], true, this, false);
  }

  readKeyCodec<T>(key: string, codec: { read(reader: JsonReader): T }): T {
    if (!isCursorSafe(codec)) return codec.read(this[KEY_SNAPSHOT_READER](key));

    const cursor = this.#isCursor ? this : this.#createCursor();
    const savedValue = cursor.#value;
    const savedKey = cursor.#key;

    cursor.#value = key;
    cursor.#key = true;
    try {
      return codec.read(cursor);
    } finally {
      cursor.#value = savedValue;
      cursor.#key = savedKey;
    }
  }

  mapArrayCodec<T>(codec: { read(reader: JsonReader): T }): T[] {
    const value = this.#getValue();

    if (!Array.isArray(value)) throw this.#failType('an array');

    const length = value.length;
    const result = new Array<T>(length);

    if (!isCursorSafe(codec)) {
      for (let index = 0; index < length; index++)
        result[index] = codec.read(this.#createChild(value[index], index, false));

      return result;
    }

    const cursor = this.#isCursor ? this : this.#createCursor();
    const savedValue = cursor.#value;
    const savedKey = cursor.#key;
    const segments = cursor.#segments;
    const depth = segments.length;

    segments.push(0);
    cursor.#key = false;
    try {
      for (let index = 0; index < length; index++) {
        segments[depth] = index;
        cursor.#value = value[index];
        result[index] = codec.read(cursor);
      }
    } finally {
      segments.length = depth;
      cursor.#value = savedValue;
      cursor.#key = savedKey;
    }

    return result;
  }

  readSingleEntry<T>(read: (key: string, valueReader: JsonReader) => T, onWrongCount: () => JsonDecodeError): T {
    const value = this.#getValue();

    if (!JsonReader.#isObject(value)) throw this.#failType('an object');

    let found = false;
    let entryKey = '';
    let entryValue: unknown;

    for (const key in value) {
      if (!Object.hasOwn(value, key)) continue;

      const candidate = value[key];

      if (candidate === undefined) continue;
      if (found) throw onWrongCount();
      found = true;
      entryKey = key;
      entryValue = candidate;
    }

    if (!found) throw onWrongCount();

    if (this.#mayHaveLoneSurrogate && hasLoneSurrogate(entryKey))
      throw this.#document.createStringError(JsonPath.fromSegments([...this.#segments, entryKey]));

    return read(entryKey, this.#createChild(entryValue, entryKey, false));
  }

  readKeyWith<T>(key: string, read: (reader: JsonReader) => T): T {
    return read(this[KEY_SNAPSHOT_READER](key));
  }

  fail(failure: string): JsonDecodeError {
    return new JsonDecodeError(failure, this.getLocation());
  }

  failKey(failure: string): JsonDecodeError {
    return new JsonDecodeError(failure, this.#document.locate(JsonPath.fromSegments(this.#segments), true));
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
    return this.#document.locate(JsonPath.fromSegments(this.#segments), this.#key);
  }

  #snapshot(): JsonReader {
    return new JsonReader(this.#document, this.#value, [...this.#segments], this.#key, this, false);
  }

  #createCursor(): JsonReader {
    return new JsonReader(this.#document, this.#value, [...this.#segments], this.#key, this, true);
  }

  #createChild(value: unknown, segment: string | number, key: boolean): JsonReader {
    return new JsonReader(this.#document, value, [...this.#segments, segment], key, this, false);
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

    return JsonDocument.parse(text, true);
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
