import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { expect } from 'vitest';

import { decodeHex, encodeHex } from '@typeport/duplex-test-support/harness/transport-frames';

export { decodeHex };

export function assertRoundTrip<T>(
  codec: { write(writer: BinaryWriter, value: T): void; read(reader: BinaryReader): T },
  value: T,
  hex: string
): void {
  const writer = new BinaryWriter();
  const reader = new BinaryReader(decodeHex(hex));

  codec.write(writer, value);
  expect(encodeHex(writer.getBytes())).toBe(hex);
  expect(codec.read(reader)).toStrictEqual(value);
  reader.verifyEnd();
}
