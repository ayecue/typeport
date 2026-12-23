interface NodeBuffer {
  from(buffer: ArrayBufferLike, offset: number, length: number): { toString(encoding: 'base64'): string };
  from(text: string, encoding: 'base64'): Uint8Array;
}

const NodeBuffer = (globalThis as unknown as { Buffer?: NodeBuffer }).Buffer;
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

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
  if (!BASE64.test(text) || text.length % 4 !== 0) return undefined;
  // Copied, because a small `Buffer` is a view into Node's shared pool.
  if (NodeBuffer !== undefined) return new Uint8Array(NodeBuffer.from(text, 'base64'));

  return Uint8Array.from(atob(text), (character) => character.charCodeAt(0));
}
