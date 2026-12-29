import { CodecError } from './error.js';

const MIN_CANONICAL: readonly bigint[] = [
  0n,
  1n << 7n,
  1n << 14n,
  1n << 21n,
  1n << 28n,
  1n << 35n,
  1n << 42n,
  1n << 49n,
  1n << 56n
];

/** Sequences are unsigned 64-bit integers, so they exceed the integers a number represents exactly. */
export const Sequence = {
  MAX: 0xffff_ffff_ffff_ffffn,
  MAX_BYTES: 9,

  parse(text: string): bigint | undefined {
    const digits = text.trim();

    if (!/^\+?[0-9]+$/.test(digits)) return undefined;

    const sequence = BigInt(digits.startsWith('+') ? digits.slice(1) : digits);

    return sequence > Sequence.MAX ? undefined : sequence;
  },

  measure(sequence: bigint): number {
    if (sequence < 1n << 7n) return 1;
    if (sequence < 1n << 14n) return 2;
    if (sequence < 1n << 21n) return 3;
    if (sequence < 1n << 28n) return 4;
    if (sequence < 1n << 35n) return 5;
    if (sequence < 1n << 42n) return 6;
    if (sequence < 1n << 49n) return 7;
    if (sequence < 1n << 56n) return 8;

    return 9;
  },

  write(output: Uint8Array, offset: number, sequence: bigint): number {
    if (sequence < 1n << 7n) {
      output[offset++] = Number(sequence);

      return offset;
    }

    const size = Sequence.measure(sequence);
    const tail = size - 1;

    if (tail === 8) {
      output[offset++] = 0xff;

      let rem = sequence;

      for (let i = 0; i < 8; i++) {
        output[offset++] = Number(rem & 0xffn);
        rem >>= 8n;
      }

      return offset;
    }

    if (tail === 7) {
      output[offset++] = 0xfe;

      let rem = sequence;

      for (let i = 0; i < 7; i++) {
        output[offset++] = Number(rem & 0xffn);
        rem >>= 8n;
      }

      return offset;
    }

    const payloadBits = BigInt(7 - tail);
    const prefixMask = (0xff << (8 - tail)) & 0xff;
    const lowMask = (1n << payloadBits) - 1n;

    output[offset++] = prefixMask | Number(sequence & lowMask);

    let rem = sequence >> payloadBits;

    for (let i = 0; i < tail; i++) {
      output[offset++] = Number(rem & 0xffn);
      rem >>= 8n;
    }

    return offset;
  },

  read(record: Uint8Array): { readonly sequence: bigint; readonly end: number } {
    if (record.byteLength === 0) throw new CodecError();

    const first = record[0]!;

    if (first < 0x80) return { sequence: BigInt(first), end: 1 };

    const tail = Math.clz32(~first & 0xff) - 24;
    const end = 1 + tail;

    if (end > record.byteLength) throw new CodecError();

    let tailVal = 0n;

    for (let i = tail; i >= 1; i--) {
      tailVal = (tailVal << 8n) | BigInt(record[i]!);
    }

    let sequence: bigint;

    if (tail >= 7) {
      sequence = tailVal;
    } else {
      const payloadBits = BigInt(7 - tail);
      const low = BigInt(first & ((1 << (7 - tail)) - 1));

      sequence = low | (tailVal << payloadBits);
    }

    if (sequence < MIN_CANONICAL[tail]! || sequence > Sequence.MAX) throw new CodecError();

    return { sequence, end };
  }
} as const;
