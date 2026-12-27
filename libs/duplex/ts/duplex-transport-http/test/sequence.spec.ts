import { describe, expect, it } from 'vitest';

import { CodecError } from '../src/index.js';
import { Sequence } from '../src/codec/sequence.js';

describe('Sequence', () => {
  it('should expose unsigned 64 bit maximum and maximum varuint byte count', () => {
    expect(Sequence.MAX).toBe(18_446_744_073_709_551_615n);
    expect(Sequence.MAX).toBe(2n ** 64n - 1n);
    expect(Sequence.MAX_BYTES).toBe(10);
  });

  it('should parse decimal and plus signed digits with surrounding whitespace only', () => {
    expect(Sequence.parse('0')).toBe(0n);
    expect(Sequence.parse('+0')).toBe(0n);
    expect(Sequence.parse('00042')).toBe(42n);
    expect(Sequence.parse('\t100\n')).toBe(100n);
    expect(Sequence.parse(` ${Sequence.MAX.toString()} `)).toBe(Sequence.MAX);
  });

  it('should refuse non decimal overflowing or malformed text', () => {
    for (const text of [
      '',
      '   ',
      '+',
      '-',
      '-0',
      '-1',
      '+ 1',
      '++1',
      '0x10',
      '1e3',
      '1.0',
      '1_000',
      '1, 2',
      '12a',
      'a12',
      (Sequence.MAX + 1n).toString(),
      '999999999999999999999999999999'
    ]) {
      expect(Sequence.parse(text)).toBeUndefined();
    }
  });

  it('should measure varuint sizes at each power of seven boundary', () => {
    expect(Sequence.measure(0n)).toBe(1);
    expect(Sequence.measure(2n ** 7n - 1n)).toBe(1);
    expect(Sequence.measure(2n ** 7n)).toBe(2);
    expect(Sequence.measure(2n ** 14n - 1n)).toBe(2);
    expect(Sequence.measure(2n ** 14n)).toBe(3);
    expect(Sequence.measure(2n ** 62n)).toBe(9);
    expect(Sequence.measure(2n ** 63n)).toBe(10);
    expect(Sequence.measure(Sequence.MAX)).toBe(Sequence.MAX_BYTES);
  });

  it('should write at offset without touching surrounding bytes and read back', () => {
    for (const sequence of [0n, 1n, 127n, 128n, 300n, Sequence.MAX]) {
      const output = new Uint8Array(32).fill(0xee);
      const end = Sequence.write(output, 4, sequence);
      const expectedSize = Sequence.measure(sequence);

      expect(end).toBe(4 + expectedSize);
      expect(Array.from(output.subarray(0, 4))).toEqual([0xee, 0xee, 0xee, 0xee]);
      expect(Array.from(output.subarray(end))).toEqual(Array.from({ length: 32 - end }, () => 0xee));

      const result = Sequence.read(output.subarray(4, end));

      expect(result).toEqual({ sequence, end: expectedSize });
    }

    const zero = new Uint8Array(4).fill(0xff);

    expect(Sequence.write(zero, 1, 0n)).toBe(2);
    expect(zero).toEqual(Uint8Array.of(0xff, 0x00, 0xff, 0xff));
  });

  it('should read the exact consumed prefix and skip trailing bytes', () => {
    expect(Sequence.read(Uint8Array.of(0xac, 0x02, 0x99, 0x88))).toEqual({ sequence: 300n, end: 2 });
    expect(Sequence.read(Uint8Array.of(0x80, 0x00))).toEqual({ sequence: 0n, end: 2 });
  });

  it('should read maximum uint64 and reject the next integer value', () => {
    const maxBytes = Uint8Array.of(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01);
    const overflowBytes = Uint8Array.of(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02);

    expect(Sequence.read(maxBytes)).toEqual({ sequence: Sequence.MAX, end: 10 });
    expect(() => Sequence.read(overflowBytes)).toThrowError(CodecError);
  });

  it('should throw codec error for empty truncated or unterminated sequences', () => {
    expect(() => Sequence.read(new Uint8Array(0))).toThrowError(CodecError);
    expect(() => Sequence.read(Uint8Array.of(0x80))).toThrowError(CodecError);
    expect(() => Sequence.read(Uint8Array.of(0x81, 0x80))).toThrowError(CodecError);

    const elevenContinuations = new Uint8Array(11).fill(0x80);

    expect(() => Sequence.read(elevenContinuations)).toThrowError(CodecError);
  });
});
