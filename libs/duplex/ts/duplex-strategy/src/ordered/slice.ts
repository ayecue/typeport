export interface PlannedSlice<R, T> {
  readonly outbox: T;
  readonly route: R;
  readonly start: number;
  readonly end: number;
  readonly lastFrameStart: number;
  readonly fragment?: {
    readonly contentStart: number;
    readonly endsInput: boolean;
    readonly endsMessage: boolean;
  };
}
