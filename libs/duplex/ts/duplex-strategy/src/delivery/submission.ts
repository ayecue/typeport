export enum DeliveryStatus {
  Stored,
  Replaced
}

export interface DeliverySubmission {
  readonly binding: symbol;
  readonly key: number;
  readonly bytes: number;
  readonly now: number;
  /**
   * Request storage once during `submit`. Transport calls `commit` synchronously after `submit` returns
   * and the final storage check succeeds. Publish the handle and update readiness only there.
   * Do not re-enter the transport from commit. If validation fails, throw before changing strategy state.
   */
  store(commit: (handle: symbol) => void, previous?: symbol): void;
  reject(): never;
}
