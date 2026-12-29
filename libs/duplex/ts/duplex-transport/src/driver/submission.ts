import { FailureCategory } from '../monitoring/events.js';
import type { ErrorCode } from '@typeport/duplex-core';

export enum WriteCompletion {
  Untracked,
  Tracked
}

export enum SubmissionKind {
  Complete,
  Pending,
  Untracked,
  Failure
}

interface FailedSubmission {
  readonly kind: SubmissionKind.Failure;
  readonly reason: ErrorCode;
  readonly failureCategory?: FailureCategory.Write;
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

  /** Supply FailureCategory.Write only when the write itself failed, never for a refusal or a closed peer. */
  fail(reason: ErrorCode, failureCategory?: FailureCategory.Write): FailedSubmission {
    return { kind: SubmissionKind.Failure, reason, failureCategory };
  }
} as const;
