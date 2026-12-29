import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { JsonReader, JsonValue } from '@typeport/typecast-json';

interface IntegerVector {
  readonly value: string;
  readonly binaryBytes: readonly number[];
  readonly truncatedVarint: readonly number[];
  readonly overflowJson: string;
}

const vector = (
  JSON.parse(readFileSync(resolve('tests/typecast/vectors/compatibility.json'), 'utf8')) as {
    readonly integers: IntegerVector;
  }
).integers;

describe('integer encoding', () => {
  it('should preserve an integer beyond JavaScript number precision', () => {
    const folder = process.env.TYPEPORT_EXCHANGE;
    const json = folder ? readFileSync(join(folder, 'integer.json'), 'utf8') : `"${vector.value}"`;
    const value = JsonValue.i64.read(JsonReader.parse(json));

    expect(value).toBe(BigInt(vector.value));

    const writer = new BinaryWriter();

    writer.writeI64(value);
    if (folder) writeFileSync(join(folder, 'typescript/integer.bin'), writer.getBytes());
    expect(writer.getBytes()).toEqual(Uint8Array.from(vector.binaryBytes));
  });

  it('should reject a truncated varint and an overflowing integer', () => {
    expect(() => new BinaryReader(Uint8Array.from(vector.truncatedVarint)).readI64()).toThrow(
      'unexpected end of input'
    );
    expect(() => JsonValue.i64.read(JsonReader.parse(`"${vector.overflowJson}"`))).toThrow(
      expect.objectContaining({ name: 'JsonDecodeError', failure: 'the number is out of range' })
    );
  });
});
