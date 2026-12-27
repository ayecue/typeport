import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { JsonReader, JsonValue } from '@typeport/typecast-json';

describe('integer encoding', () => {
  it('should preserve an integer beyond JavaScript number precision', () => {
    const folder = process.env.TYPEPORT_EXCHANGE;
    const json = folder ? readFileSync(join(folder, 'integer.json'), 'utf8') : '"-9007199254740993"';
    const value = JsonValue.i64.read(JsonReader.parse(json));

    expect(value).toBe(-9_007_199_254_740_993n);

    const writer = new BinaryWriter();

    writer.writeI64(value);
    if (folder) writeFileSync(join(folder, 'typescript/integer.bin'), writer.getBytes());
    expect(writer.getBytes()).toEqual(Uint8Array.of(0x81, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x20));
  });

  it('should reject a truncated varint and an overflowing integer', () => {
    expect(() => new BinaryReader(Uint8Array.of(0x81, 0x80)).readI64()).toThrow('unexpected end of input');
    expect(() => JsonValue.i64.read(JsonReader.parse('"9223372036854775808"'))).toThrow(
      expect.objectContaining({ name: 'JsonDecodeError', failure: 'the number is out of range' })
    );
  });
});
