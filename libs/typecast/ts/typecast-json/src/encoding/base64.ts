interface NodeBuffer {
  from(buffer: ArrayBufferLike, offset: number, length: number): { toString(encoding: 'base64'): string };
  from(text: string, encoding: 'base64'): Uint8Array;
  byteLength?(text: string, encoding: 'utf8'): number;
  prototype: {
    base64Write?: (this: Uint8Array, value: string, offset: number, length: number) => number;
  };
}

const NodeBuffer = (globalThis as unknown as { Buffer?: NodeBuffer }).Buffer;
const base64Write = NodeBuffer?.prototype.base64Write;
const utf8ByteLength = NodeBuffer?.byteLength;
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;
const FAST_BASE64_MIN_LENGTH = 256;
const EQUALS_CODE = 0x3d;

export function encodeBase64(bytes: Uint8Array): string {
  if (NodeBuffer !== undefined) {
    return NodeBuffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');
  }

  let text = '';

  for (const byte of bytes) text += String.fromCharCode(byte);

  return btoa(text);
}

/** Returns `undefined` when the text isn't padded base64. */
export function decodeBase64(text: string): Uint8Array | undefined {
  const length = text.length;

  if ((length & 3) !== 0) return undefined;

  if (length >= FAST_BASE64_MIN_LENGTH && base64Write !== undefined && utf8ByteLength !== undefined) {
    if (utf8ByteLength(text, 'utf8') !== length || text.includes('-') || text.includes('_')) return undefined;

    let padding = 0;

    if (text.charCodeAt(length - 1) === EQUALS_CODE) padding = text.charCodeAt(length - 2) === EQUALS_CODE ? 2 : 1;

    const expected = (length >>> 2) * 3 - padding;
    const output = new Uint8Array(expected);

    return base64Write.call(output, text, 0, expected) === expected ? output : undefined;
  }

  if (!BASE64.test(text)) return undefined;
  // Copied, because a small `Buffer` is a view into Node's shared pool.
  if (NodeBuffer !== undefined) return new Uint8Array(NodeBuffer.from(text, 'base64'));

  return Uint8Array.from(atob(text), (character) => character.charCodeAt(0));
}
