import type { ChannelError } from '@typeport/duplex-transport';
import type { MessageSegment } from '@typeport/duplex-core';

/** A codec can end the exchange before its segment commits. */
export interface StreamWriteState {
  readonly writeError: ChannelError | undefined;
}

export interface ItemSink {
  writeSegment(segment: MessageSegment, value: unknown): void;
}

export interface StreamSink extends ItemSink {
  cancel(): void;
}

export interface ItemBatchCursor {
  peek(): { hasItem: boolean; value: unknown };
  advance(): void;
}

/** Writes an item once credit permits it. */
export interface ItemTarget {
  writeItem(value: unknown): void;
  writeItems?(cursor: ItemBatchCursor, maxCount: number): number | undefined;
}
