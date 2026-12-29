import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import type { JsonReader } from '../read/reader.js';
import { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';
import type { JsonStruct } from './structs.js';

export type JsonVariantTable<T> = Readonly<Record<string, (payload: JsonReader) => T>>;

/** Written as an object with one entry keyed by the variant: its value, its fields' object, or `{}` for a unit. */
export class JsonUnion<T> {
  readonly name: string;
  readonly #getVariants: () => JsonVariantTable<T>;
  #variants: JsonVariantTable<T> | undefined;
  readonly #rawKeys = new Map<string, string>();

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
    return reader.readSingleEntry(
      (variant, payload) => {
        const variants = this.#getVariantTable();
        const read = Object.hasOwn(variants, variant) ? variants[variant] : undefined;

        if (read === undefined) throw payload.fail(`\`${variant}\` isn't a variant of \`${this.name}\``);

        return read(payload);
      },
      () => reader.fail('a union value is an object with exactly one entry, named after its variant')
    );
  }

  readUnit(payload: JsonReader, variant: string): void {
    payload.visitObject((key, valueReader) => {
      if (valueReader.rejectsUnknownFields)
        throw valueReader.failKey(`\`${key}\` isn't a field of \`${this.name}.${variant}\``);
    });
  }

  #getVariantTable(): JsonVariantTable<T> {
    this.#variants ??= this.#getVariants();

    return this.#variants;
  }

  #beginVariant(writer: JsonWriter, variant: string, addedMinor: number): void {
    if (writer.minor < addedMinor) throw new JsonEncodeError(JsonEncodeFailure.Unavailable);

    let rawKey = this.#rawKeys.get(variant);

    if (rawKey === undefined) {
      rawKey = `${JsonWriter.quote(variant)}:`;
      this.#rawKeys.set(variant, rawKey);
    }

    writer.beginObject();
    writer.writeRawKey(rawKey);
  }
}
