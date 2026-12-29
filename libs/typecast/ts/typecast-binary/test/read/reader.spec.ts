import { afterEach, describe, expect, it, vi } from 'vitest';

import { Requirement, ValidationError } from '@typeport/typedef-core';

import { BinaryReader, BinaryWriter } from '../../src/index.js';

describe('BinaryReader', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it.each(['\uFEFF', '\uFEFFA', 'A\uFEFFB'])('preserves U+FEFF in %j', (text) => {
    const writer = new BinaryWriter();

    writer.writeString(text);

    const reader = new BinaryReader(writer.getBytes());

    expect(reader.readString()).toBe(text);
    reader.offset = 0;
    reader.validates = true;
    expect(reader.readValidatedString(0, 10)).toBe(text);
  });

  it('should read floats of a buffer that starts inside its ArrayBuffer', () => {
    const bytes = new Uint8Array(1 + 8 + 4);
    const view = new DataView(bytes.buffer);

    view.setFloat64(1, 1.5, true);
    view.setFloat32(9, -2.25, true);

    const reader = new BinaryReader(bytes.subarray(1));

    const floats = [reader.readF64(), reader.readF32()];

    expect(floats).toEqual([1.5, -2.25]);
  });

  it('should refuse a record key of `__proto__`, leaving the record and its prototype as they are', () => {
    const record: Record<string, object> = {};

    const set = () => BinaryReader.setObjectProperty(record, '__proto__', { injected: true });

    expect(set).toThrow(RangeError);
    expect([Object.getPrototypeOf(record) === Object.prototype, Object.keys(record)]).toEqual([true, []]);
  });

  it('should locate varuint ends and reject truncated or overflowing 32-bit varuints', () => {
    expect(BinaryReader.findVaruintEnd(Uint8Array.of(0x7f), 0)).toBe(1);
    expect(BinaryReader.findVaruintEnd(Uint8Array.of(0xf7, 0xff, 0xff, 0xff, 0x1f), 0)).toBe(5);
    expect(BinaryReader.findVaruintEnd(Uint8Array.of(0x80), 0)).toBeUndefined();
    expect(BinaryReader.findVaruintEnd(Uint8Array.of(0xf8, 0x00, 0x00, 0x00, 0x00, 0x00), 0)).toBeUndefined();
    expect(BinaryReader.findVaruintEnd(Uint8Array.of(0xf0, 0x00, 0x00, 0x00), 0)).toBeUndefined();
    expect(BinaryReader.findVaruintEnd(new Uint8Array(0), 0)).toBeUndefined();
  });

  it('should expose remainder reader, unreadLength, skip bounds and verifyEnd', () => {
    const reader = new BinaryReader(Uint8Array.of(10, 20, 30, 40));

    reader.minor = 3;
    expect(reader.readByte()).toBe(10);
    expect(reader.unreadLength).toBe(3);

    const remainder = reader.getRemainderReader();

    expect(remainder.minor).toBe(3);
    expect(remainder.unreadLength).toBe(3);
    expect(() => remainder.verifyEnd()).toThrow(RangeError);
    expect(() => remainder.skip(-1)).toThrow(RangeError);
    expect(() => remainder.skip(1.5)).toThrow(RangeError);
    expect(() => remainder.skip(4)).toThrow(RangeError);
    remainder.skip(3);
    remainder.verifyEnd();
    expect(() => remainder.readByte()).toThrow(RangeError);
  });

  it('should validate flags, booleans, chars, fixed integers and integer ranges', () => {
    const writer = new BinaryWriter();

    writer.writeByte(0b101);
    writer.writeBool(false);
    writer.writeBool(true);
    writer.writeI8(-128);
    writer.writeI8(127);
    writer.writeU16(0xffff);
    writer.writeI16(-32_768);
    writer.writeI16(32_767);
    writer.writeI32(-2_147_483_648);
    writer.writeI32(2_147_483_647);
    writer.writeU64(0xffff_ffff_ffff_ffffn);
    writer.writeI64(-9_223_372_036_854_775_808n);
    writer.writeI64(9_223_372_036_854_775_807n);
    writer.writeFixed32(0xdead_beef);
    writer.writeFixed64(0x0123_4567_89ab_cdefn);
    writer.writeChar('A');
    writer.writeChar('😀');

    const reader = new BinaryReader(writer.getBytes());

    expect(reader.readFlags(0b111)).toBe(0b101);
    expect(reader.readBool()).toBe(false);
    expect(reader.readBool()).toBe(true);
    expect(reader.readI8()).toBe(-128);
    expect(reader.readI8()).toBe(127);
    expect(reader.readU16()).toBe(0xffff);
    expect(reader.readI16()).toBe(-32_768);
    expect(reader.readI16()).toBe(32_767);
    expect(reader.readI32()).toBe(-2_147_483_648);
    expect(reader.readI32()).toBe(2_147_483_647);
    expect(reader.readU64()).toBe(0xffff_ffff_ffff_ffffn);
    expect(reader.readI64()).toBe(-9_223_372_036_854_775_808n);
    expect(reader.readI64()).toBe(9_223_372_036_854_775_807n);
    expect(reader.readFixed32()).toBe(0xdead_beef);
    expect(reader.readFixed64()).toBe(0x0123_4567_89ab_cdefn);
    expect(reader.readChar()).toBe('A');
    expect(reader.readChar()).toBe('😀');
    reader.verifyEnd();

    expect(() => new BinaryReader(Uint8Array.of(0b1000)).readFlags(0b0111)).toThrow('invalid flags');
    expect(() => new BinaryReader(Uint8Array.of(2)).readBool()).toThrow('invalid boolean');
    expect(() => new BinaryReader(Uint8Array.of(0xf0, 0x00, 0x00, 0x00, 0x20)).readVaruint()).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(0x80, 0x00)).readVaruint()).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(0x80, 0x00)).readVaruint64()).toThrow(RangeError);
    expect(() =>
      new BinaryReader(Uint8Array.of(0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00)).readVaruint64()
    ).toThrow(RangeError);

    // U16/I16/I32 overflow checks
    const bigU16 = new BinaryWriter();

    bigU16.writeU32(0x1_0000);
    expect(() => new BinaryReader(bigU16.getBytes()).readU16()).toThrow(RangeError);

    const bigI16 = new BinaryWriter();

    bigI16.writeI32(32_768);
    expect(() => new BinaryReader(bigI16.getBytes()).readI16()).toThrow(RangeError);

    // Invalid char (surrogate & > U+10FFFF)
    const surrogate = new BinaryWriter();

    surrogate.writeVaruint(0xd800);
    expect(() => new BinaryReader(surrogate.getBytes()).readChar()).toThrow(RangeError);

    const aboveUnicode = new BinaryWriter();

    aboveUnicode.writeVaruint(0x11_0000);
    expect(() => new BinaryReader(aboveUnicode.getBytes()).readChar()).toThrow(RangeError);
  });

  it('should validate byte lengths and reject invalid UTF-8 and UTF-16LE sequences', () => {
    const writer = new BinaryWriter();

    writer.writeBytes(Uint8Array.of(1, 2, 3));

    const reader = new BinaryReader(writer.getBytes());

    expect([...reader.readValidatedBytes(0, 1)]).toEqual([1, 2, 3]);
    reader.offset = 0;
    reader.validates = true;
    expect(() => reader.readValidatedBytes(0, 2)).toThrow(new ValidationError(Requirement.MaxLength));
    reader.offset = 0;
    expect(() => reader.readValidatedBytes(4, 10)).toThrow(new ValidationError(Requirement.MinLength));
    reader.offset = 0;
    expect([...reader.readValidatedBytes(1, 3)]).toEqual([1, 2, 3]);

    // Invalid UTF-8
    expect(() => new BinaryReader(Uint8Array.of(2, 0xff, 0xfe)).readString()).toThrow(TypeError);
    // Truncated UTF-16LE and lone surrogate UTF-16LE
    expect(() => new BinaryReader(Uint8Array.of(2, 0x41, 0x00, 0x42)).readUtf16Le()).toThrow(RangeError);
    expect(() => new BinaryReader(Uint8Array.of(1, 0x00, 0xd8)).readUtf16Le()).toThrow(TypeError);
  });

  it('should decode UTF-8 and UTF-16LE cleanly when global Buffer is unavailable (browser fallback)', async () => {
    vi.stubGlobal('Buffer', undefined);
    vi.resetModules();

    const { BinaryReader: BrowserReader, BinaryWriter: BrowserWriter } = await import('../../src/index.js');
    const writer = new BrowserWriter();
    const asciiShort = 'hello';
    const asciiLong = 'a'.repeat(200);
    const unicode = 'é東😀';

    writer.writeString(asciiShort);
    writer.writeString(asciiLong);
    writer.writeString(unicode);
    writer.writeUtf16Le(unicode);

    const reader = new BrowserReader(writer.getBytes());

    expect(reader.readString()).toBe(asciiShort);
    expect(reader.readString()).toBe(asciiLong);
    expect(reader.readString()).toBe(unicode);
    expect(reader.readUtf16Le()).toBe(unicode);
    reader.verifyEnd();

    expect(() => new BrowserReader(Uint8Array.of(1, 0x00, 0xd8)).readUtf16Le()).toThrow(TypeError);
  });
});
