import { SubmissionKind } from '../../driver/submission.js';

/** Submits records to a driver that doesn't report their completion. */
export class DirectSubmission {
  readonly activeSequence = undefined;

  begin(): number {
    return 0;
  }

  accepts(kind: SubmissionKind): boolean {
    return kind === SubmissionKind.Untracked;
  }

  end(): void {}
}
