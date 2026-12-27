import { isCursorSafe, READ_OBJECT_CURSOR, SNAPSHOT_READER } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import { JsonWriter } from '../write/writer.js';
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

type PreparedWriteEntry =
  | {
      readonly flatten: false;
      readonly property: string;
      readonly quotedKey: string;
      readonly codec: JsonValueCodec<unknown>;
      readonly addedMinor: number;
    }
  | {
      readonly flatten: true;
      readonly struct: () => JsonStruct<object>;
      readonly addedMinor: number;
    };

interface PreparedReadTable {
  readonly byKey: Map<string, JsonField>;
  readonly fillFields: readonly JsonField[];
  readonly mandatoryFields: readonly JsonField[];
  readonly needsNullPrototype: boolean;
}

interface StructReadState {
  readonly byKey: Map<string, JsonField>;
  readonly body: Record<string, unknown>;
  readonly name: string;
}

function readStructEntry(state: StructReadState, text: string, value: JsonReader): void {
  const field = state.byKey.get(text);

  if (field === undefined) {
    if (value.rejectsUnknownFields) throw value.failKey(`\`${text}\` isn't a field of \`${state.name}\``);

    return;
  }

  state.body[field.property] = field.codec.read(isCursorSafe(field.codec) ? value : value[SNAPSHOT_READER]());
}

export class JsonStruct<T> {
  readonly name: string;
  readonly #type: JsonStructType<T>;
  #readTable: PreparedReadTable | undefined;
  #writeEntries: readonly PreparedWriteEntry[] | undefined;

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
    const entries = this.#getWriteEntries();
    const record = body as Readonly<Record<string, unknown>>;
    const minor = writer.minor;

    for (let index = 0; index < entries.length; index++) {
      const entry = entries[index]!;

      if (entry.addedMinor > minor) continue;

      if (entry.flatten) {
        entry.struct().writeFields(writer, body);
      } else {
        const value = record[entry.property];

        if (value !== undefined) {
          writer.writeRawKey(entry.quotedKey);
          entry.codec.write(writer, value);
        }
      }
    }
  }

  read(reader: JsonReader): T {
    const { byKey, fillFields, mandatoryFields, needsNullPrototype } = this.#getReadTable();
    const body: Record<string, unknown> = needsNullPrototype ? Object.create(null) : {};

    reader[READ_OBJECT_CURSOR]({ byKey, body, name: this.name }, readStructEntry);

    for (let index = 0; index < fillFields.length; index++) {
      const field = fillFields[index]!;

      if (Object.hasOwn(body, field.property)) continue;

      const fill = field.fill!;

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

    for (let index = 0; index < mandatoryFields.length; index++) {
      const field = mandatoryFields[index]!;

      if (!Object.hasOwn(body, field.property))
        throw reader.fail(`the field \`${field.key ?? field.property}\` is missing`);
    }

    return new this.#type(body as never);
  }

  #getWriteEntries(): readonly PreparedWriteEntry[] {
    if (this.#writeEntries !== undefined) return this.#writeEntries;

    const entries: PreparedWriteEntry[] = [];

    for (const field of this.#type.jsonFields) {
      const addedMinor = field.addedMinor ?? 0;

      if ('flatten' in field) {
        entries.push({
          flatten: true,
          struct: () => field.flatten().jsonStruct,
          addedMinor
        });
      } else {
        entries.push({
          flatten: false,
          property: field.property,
          quotedKey: `${JsonWriter.quote(field.key ?? field.property)}:`,
          codec: field.codec,
          addedMinor
        });
      }
    }

    this.#writeEntries = entries;

    return entries;
  }

  #getReadTable(): PreparedReadTable {
    if (this.#readTable !== undefined) return this.#readTable;

    const byKey = new Map<string, JsonField>();
    const fillFields: JsonField[] = [];
    const mandatoryFields: JsonField[] = [];
    const seen = new Set<JsonField>();
    let needsNullPrototype = false;

    const register = (field: JsonField): void => {
      if (seen.has(field)) return;
      seen.add(field);
      if (field.property in Object.prototype) needsNullPrototype = true;
      if (field.fill !== undefined) fillFields.push(field);
      if (field.mandatory !== true) return;

      mandatoryFields.push(field);
    };

    for (const field of this.#type.jsonFields) {
      if ('flatten' in field) {
        for (const [key, entry] of field.flatten().jsonStruct.#getReadTable().byKey) {
          byKey.set(key, entry);
          register(entry);
        }
      } else {
        byKey.set(field.key ?? field.property, field);
        if (field.previousKey !== undefined) byKey.set(field.previousKey, field);
        register(field);
      }
    }

    this.#readTable = { byKey, fillFields, mandatoryFields, needsNullPrototype };

    return this.#readTable;
  }
}
