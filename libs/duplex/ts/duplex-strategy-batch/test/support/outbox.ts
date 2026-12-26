import type { OrderedFrames, PlannedSlice, Run } from '@typeport/duplex-strategy';

interface FrameRange {
  readonly start: number;
  readonly end: number;
}

/** The ranges of frames whose bytes don't exist, each with a header of `HEADER_BYTES`. */
export class MetadataOutbox implements OrderedFrames<string> {
  static readonly HEADER_BYTES = 4;

  readonly runs: Run<string>[] = [];
  readonly #frames: FrameRange[] = [];
  firstRunIndex = 0;
  unsentStart = 0;
  nextPieceStart: number | undefined;

  constructor(readonly name: string) {}

  static withFrames(name: string, frames: readonly (readonly [bundle: number, size: number])[]): MetadataOutbox {
    const outbox = new MetadataOutbox(name);

    for (const [bundle, size] of frames) outbox.addFrame(bundle, size);

    return outbox;
  }

  get frontRun(): Run<string> | undefined {
    return this.runs[this.firstRunIndex];
  }

  addFrame(bundle: number, size: number): void {
    const start = this.#frames.at(-1)?.end ?? 0;
    const end = start + size;
    const last = this.runs.length > this.firstRunIndex ? this.runs.at(-1) : undefined;

    this.#frames.push({ start, end });
    if (last?.bundle === bundle) {
      last.end = end;
      last.lastFrameStart = start;

      return;
    }

    this.runs.push({ route: this.name, bundle, end, lastFrameStart: start });
  }

  getFrameEnd(start: number): number | undefined {
    return this.#frames.find((frame) => frame.start === start)?.end;
  }

  getContentStart(start: number): number {
    return start + MetadataOutbox.HEADER_BYTES;
  }

  isFinalPiece(): boolean {
    return true;
  }

  commit({ end, fragment }: PlannedSlice<string, MetadataOutbox>): void {
    if (fragment && !fragment.endsInput) {
      this.nextPieceStart = end;

      return;
    }

    this.nextPieceStart = undefined;
    this.unsentStart = end;
    while ((this.frontRun?.end ?? Infinity) <= end) this.firstRunIndex++;
  }
}
