import { describe, expect, it, vi } from 'vitest';

import { CodecError } from '../src/index.js';
import { Base64 } from '../src/codec/base64.js';

describe('Base64', () => {
  it('should encode known vectors and round trip across chunk thresholds', () => {
    expect(Base64.encode(new Uint8Array(0))).toBe('');
    expect(Base64.encode(Uint8Array.of(0x68, 0x65, 0x6c, 0x6c, 0x6f))).toBe('aGVsbG8=');
    expect(Base64.encode(Uint8Array.of(0xfb, 0xff))).toBe('+/8=');
    expect(Base64.decode('')).toEqual(new Uint8Array(0));
    expect(Base64.decode('aGVsbG8=')).toEqual(Uint8Array.of(0x68, 0x65, 0x6c, 0x6c, 0x6f));

    for (const length of [1, 2, 3, 4, 255, 256, 257, 8_192, 8_193, 20_000]) {
      const bytes = Uint8Array.from({ length }, (_, index) => (index * 31) & 0xff);
      const base64 = Base64.encode(bytes);

      expect(base64.length % 4).toBe(0);
      expect(Base64.decode(base64)).toEqual(bytes);
    }
  });

  it('should encode only the provided subarray slice', () => {
    const backing = Uint8Array.of(0xff, 0xff, 1, 2, 3, 0xff);
    const view = backing.subarray(2, 5);

    expect(Base64.encode(view)).toBe(Base64.encode(Uint8Array.of(1, 2, 3)));
    expect(Base64.decode(Base64.encode(view))).toEqual(Uint8Array.of(1, 2, 3));
  });

  it.each([
    'A',
    'AA',
    'AAA',
    'AAAAA',
    'AA===',
    '=AAA',
    'A=AA',
    'AA=A',
    'A===',
    '====',
    'AA==AA==',
    'AA\nA',
    ' A==',
    'AA A',
    'AA-_',
    '_w==',
    '-_8=',
    'AA==\n'
  ])('should reject non canonical or invalid base64 %s', (text) => {
    expect(() => Base64.decode(text)).toThrowError(CodecError);
  });

  it('should validate characters before native decoding on long inputs', () => {
    const newlineInside = `${'A'.repeat(255)}\n`;

    expect(newlineInside.length).toBe(256);
    expect(newlineInside.length % 4).toBe(0);
    expect(() => Base64.decode(newlineInside)).toThrowError(CodecError);
    expect(() => Base64.decode(`${'A'.repeat(256)}====`)).toThrowError(CodecError);

    const validLong = 'A'.repeat(256);

    expect(Base64.decode(validLong)).toHaveLength(192);
  });

  it('should format codec error with name message and optional cause', () => {
    const cause = new Error('inner');
    const error = new CodecError({ cause });

    expect(error).toBeInstanceOf(Error);
    expect(error.name).toBe('CodecError');
    expect(error.message).toBe('invalid duplex HTTP record');
    expect(error.cause).toBe(cause);
    expect(new CodecError().cause).toBeUndefined();
  });

  it('should run the browser fallback loops around 8192 bytes without buffer and restore it', async () => {
    const nodeBuffer = Buffer;
    const lengths = [189, 190, 191, 192, 8_191, 8_192, 8_193, 16_383, 16_384, 16_385];
    const source = Uint8Array.from({ length: 16_390 }, (_, index) => (index * 131 + 251) & 0xff);

    vi.stubGlobal('Buffer', undefined);
    vi.resetModules();

    try {
      const [{ Base64: browserBase64 }, { CodecError: BrowserCodecError }] = await Promise.all([
        import('../src/codec/base64.js'),
        import('../src/codec/error.js')
      ]);

      for (const length of lengths) {
        const bytes = source.subarray(3, 3 + length);
        const text = browserBase64.encode(bytes);

        expect(text).toBe(nodeBuffer.from(bytes).toString('base64'));
        expect(browserBase64.decode(text)).toEqual(bytes);
      }

      expect(() => browserBase64.decode('AA-_')).toThrowError(BrowserCodecError);
    } finally {
      vi.unstubAllGlobals();
      vi.resetModules();
    }

    expect(globalThis.Buffer).toBe(nodeBuffer);
    expect(Base64.encode(Uint8Array.of(0xfb, 0xff))).toBe('+/8=');
  });
});
