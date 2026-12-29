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

  it('should round trip prefix varint 1..9 byte boundaries and reject non-canonical encodings', () => {
    const boundaries: [bigint, number][] = [
      [0n, 1],
      [(1n << 7n) - 1n, 1],
      [1n << 7n, 2],
      [(1n << 14n) - 1n, 2],
      [1n << 14n, 3],
      [(1n << 21n) - 1n, 3],
      [1n << 21n, 4],
      [(1n << 28n) - 1n, 4],
      [1n << 28n, 5],
      [(1n << 35n) - 1n, 5],
      [1n << 35n, 6],
      [(1n << 42n) - 1n, 6],
      [1n << 42n, 7],
      [(1n << 49n) - 1n, 7],
      [1n << 49n, 8],
      [(1n << 56n) - 1n, 8],
      [1n << 56n, 9],
      [(1n << 64n) - 1n, 9]
    ];

    for (const [value, expectedLen] of boundaries) {
      const writer = new BinaryWriter();

      writer.writeU64(value);

      const bytes = writer.getBytes();

      expect(bytes.length).toBe(expectedLen);

      const reader = new BinaryReader(bytes);

      expect(reader.readU64()).toBe(value);
      reader.verifyEnd();
    }

    for (const overlong of [
      [0x80, 0x00],
      [0xc0, 0x00, 0x00],
      [0xe0, 0x00, 0x00, 0x00],
      [0xf0, 0x00, 0x00, 0x00, 0x00],
      [0xf8, 0x00, 0x00, 0x00, 0x00, 0x00],
      [0xfc, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
      [0xfe, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
      [0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
    ]) {
      expect(() => new BinaryReader(Uint8Array.from(overlong)).readU64()).toThrow(RangeError);
    }
  });

  it('should round trip bit-packed bool, nullable bool, presence bitset and canonical flags', () => {
    const w = new BinaryWriter();

    w.writeBoolList([true, false, true, true, false, false, false, false, true]);
    w.writeNullableBoolList([null, false, true, null, true]);
    w.writePresenceBits([1, null, 2, null, null, 3]);

    const bytes = w.getBytes();

    // 9 bools => [0b0000_1101, 0b0000_0001], 5 bool? => [0x38, 0x03], 6 presence => [0x25]
    expect([...bytes]).toEqual([0x0d, 0x01, 0x38, 0x03, 0x25]);

    const r = new BinaryReader(bytes);

    expect(r.readBoolList(9)).toEqual([true, false, true, true, false, false, false, false, true]);
    expect(r.readNullableBoolList(5)).toEqual([null, false, true, null, true]);
    expect([...r.readPresenceBits(6)]).toEqual([0x25]);
    r.verifyEnd();

    expect(() => new BinaryReader(Uint8Array.of(0b1000)).readBoolList(3)).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(0b01)).readNullableBoolList(1)).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(0b0100)).readNullableBoolList(1)).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(0b10)).readPresenceBits(1)).toThrow(RangeError);

    expect(new BinaryReader(Uint8Array.of(0b00)).readFlagsChecked(0b11, 0b01)).toBe(0);
    expect(new BinaryReader(Uint8Array.of(0b01)).readFlagsChecked(0b11, 0b01)).toBe(1);
    expect(new BinaryReader(Uint8Array.of(0b11)).readFlagsChecked(0b11, 0b01)).toBe(3);
    expect(() => new BinaryReader(Uint8Array.of(0b10)).readFlagsChecked(0b11, 0b01)).toThrow(RangeError);
  });

  it('should round trip bulk primitive lists identically to scalar encoding', () => {
    const u8s = [0, 1, 127, 255];
    const i8s = [-128, -1, 0, 127];
    const f32s = [-0.5, 0, 1.25, 3.5];
    const f64s = [-1e100, 0, 0.125, Math.PI];
    const fix32s = [0, 1, 0x12345678, 0xffffffff];
    const fix64s = [0n, 1n, 0x0123456789abcdefn, 0xffffffffffffffffn];

    const bulk = new BinaryWriter();

    bulk.writeU8List(u8s);
    bulk.writeI8List(i8s);
    bulk.writeF32List(f32s);
    bulk.writeF64List(f64s);
    bulk.writeFixed32List(fix32s);
    bulk.writeFixed64List(fix64s);

    const scalar = new BinaryWriter();

    for (const v of u8s) scalar.writeU8(v);
    for (const v of i8s) scalar.writeI8(v);
    for (const v of f32s) scalar.writeF32(v);
    for (const v of f64s) scalar.writeF64(v);
    for (const v of fix32s) scalar.writeFixed32(v);
    for (const v of fix64s) scalar.writeFixed64(v);

    expect(bulk.getBytes()).toEqual(scalar.getBytes());

    const reader = new BinaryReader(bulk.getBytes());

    expect(reader.readU8List(u8s.length)).toEqual(u8s);
    expect(reader.readI8List(i8s.length)).toEqual(i8s);
    expect(reader.readF32List(f32s.length)).toEqual(f32s);
    expect(reader.readF64List(f64s.length)).toEqual(f64s);
    expect(reader.readFixed32List(fix32s.length)).toEqual(fix32s);
    expect(reader.readFixed64List(fix64s.length)).toEqual(fix64s);
    reader.verifyEnd();

    expect(() => new BinaryReader(Uint8Array.of(1, 2)).readFixed32List(1)).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(1, 2, 3)).readF64List(1)).toThrow(RangeError);
  });
});
