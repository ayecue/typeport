import { SubmissionKind } from '../../driver/submission.js';

/** Numbers the records of a driver that reports the completion of each one. */
export class TrackedSubmission {
  #nextSequence: number;
  #activeSequence: number | undefined;

  constructor(initialSequence: number) {
    this.#nextSequence = initialSequence;
  }

  get activeSequence(): number | undefined {
    return this.#activeSequence;
  }

  /** Returns undefined once all sequence numbers have been used. */
  begin(): number | undefined {
    if (this.#nextSequence === Number.MAX_SAFE_INTEGER) return undefined;

    return (this.#activeSequence = ++this.#nextSequence);
  }

  accepts(kind: SubmissionKind): boolean {
    return kind === SubmissionKind.Complete || kind === SubmissionKind.Pending;
  }

  end(): void {
    this.#activeSequence = undefined;
  }
}
