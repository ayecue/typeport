import { JsonDecodeError, JsonLocation } from '../errors.js';
import { JsonKind, type JsonEntry, type JsonNode } from './node.js';

const MAX_DEPTH = 256;
const CONTROL_LIMIT = 0x20;
const HIGH_SURROGATE_RANGE = [0xd800, 0xdc00] as const;
const LOW_SURROGATE_RANGE = [0xdc00, 0xe000] as const;
const ESCAPES: Readonly<Record<string, string>> = {
  '"': '"',
  '\\': '\\',
  '/': '/',
  b: '\b',
  f: '\f',
  n: '\n',
  r: '\r',
  t: '\t'
};

export class JsonParser {
  readonly #text: string;
  #index = 0;
  #line = 1;
  /** `[index, column]` of the last position computed on the current line. */
  #columnCache: [number, number] = [0, 1];
  #depth = 0;

  private constructor(text: string) {
    this.#text = text;
  }

  static parse(text: string): JsonNode {
    const parser = new JsonParser(text);

    parser.#skipWhitespace();

    const node = parser.#parseValue();

    parser.#skipWhitespace();
    if (parser.#index < text.length) throw parser.#fail('the document continues after its value');

    return node;
  }

  #parseValue(): JsonNode {
    const [line, column] = this.#locate();
    const character = this.#text[this.#index];

    switch (character) {
      case '{':
        return { line, column, kind: JsonKind.Object, entries: this.#parseObject() };
      case '[':
        return { line, column, kind: JsonKind.Array, items: this.#parseArray() };
      case '"':
        return { line, column, kind: JsonKind.String, value: this.#parseString() };
      case 't':
        this.#parseKeyword('true');

        return { line, column, kind: JsonKind.Bool, value: true };
      case 'f':
        this.#parseKeyword('false');

        return { line, column, kind: JsonKind.Bool, value: false };
      case 'n':
        this.#parseKeyword('null');

        return { line, column, kind: JsonKind.Null };
      case undefined:
        throw this.#fail('the input ends before a value');
      default:
        if (character === '-' || (character >= '0' && character <= '9'))
          return { line, column, kind: JsonKind.Number, text: this.#parseNumber() };

        throw this.#fail('expected a value');
    }
  }

  #parseObject(): JsonEntry[] {
    this.#enter();
    this.#index++;
    this.#skipWhitespace();

    const entries: JsonEntry[] = [];

    if (this.#text[this.#index] === '}') return this.#exit('}', entries);

    for (;;) {
      if (this.#text[this.#index] !== '"') throw this.#fail('expected a key');

      const [line, column] = this.#locate();
      const key = { line, column, kind: JsonKind.String, value: this.#parseString() } as const;

      this.#skipWhitespace();
      if (this.#text[this.#index] !== ':') throw this.#fail('expected `:` after a key');
      this.#index++;
      this.#skipWhitespace();
      entries.push({ key, value: this.#parseValue() });
      this.#skipWhitespace();

      const nextCharacter = this.#text[this.#index];

      if (nextCharacter === '}') return this.#exit('}', entries);
      if (nextCharacter !== ',') throw this.#fail('expected `,` or `}`');
      this.#index++;
      this.#skipWhitespace();
    }
  }

  #parseArray(): JsonNode[] {
    this.#enter();
    this.#index++;
    this.#skipWhitespace();

    const items: JsonNode[] = [];

    if (this.#text[this.#index] === ']') return this.#exit(']', items);

    for (;;) {
      items.push(this.#parseValue());
      this.#skipWhitespace();

      const nextCharacter = this.#text[this.#index];

      if (nextCharacter === ']') return this.#exit(']', items);
      if (nextCharacter !== ',') throw this.#fail('expected `,` or `]`');
      this.#index++;
      this.#skipWhitespace();
    }
  }

  #parseString(): string {
    this.#index++;

    let value = '';
    let start = this.#index;

    for (;;) {
      const code = this.#text.charCodeAt(this.#index);

      if (Number.isNaN(code)) throw this.#fail('an unterminated string');
      if (code === 0x22) {
        value += this.#text.slice(start, this.#index);
        this.#index++;

        return value;
      }

      if (code < CONTROL_LIMIT) throw this.#fail('a string contains an unescaped control character');
      if (code === 0x5c) {
        value += this.#text.slice(start, this.#index);
        this.#index++;
        value += this.#parseEscape();
        start = this.#index;
      } else {
        this.#index++;
      }
    }
  }

  #parseEscape(): string {
    const escape = this.#text[this.#index];

    if (escape === 'u') {
      this.#index++;

      return this.#parseUnicodeEscape();
    }

    const character = escape === undefined ? undefined : ESCAPES[escape];

    if (character === undefined) throw this.#fail('an invalid escape');
    this.#index++;

    return character;
  }

  #parseUnicodeEscape(): string {
    const high = this.#parseHex();

    if (high >= HIGH_SURROGATE_RANGE[0] && high < HIGH_SURROGATE_RANGE[1]) {
      if (!this.#text.startsWith('\\u', this.#index)) throw this.#fail('an unpaired surrogate');
      this.#index += 2;

      const low = this.#parseHex();

      if (low < LOW_SURROGATE_RANGE[0] || low >= LOW_SURROGATE_RANGE[1]) throw this.#fail('an unpaired surrogate');

      return String.fromCharCode(high, low);
    }

    if (high >= LOW_SURROGATE_RANGE[0] && high < LOW_SURROGATE_RANGE[1]) throw this.#fail('an unpaired surrogate');

    return String.fromCharCode(high);
  }

  #parseHex(): number {
    const digits = this.#text.slice(this.#index, this.#index + 4);

    if (!/^[0-9a-fA-F]{4}$/.test(digits)) throw this.#fail('expected four hex digits');
    this.#index += 4;

    return Number.parseInt(digits, 16);
  }

  #parseNumber(): string {
    const start = this.#index;

    if (this.#text[this.#index] === '-') this.#index++;
    if (this.#text[this.#index] === '0') this.#index++;
    else if (this.#isDigit()) this.#skipDigits();
    else throw this.#fail('expected a digit');

    if (this.#text[this.#index] === '.') {
      this.#index++;
      this.#requireDigits();
    }

    if (this.#text[this.#index] === 'e' || this.#text[this.#index] === 'E') {
      this.#index++;
      if (this.#text[this.#index] === '+' || this.#text[this.#index] === '-') this.#index++;
      this.#requireDigits();
    }

    return this.#text.slice(start, this.#index);
  }

  #requireDigits(): void {
    if (!this.#isDigit()) throw this.#fail('expected a digit');
    this.#skipDigits();
  }

  #skipDigits(): void {
    while (this.#isDigit()) this.#index++;
  }

  #isDigit(): boolean {
    const character = this.#text[this.#index];

    return character !== undefined && character >= '0' && character <= '9';
  }

  #parseKeyword(keyword: string): void {
    if (!this.#text.startsWith(keyword, this.#index)) throw this.#fail('expected a value');
    this.#index += keyword.length;
  }

  #enter(): void {
    if (this.#depth === MAX_DEPTH) throw this.#fail(`value nesting exceeds ${MAX_DEPTH} levels`);
    this.#depth++;
  }

  #exit<T>(endDelimiter: string, value: T): T {
    this.#index += endDelimiter.length;
    this.#depth--;

    return value;
  }

  #skipWhitespace(): void {
    for (;;) {
      const character = this.#text[this.#index];

      if (character === ' ' || character === '\t' || character === '\r') {
        this.#index++;
      } else if (character === '\n') {
        this.#index++;
        this.#line++;
        this.#columnCache = [this.#index, 1];
      } else {
        return;
      }
    }
  }

  /** Both 1-based; the column counts characters. */
  #locate(): [number, number] {
    const [index, column] = this.#columnCache;
    const current = column + JsonParser.#countCharacters(this.#text.slice(index, this.#index));

    this.#columnCache = [this.#index, current];

    return [this.#line, current];
  }

  #fail(failure: string): JsonDecodeError {
    const [index, column] = this.#columnCache;
    const end = Math.max(index, Math.min(this.#index, this.#text.length));

    return new JsonDecodeError(
      failure,
      new JsonLocation('', this.#line, column + JsonParser.#countCharacters(this.#text.slice(index, end)))
    );
  }

  static #countCharacters(text: string): number {
    let count = 0;

    for (const _ of text) count++;

    return count;
  }
}
