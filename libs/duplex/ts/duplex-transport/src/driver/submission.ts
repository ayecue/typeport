import type { ErrorCode } from '@typeport/duplex-core';

export enum WriteCompletion {
  Untracked,
  Tracked
}

export enum SubmissionKind {
  Complete,
  Pending,
  Untracked,
  Failed
}

interface FailedSubmission {
  readonly kind: SubmissionKind.Failed;
  readonly reason: ErrorCode;
  readonly failureCategory?: 'write';
}

export type Submission =
  | { readonly kind: SubmissionKind.Complete }
  | { readonly kind: SubmissionKind.Pending }
  | { readonly kind: SubmissionKind.Untracked }
  | FailedSubmission;

export const Submission = {
  COMPLETE: Object.freeze({ kind: SubmissionKind.Complete as const }),
  PENDING: Object.freeze({ kind: SubmissionKind.Pending as const }),
  UNTRACKED: Object.freeze({ kind: SubmissionKind.Untracked as const }),

  /** Supply 'write' only when the write itself failed, never for a refusal or a closed peer. */
  fail(reason: ErrorCode, failureCategory?: 'write'): FailedSubmission {
    return { kind: SubmissionKind.Failed, reason, failureCategory };
  }
} as const;
