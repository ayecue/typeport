import { CodecError } from './error.js';

interface NativeBase64 {
  readonly fromBase64?: (text: string) => Uint8Array;
}

interface NodeBuffer {
  from(text: string, encoding: 'base64'): Uint8Array;
  from(buffer: ArrayBufferLike, offset: number, length: number): { toString(encoding: 'base64'): string };
}

const NATIVE_MIN_LENGTH = 256;
const MAX_CODE_UNITS = 0x2000;
const GROUP_LENGTH = 4;

const native = Uint8Array as unknown as NativeBase64;
const nodeBuffer = (globalThis as unknown as { Buffer?: NodeBuffer }).Buffer;

export const Base64 = {
  encode(bytes: Uint8Array): string {
    if (nodeBuffer !== undefined)
      return nodeBuffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');

    let text = '';

    for (let start = 0; start < bytes.byteLength; start += MAX_CODE_UNITS)
      text += String.fromCharCode(...bytes.subarray(start, start + MAX_CODE_UNITS));

    return btoa(text);
  },

  /** Requires standard padding. The decoders of the hosts skip some invalid characters instead of failing. */
  decode(text: string): Uint8Array {
    if (text.length % GROUP_LENGTH !== 0 || /[^A-Za-z0-9+/]/.test(text.replace(/={1,2}$/, ''))) throw new CodecError();
    if (native.fromBase64 !== undefined && text.length >= NATIVE_MIN_LENGTH) return native.fromBase64(text);
    if (nodeBuffer !== undefined) return new Uint8Array(nodeBuffer.from(text, 'base64'));

    const binary = atob(text);
    const bytes = new Uint8Array(binary.length);

    for (let index = 0; index < binary.length; index++) bytes[index] = binary.charCodeAt(index);

    return bytes;
  }
} as const;
