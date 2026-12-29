import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryWriter } from '@typeport/typecast-binary';

import { encodeHex, type TestFrame } from '@typeport/duplex-test-support/harness/frames';

export const U32_MAX = 0xffff_ffff;
export const HEADER_LENGTH = 6;
export const REQUEST_ID = 5;

export function encodeDeclaredFrame(kind: FrameKind, length: number, ...content: number[]): Uint8Array {
  const writer = new BinaryWriter();

  writer.writeByte(kind);
  writer.writeLength(length);
  writer.writeRaw(new Uint8Array(content));

  return writer.copyBytes();
}

export function createFragment(bytes: Uint8Array, ends: boolean): TestFrame {
  return { kind: FrameKind.Fragment, ends, bytes: encodeHex(bytes) };
}

export function splitIntoFragments(bytes: Uint8Array, firstLength: number): TestFrame[] {
  return [
    createFragment(bytes.subarray(0, firstLength), false),
    ...Array.from(bytes.subarray(firstLength), (byte, index) =>
      createFragment(new Uint8Array([byte]), firstLength + index === bytes.length - 1)
    )
  ];
}
