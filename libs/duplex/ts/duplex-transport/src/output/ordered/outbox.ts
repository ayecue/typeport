import { BinaryWriter } from '@typeport/typecast-binary';

import { FrameKind } from '@typeport/duplex-core/wire';
import { FrameEncoder } from '../../frame/encoder.js';
import { MAX_PACKED_FRAME_BYTES, StreamPack, type StreamItemKind } from '../../frame/packed.js';
import { FrameReader } from '../../frame/reader.js';
import { Route } from '../../frame/route.js';
import { Varuint } from '../../frame/varuint.js';
import type { DeliveryProgress } from '../delivery/selection.js';
import type { Run } from './slice.js';

const COMPACT_THRESHOLD_BYTES = 64 * 1024;

/**
 * Temporary staging buffer that collects consecutive stream item payloads (`[len][body]...`)
 * for one `(route, bundle, itemKind, id)` and writes one complete frame into `Outbox.frames`
 * when a different frame arrives, the pack fills, or the outbox flushes.
 */
class StreamBuffer {
  readonly #bytes = new BinaryWriter();
  route: Route | undefined;
  bundle = 0;
  itemKind: StreamItemKind = FrameKind.ResponseItem;
  id = 0;
  count = 0;
  #firstBodyOffset = 0;

  get isEmpty(): boolean {
    return this.count === 0;
  }

  get size(): number {
    return this.#bytes.size;
  }

  canAppend(
    route: Route,
    bundle: number,
    itemKind: StreamItemKind,
    id: number,
    bodyLength: number,
    packCap: number
  ): boolean {
    if (this.count === 0) return true;
    if (
      this.itemKind !== itemKind ||
      this.id !== id ||
      this.bundle !== bundle ||
      !Route.equals(this.route!, route) ||
      this.count >= 0xffff
    )
      return false;

    const itemBytes = Varuint.getLength(bodyLength) + bodyLength;

    return StreamPack.getPackedFrameLength(id, this.#bytes.size + itemBytes) <= packCap;
  }

  append(
    route: Route,
    bundle: number,
    itemKind: StreamItemKind,
    id: number,
    source: BinaryWriter | undefined,
    bodyLength: number,
    bytes?: Uint8Array
  ): number {
    const buffer = this.#bytes;
    const before = buffer.size;

    if (this.count === 0) {
      this.route = route;
      this.bundle = bundle;
      this.itemKind = itemKind;
      this.id = id;
      buffer.writeLength(bodyLength);
      this.#firstBodyOffset = buffer.size;
    } else if (bodyLength < 128) buffer.writeByte(bodyLength);
    else buffer.writeLength(bodyLength);

    if (bytes === undefined) buffer.writeFrom(source!, bodyLength);
    else buffer.writeRaw(bytes);
    this.count++;

    return buffer.size - before;
  }

  writeFrameTo(writer: BinaryWriter): { route: Route; bundle: number; start: number; delta: number } | undefined {
    if (this.count === 0) return undefined;

    const start = writer.size;
    const oldStaged = this.#bytes.size;

    if (this.count === 1) {
      const bodyLength = oldStaged - this.#firstBodyOffset;
      const payloadLength = Varuint.getLength(this.id) + bodyLength;

      writer.writeByte(this.itemKind);
      writer.writeLength(payloadLength);
      writer.writeU32(this.id);
      writer.writeRawRange(this.#bytes.getBytes(), this.#firstBodyOffset, oldStaged);
    } else {
      const payloadLength = Varuint.getLength(this.id) + 2 + oldStaged;

      writer.writeByte(StreamPack.getPackedKind(this.itemKind));
      writer.writeLength(payloadLength);
      writer.writeU32(this.id);
      writer.writeByte(this.count & 0xff);
      writer.writeByte((this.count >>> 8) & 0xff);
      writer.writeFrom(this.#bytes, oldStaged);
    }

    const route = this.route!;
    const bundle = this.bundle;
    const delta = writer.size - start - oldStaged;

    this.#bytes.reset();
    this.count = 0;

    return { route, bundle, start, delta };
  }
}

/** The encoded frames of one peer, and the ranges of them that are still unsent. */
export class Outbox {
  readonly frames = new BinaryWriter();
  readonly encoder = new FrameEncoder(this.frames);
  readonly runs: Run[] = [];
  firstRunIndex = 0;
  unsentStart = 0;
  orderedOffset: bigint | undefined;
  // A selected prefix must finish first, but sending it cannot advance an ordered boundary.
  #deliveryBytes = 0;
  readonly #stream = new StreamBuffer();
  nextPieceStart: number | undefined;
  isReady = false;

  constructor(
    readonly peerKey: number,
    readonly index = 0
  ) {}

  get isEmpty(): boolean {
    return this.firstRunIndex === this.runs.length && this.#stream.isEmpty;
  }

  get hasStagedStream(): boolean {
    return !this.#stream.isEmpty;
  }

  get frontRun(): Run | undefined {
    return this.runs[this.firstRunIndex];
  }

  get frontBundle(): number | undefined {
    return this.runs[this.firstRunIndex]?.bundle;
  }

  get singleBundle(): number | undefined {
    const first = this.runs[this.firstRunIndex]?.bundle;

    if (first === undefined) return undefined;
    for (let index = this.firstRunIndex + 1; index < this.runs.length; index++) {
      if (this.runs[index]!.bundle !== first) return undefined;
    }

    return first;
  }

  get pendingBytes(): number {
    const runBytes = this.firstRunIndex === this.runs.length ? 0 : this.frames.size - this.unsentStart;

    return runBytes + this.#stream.size;
  }

  visitBundles(visit: (bundle: number) => boolean): void {
    for (let index = this.firstRunIndex; index < this.runs.length; index++) {
      if (!visit(this.runs[index]!.bundle)) return;
    }
  }

  get progress(): DeliveryProgress | undefined {
    if (this.isEmpty) return undefined;

    // Positions are relative to the first selection that encounters ordered output.
    this.orderedOffset ??= 0n;

    return {
      orderedOffset: this.orderedOffset,
      orderedBytes: this.frames.size - this.unsentStart - this.#deliveryBytes + this.#stream.size,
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

  /** Stages an encoded stream-item body, flushing any prior incompatible or full pack first. */
  appendStreamItem(
    route: Route,
    bundle: number,
    maxFrame: number,
    itemKind: StreamItemKind,
    id: number,
    source: BinaryWriter | undefined,
    bodyLength: number,
    bytes?: Uint8Array
  ): number {
    const packCap = Math.min(maxFrame, MAX_PACKED_FRAME_BYTES);
    let delta = 0;

    if (!this.#stream.canAppend(route, bundle, itemKind, id, bodyLength, packCap)) delta += this.flushStream();

    return delta + this.#stream.append(route, bundle, itemKind, id, source, bodyLength, bytes);
  }

  /** Writes any staged stream items as one complete frame into `this.frames`. */
  flushStream(): number {
    const flushed = this.#stream.writeFrameTo(this.frames);

    if (flushed === undefined) return 0;
    this.append(flushed.route, flushed.bundle, this.frames.size, flushed.start);

    return flushed.delta;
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
