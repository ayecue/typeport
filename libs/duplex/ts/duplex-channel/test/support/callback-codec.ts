import type { BinaryWriter } from '@typeport/typecast-binary';

import { BinaryPayloadCodec } from '@typeport/duplex-channel';
import type { AnyMessage } from '@typeport/duplex-core';

/** Runs user code once while the next message is encoded. */
export class CallbackCodec extends BinaryPayloadCodec {
  interrupt: (() => void) | undefined;

  override encodeMessage(message: AnyMessage, writer: BinaryWriter): void {
    const { interrupt } = this;

    this.interrupt = undefined;
    super.encodeMessage(message, writer);
    interrupt?.();
  }
}
