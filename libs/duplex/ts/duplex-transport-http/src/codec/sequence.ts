import { CodecError } from './error.js';

const PAYLOAD_BITS = 7n;
const PAYLOAD_MASK = 0x7fn;
const CONTINUATION = 0x80;

/** Sequences are unsigned 64-bit integers, so they exceed the integers a number represents exactly. */
export const Sequence = {
  MAX: 0xffff_ffff_ffff_ffffn,
  MAX_BYTES: 10,

  parse(text: string): bigint | undefined {
    const digits = text.trim();

    if (!/^\+?[0-9]+$/.test(digits)) return undefined;

    const sequence = BigInt(digits.startsWith('+') ? digits.slice(1) : digits);

    return sequence > Sequence.MAX ? undefined : sequence;
  },

  measure(sequence: bigint): number {
    let size = 1;

    for (let remainder = sequence >> PAYLOAD_BITS; remainder > 0n; remainder >>= PAYLOAD_BITS) size++;

    return size;
  },

  write(output: Uint8Array, offset: number, sequence: bigint): number {
    let remainder = sequence;

    while (remainder > PAYLOAD_MASK) {
      output[offset++] = Number(remainder & PAYLOAD_MASK) | CONTINUATION;
      remainder >>= PAYLOAD_BITS;
    }

    output[offset++] = Number(remainder);

    return offset;
  },

  read(record: Uint8Array): { readonly sequence: bigint; readonly end: number } {
    let sequence = 0n;
    let shift = 0n;

    for (let index = 0; index < record.byteLength && index < Sequence.MAX_BYTES; index++) {
      const byte = record[index]!;

      sequence |= (BigInt(byte) & PAYLOAD_MASK) << shift;
      shift += PAYLOAD_BITS;
      if ((byte & CONTINUATION) !== 0) continue;
      if (sequence > Sequence.MAX) break;

      return { sequence, end: index + 1 };
    }

    throw new CodecError();
  }
} as const;
