import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

export function encode(value: { write(writer: BinaryWriter): void }): Uint8Array {
  const writer = new BinaryWriter();

  value.write(writer);

  return writer.getBytes();
}

export function decode<T>(read: (reader: BinaryReader) => T, bytes: Uint8Array): T {
  const reader = new BinaryReader(bytes);
  const value = read(reader);

  reader.verifyEnd();

  return value;
}
