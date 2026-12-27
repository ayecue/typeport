export interface BrowserFixtureReport {
  readonly hasNodeProcess: boolean;
  readonly first: string;
  readonly second: string;
  readonly third: string;
  readonly clientBatch: string;
  readonly providerBatch: string;
  readonly tamperedOutcome: number;
  readonly tamperedReady: boolean;
}

export interface BrowserPortReport {
  readonly sum: bigint;
  readonly tamperedCloseReason: number | undefined;
}
