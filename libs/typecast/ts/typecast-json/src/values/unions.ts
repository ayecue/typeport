import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';
import type { JsonStruct } from './structs.js';

export type JsonVariantTable<T> = Readonly<Record<string, (payload: JsonReader) => T>>;

/** Written as an object with one entry keyed by the variant: its value, its fields' object, or `{}` for a unit. */
export class JsonUnion<T> {
  readonly name: string;
  readonly #getVariants: () => JsonVariantTable<T>;
  #variants: JsonVariantTable<T> | undefined;

  constructor(name: string, getVariants: () => JsonVariantTable<T>) {
    this.name = name;
    this.#getVariants = getVariants;
  }

  writeValue<V>(writer: JsonWriter, variant: string, codec: JsonValueCodec<V>, value: V, addedMinor = 0): void {
    this.#beginVariant(writer, variant, addedMinor);
    codec.write(writer, value);
    writer.endObject();
  }

  writeFields(writer: JsonWriter, variant: string, struct: JsonStruct<unknown>, body: object, addedMinor = 0): void {
    this.#beginVariant(writer, variant, addedMinor);
    struct.write(writer, body);
    writer.endObject();
  }

  writeUnit(writer: JsonWriter, variant: string, addedMinor = 0): void {
    this.#beginVariant(writer, variant, addedMinor);
    writer.beginObject();
    writer.endObject();
    writer.endObject();
  }

  read(reader: JsonReader): T {
    const object = reader.readObject();
    const entries = object.getEntries();

    if (entries.length !== 1)
      throw object.fail('a union value is an object with exactly one entry, named after its variant');

    const [key, payload] = entries[0]!;
    const variant = key.readString();
    const variants = this.#getVariantTable();
    const read = Object.hasOwn(variants, variant) ? variants[variant] : undefined;

    if (read === undefined) throw payload.fail(`\`${variant}\` isn't a variant of \`${this.name}\``);

    return read(payload);
  }

  readUnit(payload: JsonReader, variant: string): void {
    const [entry] = payload.readObject().getEntries();

    if (entry === undefined || !payload.rejectsUnknownFields) return;

    const [key] = entry;

    throw key.fail(`\`${key.readString()}\` isn't a field of \`${this.name}.${variant}\``);
  }

  #getVariantTable(): JsonVariantTable<T> {
    this.#variants ??= this.#getVariants();

    return this.#variants;
  }

  #beginVariant(writer: JsonWriter, variant: string, addedMinor: number): void {
    if (writer.minor < addedMinor) throw new JsonEncodeError(JsonEncodeFailure.Unavailable);

    writer.beginObject();
    writer.writeKey(variant);
  }
}
