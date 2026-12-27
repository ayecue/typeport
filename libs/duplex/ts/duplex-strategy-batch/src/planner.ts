import {
  RoutePlan,
  type OrderedFrames,
  type OrderedPlanner,
  type PlannedSlice,
  type Run
} from '@typeport/duplex-strategy';
import { Fragment, MIN_FRAGMENT_BYTES } from './fragment.js';
import { BundlePass } from './pass.js';

const FLUSH_BYTES = 64 * 1024;

export class BatchPlanner<R, T extends OrderedFrames<R>> implements OrderedPlanner<R, T> {
  readonly targetBytes = FLUSH_BYTES;
  getFlushThreshold(pendingBytes: number): number {
    return pendingBytes >= FLUSH_BYTES ? pendingBytes + FLUSH_BYTES : FLUSH_BYTES;
  }

  readonly slices: PlannedSlice<R, T>[] = [];
  #sharePerOutbox = 0;
  #pieceSize = 0;
  #outbox: T | undefined;
  #remainingShare = 0;
  #hasFrames = false;
  #pass: BundlePass<T> | undefined;
  #singleBundle: number | undefined;
  #remainingRuns = 0;
  #sentBundles: Set<number> | undefined;

  planRoute(outbox: T): RoutePlan {
    this.#pass?.exclude(outbox);
    if (this.canWriteDirectly(outbox)) return RoutePlan.Direct;
    this.#planBatch(outbox.frontRun!.bundle, [outbox]);

    return RoutePlan.Slices;
  }

  endPass(): void {
    this.#pass = undefined;
    this.#singleBundle = undefined;
    this.#remainingRuns = 0;
    this.#sentBundles = undefined;
    this.#outbox = undefined;
  }

  canWriteDirectly(outbox: T): boolean {
    return (
      this.#pass === undefined &&
      outbox.firstRunIndex + 1 === outbox.runs.length &&
      outbox.frontRun!.end - outbox.unsentStart <= FLUSH_BYTES &&
      outbox.nextPieceStart === undefined
    );
  }

  startPass(ready: readonly T[]): void {
    if (this.#pass !== undefined) return;
    this.#singleBundle = undefined;
    this.#remainingRuns = 0;

    const bundle = ready[0]!.frontRun!.bundle;

    for (let at = 0; at < ready.length; at++) {
      const outbox = ready[at]!;

      for (let index = outbox.firstRunIndex; index < outbox.runs.length; index++) {
        if (outbox.runs[index]!.bundle === bundle) continue;
        if (ready.length === 1) {
          this.#remainingRuns = outbox.runs.length - outbox.firstRunIndex;
          this.#sentBundles = new Set();
        } else {
          this.#pass = new BundlePass(ready);
        }

        return;
      }
    }

    this.#singleBundle = bundle;
  }

  planNext(ready: readonly T[]): readonly T[] | undefined {
    if (this.#singleBundle !== undefined) {
      const bundle = this.#singleBundle;

      this.#singleBundle = undefined;
      this.#planBatch(bundle, ready);

      return ready;
    }

    if (this.#remainingRuns > 0) {
      const run = ready[0]!.frontRun;

      if (run === undefined || this.#sentBundles!.has(run.bundle)) return undefined;
      this.#remainingRuns--;
      this.#sentBundles!.add(run.bundle);
      this.#planBatch(run.bundle, ready);

      return ready;
    }

    const group = this.#pass?.nextGroup();

    if (this.#pass?.isComplete) this.#pass = undefined;
    if (group !== undefined) this.#planBatch(group[0]!.frontRun!.bundle, group);

    return group;
  }

  advance(group: readonly T[]): void {
    this.#pass?.advance(group);
    this.slices.length = 0;
  }

  #planBatch(bundle: number, outboxes: readonly T[]): void {
    this.#sharePerOutbox = Math.floor(FLUSH_BYTES / outboxes.length);
    this.#pieceSize = Math.max(this.#sharePerOutbox, MIN_FRAGMENT_BYTES);
    for (let index = 0; index < outboxes.length; index++) this.#planOutbox(bundle, outboxes[index]!);
  }

  #planOutbox(bundle: number, outbox: T): void {
    const runs = outbox.runs;
    const front = runs[outbox.firstRunIndex];

    if (front === undefined || front.bundle !== bundle) return;
    this.#outbox = outbox;
    this.#remainingShare = this.#sharePerOutbox;
    this.#hasFrames = false;
    if (outbox.nextPieceStart !== undefined) {
      this.#planNextPiece(front, outbox.unsentStart, outbox.nextPieceStart);

      return;
    }

    let start = outbox.unsentStart;

    for (let index = outbox.firstRunIndex; index < runs.length; index++) {
      const run = runs[index]!;

      if (run.bundle !== bundle || !this.#planRun(run, start)) return;
      start = run.end;
    }
  }

  #planRun(run: Run<R>, start: number): boolean {
    if (run.end - start <= this.#remainingShare) {
      this.#remainingShare -= run.end - start;
      this.#addFrames(run, start, run.end, run.lastFrameStart);

      return this.#remainingShare > 0;
    }

    let end = start;
    let lastFrameStart = -1;

    while (end < run.end) {
      const frameEnd = this.#outbox!.getFrameEnd(end);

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
        this.#addPiece(run, end, end, frameEnd, isFirst ? this.#pieceSize : this.#remainingShare);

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

  #planNextPiece(run: Run<R>, frameStart: number, pieceStart: number): void {
    const frameEnd = this.#outbox!.getFrameEnd(frameStart);

    if (frameEnd === undefined || frameEnd > run.end) return;

    this.#addPiece(run, frameStart, pieceStart, frameEnd, this.#pieceSize);
  }

  #addFrames(run: Run<R>, start: number, end: number, lastFrameStart: number): void {
    this.slices.push({
      outbox: this.#outbox!,
      route: run.route,
      start,
      end,
      lastFrameStart
    });
    this.#hasFrames = true;
  }

  #addPiece(run: Run<R>, frameStart: number, start: number, frameEnd: number, size: number): void {
    this.slices.push(Fragment.createSlice(this.#outbox!, run.route, frameStart, start, frameEnd, size));
  }
}
