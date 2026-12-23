import { hasLoneSurrogate } from '../encoding/surrogates.js';
import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import { ImportMinorMapping } from '@typeport/typecast-core';

const UTF8_ENCODER = new TextEncoder();
const NEWEST_MINOR = 0xffff;
/** Subnormal 32-bit floats, below this, are less precise than six decimal digits. */
const MIN_NORMAL_F32 = 2 ** -126;

/** Writes no whitespace and no raw newline. */
export class JsonWriter {
  minor = NEWEST_MINOR;
  #text = '';
  /** Per open container: whether the next element needs a comma. */
  readonly #commas: boolean[] = [];
  #hasKey = false;

  enterImportMinor(minors: readonly number[]): number {
    const importerMinor = this.minor;

    this.minor = ImportMinorMapping.resolve(minors, importerMinor);

    return importerMinor;
  }

  beginObject(): void {
    this.#beginValue();
    this.#text += '{';
    this.#commas.push(false);
  }

  endObject(): void {
    this.#commas.pop();
    this.#text += '}';
  }

  beginArray(): void {
    this.#beginValue();
    this.#text += '[';
    this.#commas.push(false);
  }

  endArray(): void {
    this.#commas.pop();
    this.#text += ']';
  }

  writeKey(key: string): void {
    const text = JsonWriter.#quote(key);

    this.#beginValue();
    this.#text += `${text}:`;
    this.#hasKey = true;
  }

  writeNull(): void {
    this.#writeToken('null');
  }

  writeBool(value: boolean): void {
    this.#writeToken(value ? 'true' : 'false');
  }

  writeString(value: string): void {
    this.#writeToken(JsonWriter.#quote(value));
  }

  static #quote(value: string): string {
    if (hasLoneSurrogate(value)) throw new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    return JSON.stringify(value);
  }

  writeNumber(value: number): void {
    if (!Number.isFinite(value)) throw new JsonEncodeError(JsonEncodeFailure.NonFinite);
    this.#writeToken(JsonWriter.#formatNumber(value));
  }

  /** Writes `-0` with its sign, as the Rust and C# writers do. */
  static #formatNumber(value: number): string {
    return Object.is(value, -0) ? '-0' : String(value);
  }

  /** The shortest text that parses back to the same 32-bit float. */
  writeF32(input: number): void {
    const value = Math.fround(input);

    if (!Number.isFinite(value)) throw new JsonEncodeError(JsonEncodeFailure.NonFinite);

    if (Object.is(value, -0)) return this.#writeToken('-0');

    let precision = 1;

    if (Math.abs(value) >= MIN_NORMAL_F32) {
      // At most one number of six digits rounds to a normal float, so any shorter text is the same number.
      const number = Number(value.toPrecision(6));

      if (Math.fround(number) === value) return this.#writeToken(String(number));
      precision = 7;
    }

    for (; precision <= 9; precision++) {
      const number = Number(value.toPrecision(precision));

      if (Math.fround(number) === value) return this.#writeToken(String(number));
    }

    this.#writeToken(String(value));
  }

  getText(): string {
    return this.#text;
  }

  toBytes(): Uint8Array {
    return UTF8_ENCODER.encode(this.#text);
  }

  clear(): void {
    this.#text = '';
    this.#commas.length = 0;
    this.#hasKey = false;
  }

  #writeToken(token: string): void {
    this.#beginValue();
    this.#text += token;
  }

  #beginValue(): void {
    if (this.#hasKey) {
      this.#hasKey = false;

      return;
    }

    const lastIndex = this.#commas.length - 1;

    if (lastIndex < 0) return;
    if (this.#commas[lastIndex]) this.#text += ',';
    this.#commas[lastIndex] = true;
  }
}
