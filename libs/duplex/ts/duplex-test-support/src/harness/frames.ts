import type { AnyMessage } from '@typeport/duplex-core';
import { writeToHex } from './transport-frames.js';
import { BinaryPayloadCodec } from '@typeport/duplex-channel';

export * from './transport-frames.js';

export function encodeBody(message: AnyMessage): string {
  return writeToHex((writer) => BinaryPayloadCodec.INSTANCE.encodeMessage(message, writer));
}
