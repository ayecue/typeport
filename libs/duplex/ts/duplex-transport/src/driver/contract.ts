import { Capabilities } from '@typeport/duplex-core';
import type { Receiver } from './receiver.js';
import { WriteCompletion, type Submission } from './submission.js';

export const DEFAULT_STREAM_WINDOW = 4096;

const CONNECTION_RANDOM_BYTES = 16;

/** Byte limits for one record, including its security overhead but not the driver's own framing. */
export interface RecordCapacity {
  /** The largest record that `submit` accepts now. */
  readonly available: number;
  /** The largest record that `submit` accepts once all earlier records have been released. */
  readonly limit: number;
}

export abstract class Driver {
  abstract readonly transport: string;
  readonly capabilities: Capabilities = Capabilities.ALL;
  readonly writeCompletion: WriteCompletion = WriteCompletion.Untracked;
  readonly streamWindow: number = DEFAULT_STREAM_WINDOW;
  /** True while the driver guarantees a resumeWrites notification. */
  get notifiesCapacity(): boolean {
    return !this.isWritable;
  }

  /** Enables the write failure counter. Report every failed write; direct submit exceptions count too. */
  get reportsSubmissionFailures(): boolean {
    return false;
  }

  abstract open(receiver: Receiver): () => void;

  /** Releases all owned resources on setup failure, cancellation or transport end, even if open never ran. */
  dispose?(): void;

  /** If a driver implements this hook, its receiver must remain open even without attached endpoints. */
  setIdle?(idle: boolean): void;

  /** The driver may retain or transfer the buffer. A pending tracked record requires one completeWrite(sequence) or a disconnect. */
  abstract submit(batch: Uint8Array, sequence: number): Submission;

  /** After returning false, call `Receiver.resumeWrites` when writable. */
  get isWritable(): boolean {
    return true;
  }

  /**
   * Report this if outstanding records can temporarily reduce the size of an acceptable record. Read the counters
   * without invoking callbacks. A record over `available` waits for `Receiver.resumeWrites` if `notifiesCapacity` is
   * true, or for a timer otherwise. With `undefined`, only `submit` checks the size.
   */
  get recordCapacity(): RecordCapacity | undefined {
    return undefined;
  }

  /** Counts toward the transport's pending byte limit. */
  getQueuedBytes(): number {
    return 0;
  }

  /** Run `flush` once after this turn's promise continuations. */
  deferStreamFlush?(flush: () => void): void;

  createRandomBytes(): Uint8Array {
    return crypto.getRandomValues(new Uint8Array(CONNECTION_RANDOM_BYTES));
  }

  /** A pausable driver must honor a pause issued before open until resume is called. */
  pause(): void {}

  resume(): void {}
}
