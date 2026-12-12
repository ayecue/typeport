export interface BenchCase {
  readonly name: string;
  readonly createIteration: () => (() => unknown) | Promise<() => unknown>;
}

export interface BenchGroup {
  readonly name: string;
  readonly cases: readonly BenchCase[];
}
