import { CURSOR_SAFE, isCursorSafe } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

export class JsonImportCodec<T> implements JsonValueCodec<T> {
  readonly #inner: JsonValueCodec<T>;
  readonly #minors: readonly number[];

  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.#inner);
  }

  constructor(inner: JsonValueCodec<T>, minors: readonly number[]) {
    this.#inner = inner;
    this.#minors = minors;
  }

  write(writer: JsonWriter, value: T): void {
    const importerMinor = writer.enterImportMinor(this.#minors);

    try {
      this.#inner.write(writer, value);
    } finally {
      writer.minor = importerMinor;
    }
  }

  read(reader: JsonReader): T {
    return this.#inner.read(reader);
  }
}
