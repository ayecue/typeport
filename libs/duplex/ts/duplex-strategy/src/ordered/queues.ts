/**
 * Read-only route metadata exposed by the transport to ordered strategies.
 * Strategies never access committed frame bytes, internal run queues, or buffer offsets.
 */
export interface OrderedQueues {
  readonly length: number;
  getFrontBundle(outbox: number): number | undefined;
  getSingleBundle(outbox: number): number | undefined;
  visitBundles(outbox: number, visit: (bundle: number) => boolean): void;
  getPendingBytes(outbox: number): number;
  isFragmenting(outbox: number): boolean;
}
