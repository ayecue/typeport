export type DeliveryStatus = 'stored' | 'replaced';

export interface Offer {
  readonly binding: symbol;
  readonly key: number;
  readonly bytes: number;
  readonly now: number;
  /**
   * Request storage once during offer. Transport calls commit synchronously after offer returns
   * and the final admission check succeeds. Publish the handle and update readiness only there.
   * Do not re-enter the transport from commit. If validation fails, throw before changing strategy state.
   */
  store(commit: (handle: symbol) => void, previous?: symbol): void;
  reject(): never;
}
