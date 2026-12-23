import { BinaryWriter } from '@typeport/typecast-binary';
import { Bundle } from '../channel/options.js';
import { FLUSH_BYTES, MAX_BUFFERED_BYTES, MIN_FRAGMENT_BYTES, NO_LIMIT } from '../const.js';
import { ErrorCode } from '../definition.generated.js';
import { ChannelError } from '../errors.js';
import { BatchWriter } from '../frame/batch.js';
import { FrameEncoder } from '../frame/encoder.js';
import { FrameReader } from '../frame/reader.js';
import { Route } from '../frame/route.js';
import { CORE } from '../protocol/index.js';
import { OutboundAliasTable } from './aliases.js';

interface Run {
  readonly route: Route;
  readonly bundle: number;
  end: number;
  lastFrameStart: number;
}

interface PlannedSlice {
  readonly outbox: Outbox;
  readonly route: Route;
  readonly start: number;
  readonly end: number;
  readonly lastFrameStart: number;
  readonly fragment: FragmentPiece;
}

enum FragmentPiece {
  None,
  Continuation,
  LastPiece
}

class Outbox {
  readonly frames = new BinaryWriter();
  readonly encoder = new FrameEncoder(this.frames);
  readonly runs: Run[] = [];
  firstRunIndex = 0;
  unsentStart = 0;
  nextPieceStart: number | undefined;
  isReady = false;

  get isEmpty(): boolean {
    return this.firstRunIndex === this.runs.length;
  }

  get frontRun(): Run | undefined {
    return this.runs[this.firstRunIndex];
  }

  append(route: Route, bundle: number, end: number, lastFrameStart: number): void {
    const runs = this.runs;
    const run = runs.length > this.firstRunIndex ? runs[runs.length - 1]! : undefined;

    if (run !== undefined && run.bundle === bundle && Route.equals(run.route, route)) {
      run.end = end;
      run.lastFrameStart = lastFrameStart;

      return;
    }

    runs.push({ route, bundle, end, lastFrameStart: lastFrameStart });
  }

  plan(bundle: number, planner: Planner): void {
    const runs = this.runs;
    const front = runs[this.firstRunIndex];

    if (front === undefined || front.bundle !== bundle) return;
    planner.startOutbox(this);
    if (this.nextPieceStart !== undefined) {
      planner.planNextPiece(front, this.unsentStart, this.nextPieceStart);

      return;
    }

    let start = this.unsentStart;

    for (let index = this.firstRunIndex; index < runs.length; index++) {
      const run = runs[index]!;

      if (run.bundle !== bundle || !planner.planRun(run, start)) return;
      start = run.end;
    }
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
    this.unsentStart = end;

    const runs = this.runs;

    while (this.firstRunIndex < runs.length && runs[this.firstRunIndex]!.end <= end) this.firstRunIndex++;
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

    if (this.unsentStart < FLUSH_BYTES || this.unsentStart * 2 < this.frames.size) return;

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

class Planner {
  readonly slices: PlannedSlice[] = [];
  #sharePerOutbox = 0;
  #pieceSize = 0;
  #outbox: Outbox | undefined;
  #bytes: Uint8Array = new Uint8Array();
  #remainingShare = 0;
  #hasFrames = false;

  startBatch(share: number): void {
    this.slices.length = 0;
    this.#sharePerOutbox = share;
    this.#pieceSize = Math.max(share, MIN_FRAGMENT_BYTES);
  }

  startOutbox(outbox: Outbox): void {
    this.#outbox = outbox;
    this.#bytes = outbox.frames.getBytes();
    this.#remainingShare = this.#sharePerOutbox;
    this.#hasFrames = false;
  }

  planRun(run: Run, start: number): boolean {
    if (run.end - start <= this.#remainingShare) {
      this.#remainingShare -= run.end - start;
      this.#addFrames(run, start, run.end, run.lastFrameStart);

      return this.#remainingShare > 0;
    }

    let end = start;
    let lastFrameStart = -1;

    while (end < run.end) {
      const frameEnd = FrameReader.getEnd(this.#bytes, end);

      if (frameEnd === undefined || frameEnd > run.end) return false;

      const frameSize = frameEnd - end;

      if (frameSize <= this.#remainingShare) {
        this.#remainingShare -= frameSize;
        lastFrameStart = end;
        end = frameEnd;
        continue;
      }

      const isFirst = !this.#hasFrames && lastFrameStart < 0;

      if (frameSize > this.#pieceSize && (isFirst || this.#remainingShare >= MIN_FRAGMENT_BYTES)) {
        if (lastFrameStart >= 0) this.#addFrames(run, start, end, lastFrameStart);
        this.#addPiece(run, end, end + (isFirst ? this.#pieceSize : this.#remainingShare), false);

        return false;
      }

      if (isFirst && frameSize <= this.#pieceSize) {
        this.#remainingShare = 0;
        lastFrameStart = end;
        end = frameEnd;
      }

      break;
    }

    if (lastFrameStart >= 0) this.#addFrames(run, start, end, lastFrameStart);

    return end === run.end && this.#remainingShare > 0;
  }

  planNextPiece(run: Run, frameStart: number, pieceStart: number): void {
    const frameEnd = FrameReader.getEnd(this.#bytes, frameStart);

    if (frameEnd === undefined || frameEnd > run.end) return;

    const pieceEnd = Math.min(pieceStart + this.#pieceSize, frameEnd);

    this.#addPiece(run, pieceStart, pieceEnd, pieceEnd === frameEnd);
  }

  #addFrames(run: Run, start: number, end: number, lastFrameStart: number): void {
    this.slices.push({
      outbox: this.#outbox!,
      route: run.route,
      start,
      end,
      lastFrameStart: lastFrameStart,
      fragment: FragmentPiece.None
    });
    this.#hasFrames = true;
  }

  #addPiece(run: Run, start: number, end: number, isLastPiece: boolean): void {
    const fragment = isLastPiece ? FragmentPiece.LastPiece : FragmentPiece.Continuation;

    this.slices.push({ outbox: this.#outbox!, route: run.route, start, end, lastFrameStart: start, fragment });
  }
}

export class Egress {
  readonly aliases = new OutboundAliasTable();
  readonly #outboxes = new Map<number, Outbox>();
  readonly #readyOutboxes: Outbox[] = [];
  readonly #batchWriter = new BinaryWriter();
  readonly #planner = new Planner();
  #pendingBytes = 0;
  #flushByteThreshold = FLUSH_BYTES;
  #currentOutbox: Outbox | undefined;
  #currentRoute: Route | undefined;
  #currentBundle: number = Bundle.getId(Bundle.COMMON);
  #frameStart = 0;
  #maxFrameLength = NO_LIMIT;

  get isFull(): boolean {
    return this.#pendingBytes >= this.#flushByteThreshold;
  }

  get isEmpty(): boolean {
    return this.#pendingBytes === 0;
  }

  hasCapacity(queuedBytes: number): boolean {
    return this.#pendingBytes + queuedBytes < MAX_BUFFERED_BYTES;
  }

  begin(route: Route, bundle: Bundle, minor: number, maxFrame: number, queuedBytes: number): FrameEncoder {
    if (!this.hasCapacity(queuedBytes)) throw ChannelError.reject(ErrorCode.Overload);

    const outbox = this.#resolveOutbox(route);

    this.#currentOutbox = outbox;
    this.#currentRoute = route;
    this.#currentBundle = Bundle.getId(bundle);
    this.#frameStart = outbox.frames.size;
    this.#maxFrameLength = maxFrame;

    const encoder = outbox.encoder;

    encoder.minor = minor;
    encoder.lastFrameStart = undefined;

    return encoder;
  }

  commitFrame(): boolean {
    const outbox = this.#currentOutbox!;
    const frames = outbox.frames;
    const start = this.#frameStart;
    const frameLength = frames.size - start;

    if (frameLength > this.#maxFrameLength) {
      frames.truncate(start);
      throw ChannelError.reject(ErrorCode.Overload);
    }

    const lastFrameStart = outbox.encoder.lastFrameStart;

    if (lastFrameStart === undefined || lastFrameStart < start || frameLength <= 0) {
      frames.truncate(start);

      return false;
    }

    if (!outbox.isReady) {
      outbox.isReady = true;
      this.#readyOutboxes.push(outbox);
    }

    outbox.append(this.#currentRoute!, this.#currentBundle, frames.size, lastFrameStart);
    this.#pendingBytes += frameLength;

    return true;
  }

  flush(send: (batch: Uint8Array) => void): void {
    const ready = this.#readyOutboxes;

    if (ready.length === 0) return;

    const bundle = ready[0]!.frontRun!.bundle;
    let isSingleBundle = true;

    for (const outbox of ready) {
      for (let index = outbox.firstRunIndex; index < outbox.runs.length; index++) {
        if (outbox.runs[index]!.bundle === bundle) continue;
        isSingleBundle = false;
        break;
      }

      if (!isSingleBundle) break;
    }

    if (isSingleBundle) {
      if (ready.length !== 1 || !this.#sendOutboxInPlace(ready[0]!, bundle, send)) this.#sendBatch(bundle, ready, send);
    } else if (ready.length === 1) {
      this.#sendChannelBundles(ready[0]!, send);
    } else {
      this.#sendEachBundle(send);
    }

    let retainedLength = 0;

    for (const outbox of ready) {
      outbox.isReady = !outbox.isEmpty;
      if (!outbox.isReady) continue;
      ready[retainedLength++] = outbox;
    }

    ready.length = retainedLength;
    // A continuation is already scheduled for a backlog of full batches, so a
    // subsequent small write must not flush another fragment synchronously.
    this.#flushByteThreshold = this.#pendingBytes >= FLUSH_BYTES ? this.#pendingBytes + FLUSH_BYTES : FLUSH_BYTES;
  }

  clear(): void {
    this.#outboxes.clear();
    this.#readyOutboxes.length = 0;
    this.#pendingBytes = 0;
    this.#flushByteThreshold = FLUSH_BYTES;
    this.aliases.clear();
  }

  #resolveOutbox(route: Route): Outbox {
    const peerKey = Route.getPeerKey(route);
    let outbox = this.#outboxes.get(peerKey);

    if (outbox === undefined) {
      outbox = new Outbox();
      this.#outboxes.set(peerKey, outbox);
    }

    return outbox;
  }

  #sendChannelBundles(outbox: Outbox, send: (batch: Uint8Array) => void): void {
    // A repeated bundle, including the remainder of a fragment, waits for the next flush.
    const sentBundles = new Set<number>();
    const outboxes = [outbox];
    const runCount = outbox.runs.length - outbox.firstRunIndex;

    for (let index = 0; index < runCount; index++) {
      const run = outbox.frontRun;

      if (run === undefined || sentBundles.has(run.bundle)) break;
      sentBundles.add(run.bundle);
      if (this.#sendOutboxInPlace(outbox, run.bundle, send)) continue;
      this.#sendBatch(run.bundle, outboxes, send);
    }
  }

  #sendEachBundle(send: (batch: Uint8Array) => void): void {
    const bundles: number[] = [];
    const bundleOrder = new Map<number, number>();
    const outboxRank = new Map<Outbox, number>();
    const outboxesByFrontBundle = new Map<number, Outbox[]>();

    this.#readyOutboxes.forEach((outbox, at) => {
      outboxRank.set(outbox, at);
      for (let index = outbox.firstRunIndex; index < outbox.runs.length; index++) {
        const { bundle } = outbox.runs[index]!;

        if (bundleOrder.has(bundle)) continue;
        bundleOrder.set(bundle, bundles.length);
        bundles.push(bundle);
      }

      const front = outbox.frontRun;

      if (front === undefined) return;
      Egress.#addToBundle(outboxesByFrontBundle, front.bundle, outbox);
    });
    for (let at = 0; at < bundles.length; at++) {
      const bundle = bundles[at]!;
      const outboxes = outboxesByFrontBundle.get(bundle);

      if (outboxes === undefined) continue;
      outboxesByFrontBundle.delete(bundle);
      outboxes.sort((a, b) => outboxRank.get(a)! - outboxRank.get(b)!);
      this.#sendBatch(bundle, outboxes, send);
      for (const outbox of outboxes) {
        const front = outbox.frontRun;

        if (front === undefined || bundleOrder.get(front.bundle)! <= at) continue;
        Egress.#addToBundle(outboxesByFrontBundle, front.bundle, outbox);
      }
    }
  }

  static #addToBundle(fronts: Map<number, Outbox[]>, bundle: number, outbox: Outbox): void {
    const bundleOutboxes = fronts.get(bundle);

    if (bundleOutboxes === undefined) fronts.set(bundle, [outbox]);
    else bundleOutboxes.push(outbox);
  }

  #sendBatch(bundle: number, outboxes: readonly Outbox[], send: (batch: Uint8Array) => void): void {
    const planner = this.#planner;

    planner.startBatch(Math.floor(FLUSH_BYTES / outboxes.length));
    for (const outbox of outboxes) outbox.plan(bundle, planner);

    const slices = planner.slices;
    const batch = new BatchWriter(this.#batchWriter, CORE.major, slices.length);

    for (const slice of slices) {
      const key = this.aliases.assignKey(slice.route);
      const bytes = slice.outbox.frames.getBytes();

      if (slice.fragment === FragmentPiece.None)
        batch.writeSlice(key, bytes, slice.start, slice.end, slice.lastFrameStart);
      else batch.writeFragment(key, bytes, slice.start, slice.end, slice.fragment === FragmentPiece.LastPiece);
    }

    for (const slice of slices) {
      this.#pendingBytes -= slice.end - slice.start;
      if (slice.fragment === FragmentPiece.None) slice.outbox.advanceSendPosition(slice.end);
      else slice.outbox.recordSentPiece(slice.end, slice.fragment === FragmentPiece.LastPiece);
    }

    for (const outbox of outboxes) outbox.compact();
    slices.length = 0;
    this.aliases.reclaimAliases();
    send(batch.finish());
  }

  #sendOutboxInPlace(outbox: Outbox, bundle: number, send: (batch: Uint8Array) => void): boolean {
    const run = outbox.frontRun!;
    const start = outbox.unsentStart;

    if (
      run.bundle !== bundle ||
      outbox.runs[outbox.firstRunIndex + 1]?.bundle === bundle ||
      run.end - start > FLUSH_BYTES ||
      outbox.nextPieceStart !== undefined
    ) {
      return false;
    }

    const batch = new BatchWriter(this.#batchWriter, CORE.major, 1);

    batch.writeSlice(this.aliases.assignKey(run.route), outbox.frames.getBytes(), start, run.end, run.lastFrameStart);
    this.#pendingBytes -= run.end - start;
    outbox.advanceSendPosition(run.end);
    outbox.compact();
    this.aliases.reclaimAliases();
    send(batch.finish());

    return true;
  }
}
