import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonClass, JsonValueCodec } from './codec.js';

export class JsonDeclarationCodec<T extends { writeJson(writer: JsonWriter): void }> implements JsonValueCodec<T> {
  readonly #getType: () => JsonClass<T>;

  constructor(getType: () => JsonClass<T>) {
    this.#getType = getType;
  }

  write(writer: JsonWriter, value: T): void {
    value.writeJson(writer);
  }

  read(reader: JsonReader): T {
    return this.#getType().readJson(reader);
  }
}
