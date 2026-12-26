import { describe, expect, it, vi } from 'vitest';

import { ErrorCode } from '@typeport/duplex-core';
import { SubmissionKind, type Driver } from '../../src/index.js';
import type { WriteReceipt } from '../../src/output/submission/receipt.js';
import { RecordSubmission } from '../../src/output/submission/record.js';
import { MemoryDriver, UntrackedMemoryDriver } from '../support/drivers.js';

describe('RecordSubmission and driver submit contract', () => {
  it('should_end_transport_when_sequence_counter_is_exhausted', () => {
    const driver = new MemoryDriver();
    const submit = vi.spyOn(driver, 'submit');
    const disconnect = vi.fn();
    const submission = new RecordSubmission(
      driver,
      { hasOutput: () => false },
      disconnect,
      Number.MAX_SAFE_INTEGER - 1
    );

    submission.submit(Uint8Array.of(1));
    expect(submit).toHaveBeenCalledWith(Uint8Array.of(1), Number.MAX_SAFE_INTEGER);
    expect(disconnect).not.toHaveBeenCalled();

    submission.submit(Uint8Array.of(2));
    expect(submit).toHaveBeenCalledTimes(1);
    expect(disconnect).toHaveBeenCalledWith(ErrorCode.ConnectionLoss, undefined);
  });

  it('should_complete_receipts_once_on_immediate_success', () => {
    const driver = new MemoryDriver();
    const completeWrite = vi.fn();
    const receipt: WriteReceipt = { peer: 1, completeWrite };
    const submission = new RecordSubmission(driver, { hasOutput: () => false }, vi.fn());

    submission.addReceipt(receipt);
    submission.submit(Uint8Array.of(1));
    expect(completeWrite).toHaveBeenCalledOnce();
  });

  it('should_stop_completing_snapshotted_receipts_after_a_reentrant_disconnect', () => {
    const driver = new MemoryDriver();
    const disconnect = vi.fn();
    const submission = new RecordSubmission(driver, { hasOutput: () => false }, disconnect);
    const secondComplete = vi.fn();
    const first: WriteReceipt = {
      peer: 1,
      completeWrite: () => submission.abort(ErrorCode.ConnectionLoss)
    };
    const second: WriteReceipt = { peer: 2, completeWrite: secondComplete };

    submission.addReceipt(first);
    submission.addReceipt(second);
    submission.submit(Uint8Array.of(1));
    expect(secondComplete).not.toHaveBeenCalled();
    expect(submission.failure).toBe(ErrorCode.ConnectionLoss);
    expect(submission.isIdle).toBe(true);
  });

  it('should_handle_malformed_submit_outcomes_and_throwing_getters_as_connection_loss', () => {
    const malformedOutcomes: readonly (() => unknown)[] = [
      () => undefined,
      () => null,
      () => 42,
      () => ({ kind: 999 }),
      () => ({ kind: 'complete' }),
      () => ({ kind: SubmissionKind.Failed }),
      () => ({ kind: SubmissionKind.Failed, reason: 999 }),
      () => ({ kind: SubmissionKind.Failed, reason: 1.5 }),
      () => ({ kind: SubmissionKind.Failed, reason: ErrorCode.Overload, failureCategory: 'unknown' }),
      () => ({
        get kind(): SubmissionKind {
          throw new Error('kind getter boom');
        }
      }),
      () => ({
        kind: SubmissionKind.Failed,
        get reason(): ErrorCode {
          throw new Error('reason getter boom');
        }
      })
    ];

    for (const createDriver of [() => new MemoryDriver(), () => new UntrackedMemoryDriver()]) {
      for (const produceOutcome of malformedOutcomes) {
        const driver = createDriver();

        driver.submit = produceOutcome as Driver['submit'];

        const disconnect = vi.fn();
        const submission = new RecordSubmission(driver, { hasOutput: () => false }, disconnect);

        expect(() => submission.submit(Uint8Array.of(1))).not.toThrow();
        expect(disconnect).toHaveBeenCalledOnce();
        expect(disconnect).toHaveBeenCalledWith(ErrorCode.ConnectionLoss, undefined);
        expect(submission.failure).toBe(ErrorCode.ConnectionLoss);
        expect(submission.isInFlight).toBe(false);
        expect(submission.isIdle).toBe(true);
        expect(submission.isWritable).toBe(false);
      }
    }
  });
});
