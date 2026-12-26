export interface Run<R> {
  readonly route: R;
  readonly bundle: number;
  end: number;
  lastFrameStart: number;
}

export interface OrderedFrames<R> {
  readonly runs: readonly Readonly<Run<R>>[];
  readonly firstRunIndex: number;
  readonly frontRun: Readonly<Run<R>> | undefined;
  readonly unsentStart: number;
  readonly nextPieceStart: number | undefined;
  getFrameEnd(start: number): number | undefined;
  getContentStart(start: number): number;
  isFinalPiece(contentStart: number): boolean;
}
