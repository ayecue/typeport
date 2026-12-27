import { MessageSegment, type AnyMessage } from '@typeport/duplex-core';
import type { BinaryWriter } from '@typeport/typecast-binary';

import { FrameEncoder, NO_LIMIT, type WritePermit } from '@typeport/duplex-transport/endpoint';
import { BinaryPayloadCodec } from '../../../src/index.js';
import { Log } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Count } from '@typeport/duplex-test-support/fixtures/calculator.provider';

export class RetainingCodec extends BinaryPayloadCodec {
  writer?: BinaryWriter;

  override encodeMessage(message: AnyMessage, writer: BinaryWriter): void {
    this.writer = writer;
    super.encodeMessage(message, writer);
  }
}

export function writeLog(permit: WritePermit, text: string, codec = BinaryPayloadCodec.INSTANCE): void {
  permit.encoder.writeMessage(Log.id, undefined, codec, new Log({ text }));
}

export function writeItem(source: BinaryWriter, value: number, limit = NO_LIMIT): boolean {
  FrameEncoder.writeSegmentTo(source, limit, MessageSegment.ResponseItem, 0, BinaryPayloadCodec.INSTANCE, Count, value);

  return true;
}

export function interruptFrameCopy(writer: BinaryWriter, interrupt: () => void): void {
  const getBytes = writer.getBytes.bind(writer);

  // A larger frame needs a view of the codec's writer before publication.
  writer.writeRaw(new Uint8Array(40));
  writer.getBytes = () => {
    interrupt();

    return getBytes();
  };
}
