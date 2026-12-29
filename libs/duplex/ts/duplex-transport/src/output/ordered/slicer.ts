import { OutboxGrant } from '@typeport/duplex-strategy';

import type { Outbox } from './outbox.js';
import type { PlannedSlice, Run } from './slice.js';

/**
 * Executes validated strategy grants against transport-owned `Outbox` buffers.
 *
 * Enforces monotonic progression from `unsentStart`, route deduplication per batch,
 * matching front bundle, and fragment continuity independently of the strategy.
 */
export class RangeSlicer {
  #outbox: Outbox;
  #shareLeft: number;
  readonly #fragmentSize: number;
  readonly #minFragment: number;
  #framesLeft: number | undefined;
  #hasFrames = false;
  readonly #slices: PlannedSlice[];

  private constructor(
    outbox: Outbox,
    share: number,
    fragmentSize: number,
    minFragment: number,
    maxFrames: number | undefined,
    slices: PlannedSlice[]
  ) {
    this.#outbox = outbox;
    this.#shareLeft = share;
    this.#fragmentSize = fragmentSize;
    this.#minFragment = minFragment;
    this.#framesLeft = maxFrames;
    this.#slices = slices;
  }

  static planGrants(
    outboxes: readonly Outbox[],
    grants: readonly OutboxGrant[],
    slices: PlannedSlice[],
    touched: Outbox[]
  ): void {
    slices.length = 0;
    touched.length = 0;

    for (let index = 0; index < grants.length; index++) {
      const grant = grants[index]!;
      const outbox = outboxes[grant.outbox];

      if (outbox === undefined || outbox.frontBundle !== grant.bundle) continue;
      if (touched.includes(outbox)) continue;

      const before = slices.length;

      RangeSlicer.planGrant(outbox, grant, slices);
      if (slices.length === before) continue;
      touched.push(outbox);
    }
  }

  static planDeliveryRoute(outbox: Outbox, targetBytes: number, slices: PlannedSlice[]): void {
    slices.length = 0;

    const bundle = outbox.frontBundle;

    if (bundle === undefined) return;

    const budget = Math.max(1, Math.floor(targetBytes));

    RangeSlicer.planGrant(outbox, OutboxGrant.budget(0, bundle, budget, budget, budget), slices);
  }

  static planGrant(outbox: Outbox, grant: OutboxGrant, slices: PlannedSlice[]): void {
    const share = Math.max(1, Math.floor(grant.byteBudget));
    const fragmentSize = Math.max(1, Math.floor(grant.fragmentSize));
    const minFragment = Math.max(1, Math.floor(grant.minFragment));
    const maxFrames = grant.maxFrames === undefined ? undefined : Math.max(1, Math.floor(grant.maxFrames));

    new RangeSlicer(outbox, share, fragmentSize, minFragment, maxFrames, slices).#planOutbox(grant.bundle);
  }

  #planOutbox(bundle: number): void {
    const outbox = this.#outbox;
    const runs = outbox.runs;
    const front = runs[outbox.firstRunIndex];

    if (front === undefined || front.bundle !== bundle) return;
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

  #planRun(run: Run, start: number): boolean {
    if (this.#framesLeft === undefined && run.end - start <= this.#shareLeft) {
      this.#shareLeft -= run.end - start;
      this.#addFrames(run, start, run.end, run.lastFrameStart);

      return this.#shareLeft > 0;
    }

    let end = start;
    let lastFrameStart = -1;

    while (end < run.end) {
      if (this.#framesLeft === 0) break;

      const frameEnd = this.#outbox.getFrameEnd(end);

      if (frameEnd === undefined || frameEnd > run.end) return false;

      const frameSize = frameEnd - end;

      if (frameSize <= this.#shareLeft) {
        this.#shareLeft -= frameSize;
        if (this.#framesLeft !== undefined) this.#framesLeft--;
        lastFrameStart = end;
        end = frameEnd;
        continue;
      }

      const isFirst = !this.#hasFrames && lastFrameStart < 0;

      if (frameSize > this.#fragmentSize && (isFirst || this.#shareLeft >= this.#minFragment)) {
        if (lastFrameStart >= 0) this.#addFrames(run, start, end, lastFrameStart);
        this.#addPiece(run, end, end, frameEnd, isFirst ? this.#fragmentSize : this.#shareLeft);

        return false;
      }

      if (isFirst && frameSize <= this.#fragmentSize) {
        this.#shareLeft = 0;
        if (this.#framesLeft !== undefined) this.#framesLeft--;
        lastFrameStart = end;
        end = frameEnd;
      }

      break;
    }

    if (lastFrameStart >= 0) this.#addFrames(run, start, end, lastFrameStart);

    return end === run.end && this.#shareLeft > 0 && this.#framesLeft !== 0;
  }

  #planNextPiece(run: Run, frameStart: number, pieceStart: number): void {
    const frameEnd = this.#outbox.getFrameEnd(frameStart);

    if (frameEnd === undefined || frameEnd > run.end) return;
    this.#addPiece(run, frameStart, pieceStart, frameEnd, this.#fragmentSize);
  }

  #addFrames(run: Run, start: number, end: number, lastFrameStart: number): void {
    this.#slices.push({
      outbox: this.#outbox,
      route: run.route,
      start,
      end,
      lastFrameStart
    });
    this.#hasFrames = true;
  }

  #addPiece(run: Run, frameStart: number, start: number, frameEnd: number, size: number): void {
    const firstContent = this.#outbox.getContentStart(frameStart);
    const contentStart = start === frameStart ? firstContent : start;
    const end = Math.min(contentStart + size, frameEnd);
    const endsInput = end === frameEnd;
    const endsMessage = endsInput && (firstContent === frameStart || this.#outbox.isFinalPiece(firstContent));

    this.#slices.push({
      outbox: this.#outbox,
      route: run.route,
      start,
      end,
      lastFrameStart: frameStart,
      fragment: { contentStart, endsInput, endsMessage }
    });
  }
}
