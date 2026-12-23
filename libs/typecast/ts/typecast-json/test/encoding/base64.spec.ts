import { afterEach, describe, expect, it, vi } from 'vitest';

const loadCodec = async (hasNodeBuffer: boolean) => {
  vi.resetModules();
  if (!hasNodeBuffer) vi.stubGlobal('Buffer', undefined);

  return import('../../src/encoding/base64.js');
};

describe('base64', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it.each([true, false])('should restore bytes of every padding (with Buffer: %s)', async (hasNodeBuffer) => {
    const { decodeBase64, encodeBase64 } = await loadCodec(hasNodeBuffer);
    const storage = Uint8Array.from({ length: 300 }, (_, index) => index);

    expect(encodeBase64(Uint8Array.of(0xfb, 0xff))).toBe('+/8=');

    for (const length of [0, 1, 2, 3, 256]) {
      const bytes = storage.subarray(7, 7 + length);

      expect(decodeBase64(encodeBase64(bytes))).toEqual(Uint8Array.from(bytes));
    }
  });

  it.each([true, false])('should refuse text that is not base64 (with Buffer: %s)', async (hasNodeBuffer) => {
    const { decodeBase64 } = await loadCodec(hasNodeBuffer);

    for (const text of ['A', 'AB', 'ABC', 'A===', 'AB=C', '-_8=', 'AAAA\n', ' AAA'])
      expect(decodeBase64(text)).toBeUndefined();
  });

  it('should return an array with its own storage', async () => {
    const { decodeBase64 } = await loadCodec(true);
    const bytes = decodeBase64('+/8=')!;

    expect(bytes.constructor).toBe(Uint8Array);
    expect(bytes.buffer.byteLength).toBe(2);
  });
});
