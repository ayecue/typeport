import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';
import type { JsonEnumerationCodec } from './enumeration-codec.js';

export class JsonNullableCodec<T> implements JsonValueCodec<T | null> {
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
  constructor(readonly item: JsonValueCodec<T>) {}

  write(writer: JsonWriter, value: readonly T[]): void {
    writer.beginArray();

    for (const item of value) this.item.write(writer, item);

    writer.endArray();
  }

  read(reader: JsonReader): T[] {
    return reader.readArray().map((item) => this.item.read(item));
  }
}

export class JsonRecordCodec<V> implements JsonValueCodec<Record<string, V>> {
  constructor(
    readonly key: JsonValueCodec<string>,
    readonly value: JsonValueCodec<V>
  ) {}

  write(writer: JsonWriter, entries: Readonly<Record<string, V>>): void {
    writer.beginObject();

    for (const [key, value] of Object.entries(entries)) {
      writer.writeKey(key);
      this.value.write(writer, value);
    }

    writer.endObject();
  }

  read(reader: JsonReader): Record<string, V> {
    const entries: Record<string, V> = {};

    for (const [key, value] of reader.readObject().getEntries()) {
      Object.defineProperty(entries, this.key.read(key), {
        value: this.value.read(value),
        enumerable: true,
        writable: true,
        configurable: true
      });
    }

    return entries;
  }
}

export class JsonMapCodec<K extends number, V> implements JsonValueCodec<ReadonlyMap<K, V>> {
  constructor(
    readonly key: JsonEnumerationCodec<K>,
    readonly value: JsonValueCodec<V>
  ) {}

  write(writer: JsonWriter, entries: ReadonlyMap<K, V>): void {
    writer.beginObject();

    for (const [key, value] of entries) {
      writer.writeKey(this.key.getText(key, writer.minor));
      this.value.write(writer, value);
    }

    writer.endObject();
  }

  read(reader: JsonReader): ReadonlyMap<K, V> {
    const entries = new Map<K, V>();

    for (const [key, value] of reader.readObject().getEntries())
      entries.set(this.key.read(key), this.value.read(value));

    return entries;
  }
}
