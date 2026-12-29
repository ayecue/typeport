import {
  CURSOR_SAFE,
  isCursorSafe,
  KEY_SNAPSHOT_READER,
  READ_OBJECT_CURSOR,
  SNAPSHOT_READER
} from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';
import type { JsonEnumerationCodec } from './enumeration-codec.js';

export class JsonNullableCodec<T> implements JsonValueCodec<T | null> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.inner);
  }

  constructor(readonly inner: JsonValueCodec<T>) {}

  write(writer: JsonWriter, value: T | null): void {
    if (value === null) writer.writeNull();
    else this.inner.write(writer, value);
  }

  read(reader: JsonReader): T | null {
    return reader.isNull() ? null : this.inner.read(reader);
  }
}

export class JsonListCodec<T> implements JsonValueCodec<T[]> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.item);
  }

  constructor(readonly item: JsonValueCodec<T>) {}

  write(writer: JsonWriter, value: readonly T[]): void {
    writer.beginArray();

    for (let index = 0; index < value.length; index++) this.item.write(writer, value[index]!);

    writer.endArray();
  }

  read(reader: JsonReader): T[] {
    return reader.mapArrayCodec(this.item);
  }
}

interface RecordReadState<V> {
  readonly codec: JsonRecordCodec<V>;
  readonly entries: Record<string, V>;
}

function readRecordEntry<V>(state: RecordReadState<V>, rawKey: string, valueReader: JsonReader): void {
  const { key: keyCodec, value: valueCodec } = state.codec;
  const decodedKey = isCursorSafe(keyCodec)
    ? valueReader.readKeyCodec(rawKey, keyCodec)
    : keyCodec.read(valueReader[KEY_SNAPSHOT_READER](rawKey));
  const decodedValue = valueCodec.read(isCursorSafe(valueCodec) ? valueReader : valueReader[SNAPSHOT_READER]());

  if (decodedKey === '__proto__') {
    Object.defineProperty(state.entries, decodedKey, {
      value: decodedValue,
      enumerable: true,
      writable: true,
      configurable: true
    });
  } else {
    state.entries[decodedKey] = decodedValue;
  }
}

interface MapReadState<K extends number, V> {
  readonly codec: JsonMapCodec<K, V>;
  readonly entries: Map<K, V>;
}

function readMapEntry<K extends number, V>(state: MapReadState<K, V>, rawKey: string, valueReader: JsonReader): void {
  const { key: keyCodec, value: valueCodec } = state.codec;
  const decodedKey = isCursorSafe(keyCodec)
    ? valueReader.readKeyCodec(rawKey, keyCodec)
    : keyCodec.read(valueReader[KEY_SNAPSHOT_READER](rawKey));

  state.entries.set(
    decodedKey,
    valueCodec.read(isCursorSafe(valueCodec) ? valueReader : valueReader[SNAPSHOT_READER]())
  );
}

export class JsonRecordCodec<V> implements JsonValueCodec<Record<string, V>> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.key) && isCursorSafe(this.value);
  }

  constructor(
    readonly key: JsonValueCodec<string>,
    readonly value: JsonValueCodec<V>
  ) {}

  write(writer: JsonWriter, entries: Readonly<Record<string, V>>): void {
    writer.beginObject();

    for (const key in entries) {
      if (!Object.hasOwn(entries, key)) continue;
      writer.writeKey(key);
      this.value.write(writer, entries[key]!);
    }

    writer.endObject();
  }

  read(reader: JsonReader): Record<string, V> {
    const entries: Record<string, V> = {};

    reader[READ_OBJECT_CURSOR]({ codec: this, entries }, readRecordEntry);

    return entries;
  }
}

export class JsonMapCodec<K extends number, V> implements JsonValueCodec<ReadonlyMap<K, V>> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.key) && isCursorSafe(this.value);
  }

  constructor(
    readonly key: JsonEnumerationCodec<K>,
    readonly value: JsonValueCodec<V>
  ) {}

  write(writer: JsonWriter, entries: ReadonlyMap<K, V>): void {
    writer.beginObject();

    for (const [key, value] of entries) {
      writer.writeRawKey(this.key.getRawKey(key, writer.minor));
      this.value.write(writer, value);
    }

    writer.endObject();
  }

  read(reader: JsonReader): ReadonlyMap<K, V> {
    const entries = new Map<K, V>();

    reader[READ_OBJECT_CURSOR]({ codec: this, entries }, readMapEntry);

    return entries;
  }
}
