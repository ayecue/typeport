import type { OrderedFrames, PlannedSlice } from '@typeport/duplex-strategy';

export const MIN_FRAGMENT_BYTES = 16 * 1024;

export const Fragment = {
  /** The first fragment starts at the frame's header, which doesn't count towards `size`. */
  createSlice<R, T extends OrderedFrames<R>>(
    outbox: T,
    route: R,
    frameStart: number,
    start: number,
    frameEnd: number,
    size: number
  ): PlannedSlice<R, T> {
    const payload = outbox.getContentStart(frameStart);
    const contentStart = Math.max(start, payload);
    const end = Math.min(contentStart + size, frameEnd);
    const endsInput = end === frameEnd;
    const endsMessage = endsInput && (payload === frameStart || outbox.isFinalPiece(payload));

    return {
      outbox,
      route,
      start,
      end,
      lastFrameStart: frameStart,
      fragment: { contentStart, endsInput, endsMessage }
    };
  }
};
