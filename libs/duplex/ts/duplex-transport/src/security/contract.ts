import type { SecurityLevel } from '@typeport/duplex-core';

export enum ReceiveOutcomeKind {
  Batch,
  Reply,
  NoOutput,
  Failure
}

export type ReceiveOutcome =
  | { readonly kind: ReceiveOutcomeKind.Batch; readonly batch: Uint8Array }
  | { readonly kind: ReceiveOutcomeKind.Reply; readonly reply: Uint8Array }
  | { readonly kind: ReceiveOutcomeKind.NoOutput }
  | { readonly kind: ReceiveOutcomeKind.Failure };

/** What a transport needs of the session that secures it. */
export interface RecordSecurity {
  readonly isReady: boolean;
  startHandshake(): Uint8Array | undefined;
  /** Returns `undefined` if the batch can't be secured. */
  seal(batch: Uint8Array): Uint8Array | undefined;
  unseal(sealedBatch: Uint8Array): ReceiveOutcome;
}

/** Supplies one fresh security session per transport and declares the guarantees it enforces. */
export interface SecurityFactory {
  readonly level: SecurityLevel;
  readonly signsBatches: boolean;
  /** The exact number of bytes that `RecordSecurity.seal` adds to a batch. */
  readonly batchOverhead: number;
  createSession(): RecordSecurity;
}
