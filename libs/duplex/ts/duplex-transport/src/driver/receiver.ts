import type { ErrorCode } from '@typeport/duplex-core';
import type { FailureCategory } from '../monitoring/events.js';

export interface Receiver {
  receive(batch: Uint8Array): void;
  /** Return true only if the caller may overwrite the buffer immediately. */
  receiveReusable?(batch: Uint8Array): boolean;
  /** Clean EOF between records. A partial record or I/O error must use handleDisconnect. */
  handleEndOfStream?(): void;
  handleDisconnect(reason?: ErrorCode, failureCategory?: FailureCategory): void;
  resumeWrites?(): void;
  completeWrite?(sequence: number): void;
}
