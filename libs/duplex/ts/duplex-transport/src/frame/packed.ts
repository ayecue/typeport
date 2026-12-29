import type { BinaryWriter } from '@typeport/typecast-binary';
import { Requirement, Violation } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';

import { ChannelError } from '../errors/channel.js';
import { Varuint } from './varuint.js';

export const MAX_PACKED_FRAME_BYTES = 64 * 1024;

export type StreamItemKind = FrameKind.ResponseItem | FrameKind.MessageItem;

const LENGTH_PLACEHOLDER = 0;

/** Stateless wire helpers for packed stream item frames. */
export class StreamPack {
  static getPackedKind(itemKind: StreamItemKind): FrameKind.ResponseItems | FrameKind.MessageItems {
    return itemKind === FrameKind.MessageItem ? FrameKind.MessageItems : FrameKind.ResponseItems;
  }

  static getSingleFrameLength(id: number, bodyLength: number): number {
    const payload = Varuint.getLength(id) + bodyLength;

    return 1 + Varuint.getLength(payload) + payload;
  }

  static getPackedFrameLength(id: number, payloadBytes: number): number {
    const payload = Varuint.getLength(id) + 2 + payloadBytes;

    return 1 + Varuint.getLength(payload) + payload;
  }

  /**
   * Encodes 1..=`maxCount` stream items into one packed frame (downgrading to a single
   * `ResponseItem` / `MessageItem` when `count === 1`).
   */
  static writeBulk(
    writer: BinaryWriter,
    limit: number,
    maxFrame: number,
    itemKind: StreamItemKind,
    id: number,
    maxCount: number,
    writeNext: (writer: BinaryWriter) => boolean,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } {
    const limitCount = Math.min(maxCount, 0xffff);

    if (limitCount <= 0) return { count: 0, deferredError: undefined };

    const packCap = Math.min(maxFrame, MAX_PACKED_FRAME_BYTES);
    const packedKind = StreamPack.getPackedKind(itemKind);
    const frameStart = writer.size;

    writer.writeByte(packedKind);
    writer.writeByte(LENGTH_PLACEHOLDER);
    writer.writeU32(id);

    const countOffset = writer.size;

    writer.writeByte(0);
    writer.writeByte(0);

    let count = 0;
    let firstBodyLength = 0;
    let deferredError: unknown;

    while (count < limitCount) {
      const itemStart = writer.size;

      writer.writeByte(LENGTH_PLACEHOLDER);

      const bodyStart = writer.size;
      let hasItem: boolean;

      try {
        hasItem = writeNext(writer);
        if (hasItem && writer.size - bodyStart > limit)
          throw ChannelError.createInvalid(new Violation({ path: [], requirement: Requirement.Limit }));
      } catch (error) {
        writer.truncate(itemStart);
        if (count === 0) {
          writer.truncate(frameStart);
          throw error;
        }

        deferredError = error;
        break;
      }

      if (!hasItem) {
        writer.truncate(itemStart);
        break;
      }

      const bodyLength = writer.size - bodyStart;
      const itemLengthBytes = Varuint.getLength(bodyLength);
      const payloadAfterItem = writer.size - (frameStart + 2) + (itemLengthBytes - 1);
      const totalAfterItem = 1 + Varuint.getLength(payloadAfterItem) + payloadAfterItem;

      if (count >= 1 && totalAfterItem > packCap) {
        writer.truncate(itemStart);
        break;
      }

      writer.finishLength(itemStart);
      if (count === 0) firstBodyLength = bodyLength;
      count++;
      acceptItem();
      if (totalAfterItem >= packCap || count >= 0xffff) break;
    }

    if (count === 0) {
      writer.truncate(frameStart);

      return { count: 0, deferredError };
    }

    const bytes = writer.getBytes();

    if (count === 1) {
      const itemLengthBytes = Varuint.getLength(firstBodyLength);
      const bodySrc = countOffset + 2 + itemLengthBytes;

      bytes[frameStart] = itemKind;
      bytes.copyWithin(countOffset, bodySrc, bodySrc + firstBodyLength);
      writer.truncate(countOffset + firstBodyLength);
      writer.finishLength(frameStart + 1);

      return { count: 1, deferredError };
    }

    bytes[countOffset] = count & 0xff;
    bytes[countOffset + 1] = (count >>> 8) & 0xff;
    writer.finishLength(frameStart + 1);

    return { count, deferredError };
  }
}
