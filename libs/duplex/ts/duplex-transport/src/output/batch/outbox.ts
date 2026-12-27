import type { Run } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameEncoder } from '../../frame/encoder.js';
import { FrameReader } from '../../frame/reader.js';
import { Route } from '../../frame/route.js';
import type { DeliveryProgress } from '../delivery/selection.js';

const COMPACT_THRESHOLD_BYTES = 64 * 1024;

/** The encoded frames of one peer, and the ranges of them that are still unsent. */
export class Outbox {
  readonly frames = new BinaryWriter();
  readonly encoder = new FrameEncoder(this.frames);
  readonly runs: Run<Route>[] = [];
  firstRunIndex = 0;
  unsentStart = 0;
  orderedOffset: bigint | undefined;
  // A selected prefix must finish first, but sending it cannot advance an ordered boundary.
  #deliveryBytes = 0;
  nextPieceStart: number | undefined;
  isReady = false;

  constructor(readonly peerKey: number) {}

  get isEmpty(): boolean {
    return this.firstRunIndex === this.runs.length;
  }

  get frontRun(): Run<Route> | undefined {
    return this.runs[this.firstRunIndex];
  }

  get progress(): DeliveryProgress | undefined {
    if (this.isEmpty) return undefined;

    // Positions are relative to the first selection that encounters ordered output.
    this.orderedOffset ??= 0n;

    return {
      orderedOffset: this.orderedOffset,
      orderedBytes: this.frames.size - this.unsentStart - this.#deliveryBytes,
      isBlocked: this.nextPieceStart !== undefined || this.#deliveryBytes !== 0
    };
  }

  append(route: Route, bundle: number, end: number, lastFrameStart: number): void {
    const runs = this.runs;
    const run = runs.length > this.firstRunIndex ? runs[runs.length - 1]! : undefined;

    if (run !== undefined && run.bundle === bundle && Route.equals(run.route, route)) {
      run.end = end;
      run.lastFrameStart = lastFrameStart;

      return;
    }

    runs.push({ route, bundle, end, lastFrameStart });
  }

  getFrameEnd(start: number): number | undefined {
    return FrameReader.getEnd(this.frames.getBytes(), start);
  }

  getContentStart(start: number): number {
    return FrameReader.getFragmentContent(this.frames.getBytes(), start);
  }

  isFinalPiece(contentStart: number): boolean {
    return this.frames.getBytes()[contentStart - 1] !== 0;
  }

  recordSentPiece(end: number, isLastPiece: boolean): void {
    if (!isLastPiece) {
      this.nextPieceStart = end;

      return;
    }

    this.nextPieceStart = undefined;
    this.advanceSendPosition(end);
  }

  advanceSendPosition(end: number): void {
    if (this.#deliveryBytes !== 0 || this.orderedOffset !== undefined) {
      const length = end - this.unsentStart;
      const delivery = Math.min(length, this.#deliveryBytes);

      this.#deliveryBytes -= delivery;
      if (this.orderedOffset !== undefined && length > delivery) this.orderedOffset += BigInt(length - delivery);
    }

    this.unsentStart = end;

    const runs = this.runs;

    while (this.firstRunIndex < runs.length && runs[this.firstRunIndex]!.end <= end) this.firstRunIndex++;
  }

  /** Delivers the first frame ahead of the unsent ordered frames. */
  appendDelivery(route: Route, bundle: number, frame: Uint8Array, isFirst: boolean): void {
    if (isFirst && !this.isEmpty) return this.#prepend(route, bundle, frame);

    const start = this.frames.size;

    this.frames.writeRaw(frame);
    this.append(route, bundle, this.frames.size, start);
    this.#deliveryBytes = this.frames.size - this.unsentStart;
  }

  #prepend(route: Route, bundle: number, frame: Uint8Array): void {
    const end = this.frames.size;

    this.frames.writeRaw(frame);

    const bytes = this.frames.getBytes();

    bytes.copyWithin(this.unsentStart + frame.length, this.unsentStart, end);
    bytes.set(frame, this.unsentStart);
    this.#deliveryBytes = frame.length;
    for (let i = this.firstRunIndex; i < this.runs.length; i++) {
      const run = this.runs[i]!;

      run.end += frame.length;
      run.lastFrameStart += frame.length;
    }

    this.runs.splice(this.firstRunIndex, 0, {
      route,
      bundle,
      end: this.unsentStart + frame.length,
      lastFrameStart: this.unsentStart
    });
  }

  compact(): void {
    const runs = this.runs;

    if (this.firstRunIndex === runs.length) {
      runs.length = 0;
      this.firstRunIndex = 0;
      this.unsentStart = 0;
      this.nextPieceStart = undefined;
      this.frames.reset();

      return;
    }

    if (this.unsentStart < COMPACT_THRESHOLD_BYTES || this.unsentStart * 2 < this.frames.size) return;

    const shift = this.unsentStart;
    const bytes = this.frames.getBytes();

    bytes.copyWithin(0, shift);
    this.frames.truncate(bytes.length - shift);
    runs.splice(0, this.firstRunIndex);
    this.firstRunIndex = 0;
    for (const run of runs) {
      run.end -= shift;
      run.lastFrameStart -= shift;
    }

    if (this.nextPieceStart !== undefined) this.nextPieceStart -= shift;
    this.unsentStart = 0;
  }
}
