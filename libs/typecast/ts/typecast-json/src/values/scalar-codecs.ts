import { decodeBase64, encodeBase64 } from '../encoding/base64.js';
import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import { CURSOR_SAFE } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

export class JsonBoolCodec implements JsonValueCodec<boolean> {
  readonly [CURSOR_SAFE] = true;
  write(writer: JsonWriter, value: boolean): void {
    writer.writeBool(value);
  }

  read(reader: JsonReader): boolean {
    return reader.readBool();
  }
}

export class JsonStringCodec implements JsonValueCodec<string> {
  readonly [CURSOR_SAFE] = true;
  write(writer: JsonWriter, value: string): void {
    writer.writeString(value);
  }

  read(reader: JsonReader): string {
    return reader.readString();
  }
}

export class JsonCharCodec implements JsonValueCodec<string> {
  readonly [CURSOR_SAFE] = true;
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
  readonly [CURSOR_SAFE] = true;
  write(writer: JsonWriter, value: Uint8Array): void {
    writer.writeString(encodeBase64(value));
  }

  read(reader: JsonReader): Uint8Array {
    const bytes = decodeBase64(reader.readString());

    if (bytes === undefined) throw reader.fail("the string isn't base64");

    return bytes;
  }
}
