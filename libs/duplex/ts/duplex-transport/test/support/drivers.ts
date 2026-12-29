import { Driver, Submission, WriteCompletion, type Receiver } from '../../src/index.js';

/** Keeps each submitted record and completes it at once. */
export class MemoryDriver extends Driver {
  readonly transport = 'memory';
  override readonly writeCompletion: WriteCompletion = WriteCompletion.Tracked;
  readonly postedBatches: Uint8Array[] = [];
  #receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.#receiver = receiver;

    return () => {
      this.#receiver = undefined;
    };
  }

  submit(batch: Uint8Array, _sequence: number): Submission {
    this.postedBatches.push(batch);

    return Submission.COMPLETE;
  }

  resumeWrites(): void {
    this.#receiver?.resumeWrites?.();
  }

  disconnect(): void {
    this.#receiver?.handleDisconnect();
  }
}

export class UntrackedMemoryDriver extends MemoryDriver {
  override readonly writeCompletion = WriteCompletion.Untracked;

  override submit(batch: Uint8Array): Submission {
    this.postedBatches.push(batch);

    return Submission.UNTRACKED;
  }
}
