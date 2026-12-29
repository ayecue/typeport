import { vi } from 'vitest';

export async function loadCodec(hasNodeBuffer: boolean) {
  vi.resetModules();
  if (!hasNodeBuffer) vi.stubGlobal('Buffer', undefined);

  return import('../../src/encoding/base64.js');
}
