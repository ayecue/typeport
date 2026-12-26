import { describe, expect, it } from 'vitest';

import { Requirement, ValidationError } from '@typeport/typedef-core';

import { BinaryReader, BinaryWriter, LengthEnvelope } from '../../src/index.js';

describe('BinaryWriter', () => {
  it('bounds string encoding by the encoded length', () => {
    for (const text of ['a', '漢', '🙂', 'a漢🙂'.repeat(256), 'a'.repeat(4096)]) {
      for (const encoding of ['writeString', 'writeUtf16Le'] as const) {
        const encode = (writer: BinaryWriter) => writer[encoding](text);
        const writer = new BinaryWriter();

        encode(writer);
        expect(BinaryWriter.encodeBounded(writer.size, encode)).toEqual(writer.getBytes());
        expect(BinaryWriter.encodeBounded(writer.size - 1, encode)).toBeUndefined();
        expect(BinaryWriter.encodeBounded(0, encode)).toBeUndefined();
      }
    }

    expect(() => BinaryWriter.encodeBounded(8, (writer) => writer.writeString('\ud800'))).toThrow(TypeError);
  });

  it('copies only the written prefix into an independent buffer of the requested size', () => {
    for (const size of [0, 3, 128]) {
      const prefix = new BinaryWriter();
      const bytes = new Uint8Array(size).fill(7);

      prefix.writeRaw(bytes);

      const writer = BinaryWriter.fromPrefix(prefix, 2);

      prefix.reset();
      prefix.writeByte(9);
      writer.writeRaw(Uint8Array.of(128, 1));

      const result = writer.getBytes();

      expect(result.buffer.byteLength).toBe(size + 2);
      expect([...result]).toEqual([...bytes, 128, 1]);
    }
  });

  it('places UTF-8 after the actual length header at varuint boundaries', () => {
    for (const length of [1, 42, 43, 63, 64, 127, 128, 8191, 8192, 16383, 16384]) {
      for (const unit of ['a', 'é', '漢', '😀']) {
        const writer = new BinaryWriter(0);
        const text = unit.repeat(length);

        writer.writeByte(7);
        writer.writeString(text);
        writer.writeByte(9);

        const reader = new BinaryReader(writer.getBytes());

        expect([reader.readByte(), reader.readString(), reader.readByte()]).toEqual([7, text, 9]);
        reader.verifyEnd();
      }
    }

    expect(() => new BinaryWriter().writeString('a'.repeat(100) + '\ud800')).toThrow(TypeError);
  });

  it('should write what the reader reads', () => {
    const writer = new BinaryWriter();

    writer.writeVaruint(16_384);
    writer.writeString('test');

    const reader = new BinaryReader(writer.getBytes());

    expect([reader.readVaruint(), reader.readString()]).toEqual([16_384, 'test']);
    reader.verifyEnd();
  });

  it('should report the requirement a string read violates', () => {
    const writer = new BinaryWriter();

    writer.writeString('long');

    const reader = new BinaryReader(writer.getBytes());

    reader.validates = true;

    const read = (): string => reader.readValidatedString(0, 2);

    expect(read).toThrow(new ValidationError(Requirement.MaxLength));
  });

  it('should grow a writer created without room', () => {
    const writer = new BinaryWriter(0);

    writer.writeByte(7);

    expect([...writer.getBytes()]).toEqual([7]);
  });

  it('should refuse varuints its reader refuses and lengths a header cannot frame', () => {
    expect(() => new BinaryWriter().writeVaruint(2 ** 32)).toThrow(RangeError);
    expect(() => new BinaryWriter().writeVaruint64(-1n)).toThrow(RangeError);
    expect(() => LengthEnvelope.instance.createHeader(2 ** 28)).toThrow(RangeError);
  });
});
