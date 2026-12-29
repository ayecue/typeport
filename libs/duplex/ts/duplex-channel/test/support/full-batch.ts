import type { Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Bundle, type Transport } from '@typeport/duplex-transport';
import { EndpointRegistration, NO_LIMIT } from '@typeport/duplex-transport/endpoint';
import { CHANNEL } from '@typeport/duplex-test-support/harness/channel';

/** A batch that any further frame fills, so the driver receives it within the commit of that frame. */
export class FullBatch {
  static readonly BYTES = 64 * 1024;
  static readonly CHANNEL_ID = CHANNEL + 1;

  static prepare(transport: Transport, from: Role): void {
    const padding = new EndpointRegistration(transport, { channel: 'padding', channelId: FullBatch.CHANNEL_ID }, from);

    // Detaching before disconnect would flush the padding immediately.
    padding.attach({ receive() {}, close: padding.detach, handleDisconnect: padding.detach });

    // Separate bundles keep the planner from splitting the batch between the two endpoints.
    const permit = padding.writer.begin(2, Bundle.createWithKey(1), 0, NO_LIMIT);

    // One kind byte and three length bytes leave the frame one byte short of the flush threshold.
    permit.encoder.writeRawFrame(FrameKind.Cancel, new Uint8Array(FullBatch.BYTES - 5));
    permit.commit();
  }
}
