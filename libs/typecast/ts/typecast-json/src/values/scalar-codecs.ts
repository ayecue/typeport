import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

export class JsonBoolCodec implements JsonValueCodec<boolean> {
  write(writer: JsonWriter, value: boolean): void {
    writer.writeBool(value);
  }

  read(reader: JsonReader): boolean {
    return reader.readBool();
  }
}

export class JsonStringCodec implements JsonValueCodec<string> {
  write(writer: JsonWriter, value: string): void {
    writer.writeString(value);
  }

  read(reader: JsonReader): string {
    return reader.readString();
  }
}

export class JsonCharCodec implements JsonValueCodec<string> {
  write(writer: JsonWriter, value: string): void {
    if ([...value].length !== 1) throw new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    writer.writeString(value);
  }

  read(reader: JsonReader): string {
    const value = reader.readString();

    if ([...value].length !== 1) throw reader.fail('expected exactly one character');

    return value;
  }
}

/** Written as a base64 string. */
export class JsonBytesCodec implements JsonValueCodec<Uint8Array> {
  write(writer: JsonWriter, value: Uint8Array): void {
    let text = '';

    for (const byte of value) text += String.fromCharCode(byte);

    writer.writeString(btoa(text));
  }

  read(reader: JsonReader): Uint8Array {
    const text = reader.readString();

    if (!BASE64.test(text) || text.length % 4 !== 0) throw reader.fail("the string isn't base64");

    return Uint8Array.from(atob(text), (character) => character.charCodeAt(0));
  }
}
