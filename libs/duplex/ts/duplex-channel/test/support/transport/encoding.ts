import type { AnyMessage } from '@typeport/duplex-core';
import type { BinaryWriter } from '@typeport/typecast-binary';

import type { WritePermit } from '@typeport/duplex-transport/endpoint';
import { BinaryPayloadCodec } from '../../../src/index.js';
import { Log } from '../../calculator.client.generated.js';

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
