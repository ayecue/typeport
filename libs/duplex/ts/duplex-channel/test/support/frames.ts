import type { AnyMessage } from '@typeport/duplex-core';
import { writeToHex } from '../../../duplex-transport/test/support/frames.js';
import { BinaryPayloadCodec } from '@typeport/duplex-channel';

export * from '../../../duplex-transport/test/support/frames.js';

export function encodeBody(message: AnyMessage): string {
  return writeToHex((writer) => BinaryPayloadCodec.INSTANCE.encodeMessage(message, writer));
}
