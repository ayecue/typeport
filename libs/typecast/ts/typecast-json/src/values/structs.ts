import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

export type JsonFill =
  | { readonly constant: unknown }
  | { readonly copy: string }
  | {
      readonly map: string;
      readonly values: ReadonlyArray<readonly [unknown, unknown]>;
    };

export interface JsonField {
  readonly property: string;
  readonly key?: string;
  /** Accepted only by readers. */
  readonly previousKey?: string;
  readonly codec: JsonValueCodec<unknown>;
  readonly mandatory?: boolean;
  readonly fill?: JsonFill;
  /** Writers at older minors omit the field. */
  readonly addedMinor?: number;
}

/** The flattened struct's fields are entries of the containing object and properties of its body. */
export interface JsonFlattenedField {
  readonly property: string;
  readonly flatten: () => JsonStructType<object>;
  readonly addedMinor?: number;
}

export type JsonFieldEntry = JsonField | JsonFlattenedField;

export interface JsonStructType<T> {
  readonly jsonFields: readonly JsonFieldEntry[];
  readonly jsonStruct: JsonStruct<T>;
  new (body: never): T;
}

export class JsonStruct<T> {
  readonly name: string;
  readonly #type: JsonStructType<T>;
  #fieldTable: Map<string, JsonField> | undefined;

  constructor(type: JsonStructType<T>, name: string) {
    this.#type = type;
    this.name = name;
  }

  write(writer: JsonWriter, body: object): void {
    writer.beginObject();
    this.writeFields(writer, body);
    writer.endObject();
  }

  writeFields(writer: JsonWriter, body: object): void {
    for (const field of this.#type.jsonFields) {
      if ((field.addedMinor ?? 0) > writer.minor) continue;

      const value = (body as Readonly<Record<string, unknown>>)[field.property];

      if ('flatten' in field) {
        field.flatten().jsonStruct.writeFields(writer, body);
      } else if (value !== undefined) {
        writer.writeKey(field.key ?? field.property);
        field.codec.write(writer, value);
      }
    }
  }

  read(reader: JsonReader): T {
    const object = reader.readObject();
    const fields = this.#getFieldTable();
    const body: Record<string, unknown> = Object.create(null);

    for (const [key, value] of object.getEntries()) {
      const text = key.readString();
      const field = fields.get(text);

      if (field === undefined) {
        if (reader.rejectsUnknownFields) throw key.fail(`\`${text}\` isn't a field of \`${this.name}\``);

        continue;
      }

      body[field.property] = field.codec.read(value);
    }

    for (const field of fields.values()) {
      if (Object.hasOwn(body, field.property) || field.fill === undefined) continue;

      const fill = field.fill;

      if ('constant' in fill) {
        body[field.property] = fill.constant;
      } else if ('copy' in fill) {
        body[field.property] = body[fill.copy];
      } else {
        const source = body[fill.map];
        const entry = fill.values.find(([from]) => from === source);

        if (entry !== undefined) body[field.property] = entry[1];
      }
    }

    for (const field of fields.values()) {
      if (field.mandatory === true && !Object.hasOwn(body, field.property))
        throw object.fail(`the field \`${field.key ?? field.property}\` is missing`);
    }

    return new this.#type(body as never);
  }

  #getFieldTable(): Map<string, JsonField> {
    if (this.#fieldTable !== undefined) return this.#fieldTable;

    const table = new Map<string, JsonField>();

    for (const field of this.#type.jsonFields) {
      if ('flatten' in field) {
        for (const [key, entry] of field.flatten().jsonStruct.#getFieldTable()) table.set(key, entry);
      } else {
        table.set(field.key ?? field.property, field);
        if (field.previousKey !== undefined) table.set(field.previousKey, field);
      }
    }

    this.#fieldTable = table;

    return table;
  }
}
