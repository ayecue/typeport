import { describe, expect, it } from 'vitest';

import { Requirement, ValidationError } from '@typeport/typedef-core';

import { BinaryReader, BinaryWriter, LengthEnvelope } from '../../src/index.js';

describe('BinaryWriter', () => {
  it('should inspect and copy only the written bytes after truncation', () => {
    for (const size of [0, 1, 31, 32, 33, 128]) {
      const source = new BinaryWriter();
      const target = new BinaryWriter(1);
      const bytes = new Uint8Array(size).fill(7);

      source.writeRaw(bytes);
      source.writeByte(9);
      source.truncate(size);
      expect(BinaryWriter.getByte(source, -1)).toBeUndefined();
      expect(BinaryWriter.getByte(source, 0.5)).toBeUndefined();
      expect(BinaryWriter.getByte(source, size - 1)).toBe(size ? 7 : undefined);
      expect(BinaryWriter.getByte(source, size)).toBeUndefined();
      target.writeByte(5);
      target.writeFrom(source, size);
      source.getBytes().fill(0);
      expect([...target.getBytes()]).toEqual([5, ...bytes]);
    }
  });

  it('should preserve the destination if the source size changed since validation', () => {
    const source = new BinaryWriter();
    const target = new BinaryWriter();

    source.writeByte(1);
    target.writeByte(2);
    for (const size of [0, 2, -1, 0.5, Infinity, NaN]) {
      expect(() => target.writeFrom(source, size)).toThrow(RangeError);
    }

    expect([...target.getBytes()]).toEqual([2]);
  });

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

  it('should finish single-byte and multi-byte length prefixes cleanly', () => {
    for (const payloadLength of [0, 1, 127, 128, 300, 16_384]) {
      const writer = new BinaryWriter(4);

      writer.writeByte(0);

      const payload = new Uint8Array(payloadLength).map((_, index) => index & 0xff);

      writer.writeRaw(payload);
      writer.finishLength(0);

      const reader = new BinaryReader(writer.getBytes());

      expect(reader.readLength()).toBe(payloadLength);
      expect(reader.unreadLength).toBe(payloadLength);
      for (let i = 0; i < Math.min(payloadLength, 8); i++) expect(reader.readByte()).toBe(i & 0xff);
    }
  });

  it('should reject invalid chars, integer bounds and bigint bounds on write', () => {
    const writer = new BinaryWriter();

    expect(() => writer.writeChar('')).toThrow(RangeError);
    expect(() => writer.writeChar('ab')).toThrow(RangeError);
    expect(() => writer.writeChar('\ud800')).toThrow(RangeError);
    expect(() => writer.writeU8(-1)).toThrow(RangeError);
    expect(() => writer.writeU8(256)).toThrow(RangeError);
    expect(() => writer.writeI8(-129)).toThrow(RangeError);
    expect(() => writer.writeI8(128)).toThrow(RangeError);
    expect(() => writer.writeU16(65_536)).toThrow(RangeError);
    expect(() => writer.writeI16(-32_769)).toThrow(RangeError);
    expect(() => writer.writeI32(2_147_483_648)).toThrow(RangeError);
    expect(() => writer.writeU64(1n << 64n)).toThrow(RangeError);
    expect(() => writer.writeI64(-(1n << 63n) - 1n)).toThrow(RangeError);
    expect(() => writer.writeI64(1n << 63n)).toThrow(RangeError);
    expect(() => writer.writeFixed32(-1)).toThrow(RangeError);
    expect(() => writer.writeFixed64(-1n)).toThrow(RangeError);
    expect(() => BinaryWriter.encodeBounded(-1, () => {})).toThrow(RangeError);
  });

  it('should reset validation path on validate() toggle and return detached bytes from copyBytes()', () => {
    const writer = new BinaryWriter();

    writer.validate(true);
    writer.enter(2);
    writer.validate(false);
    writer.validate(true);
    expect(() => writer.writeValidatedBytes(Uint8Array.of(1), 2, 4)).toThrow(
      new ValidationError(Requirement.MinLength)
    );

    const copy = writer.copyBytes();

    writer.reset();
    writer.writeByte(0xff);
    expect(copy.length).toBe(0);
  });
});
