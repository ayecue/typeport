import { describe, expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';
import { Submission, Transport, WriteCompletion } from '@typeport/duplex-transport';

import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { HttpDriver } from '../src/index.js';
import { UserChannel } from './calculator.client.generated.js';
import { acknowledge, setupPosts as setup } from './support/requests.js';

describe('HttpDriver', () => {
  it('should_count_framed_bytes_until_completion_and_split_only_between_batches', async () => {
    const { driver, posts, close } = setup();

    expect(driver.submit(Uint8Array.of(1))).toBe(Submission.UNTRACKED);
    await Promise.resolve();
    expect(driver.submit(Uint8Array.of(2, 3))).toBe(Submission.UNTRACKED);
    expect(driver.submit(Uint8Array.of(4, 5))).toBe(Submission.UNTRACKED);
    expect(driver.submit(Uint8Array.of(6))).toBe(Submission.UNTRACKED);
    expect(driver.getQueuedBytes()).toBe(10);
    expect(posts).toHaveLength(1);
    posts[0]!.resolve(acknowledge());
    await vi.waitFor(() => expect(posts).toHaveLength(2));
    expect(posts[1]!.body).toEqual(Uint8Array.of(2, 2, 3, 2, 4, 5));
    expect(driver.getQueuedBytes()).toBe(8);
    posts[1]!.resolve(acknowledge());
    await vi.waitFor(() => expect(posts).toHaveLength(3));
    expect(posts[2]!.body).toEqual(Uint8Array.of(1, 6));
    posts[2]!.resolve(acknowledge());
    await vi.waitFor(() => expect(driver.getQueuedBytes()).toBe(0));
    close();
  });

  it('should_signal_capacity_after_post_completion_and_promise_notifications_only_while_posting', async () => {
    const { driver, posts, receiver, close } = setup();

    expect(driver.writeCompletion).toBe(WriteCompletion.Untracked);
    expect(driver.notifiesCapacity).toBe(false);
    expect(driver.submit(Uint8Array.of(1))).toBe(Submission.UNTRACKED);
    expect(driver.notifiesCapacity).toBe(true);
    await Promise.resolve();
    expect(driver.submit(Uint8Array.of(2, 3))).toBe(Submission.UNTRACKED);
    expect(driver.getQueuedBytes()).toBe(5);
    expect(receiver.resumeWrites).not.toHaveBeenCalled();

    posts[0]!.resolve(acknowledge());
    await vi.waitFor(() => expect(receiver.resumeWrites).toHaveBeenCalledTimes(1));
    expect(driver.getQueuedBytes()).toBe(3);
    expect(driver.notifiesCapacity).toBe(true);
    expect(receiver.completeWrite).not.toHaveBeenCalled();

    await vi.waitFor(() => expect(posts).toHaveLength(2));
    posts[1]!.resolve(acknowledge());
    await vi.waitFor(() => expect(receiver.resumeWrites).toHaveBeenCalledTimes(2));
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.notifiesCapacity).toBe(false);
    expect(receiver.completeWrite).not.toHaveBeenCalled();
    close();
  });

  it('should_fail_with_overload_when_a_single_framed_batch_cannot_fit', () => {
    const { driver, receiver, posts } = setup(129);

    expect(driver.submit(new Uint8Array(128))).toEqual(Submission.fail(ErrorCode.Overload));
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
    expect(driver.getQueuedBytes()).toBe(0);
    expect(posts).toHaveLength(0);
  });

  it('should_end_transport_with_overload_when_record_exceeds_max_post_bytes', async () => {
    const driver = new HttpDriver({
      url: 'https://example.test',
      downstream: 'long-poll',
      maxPostBytes: 4,
      fetch: () => new Promise<Response>(() => {})
    });
    const { transport, start } = Transport.prepare(driver);
    const user = new UserChannel(transport, { healthCheck: false });

    start();

    await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.Overload));
    expect(user.closeReason).toBe(ErrorCode.Overload);
  });

  it('should_post_immediately_after_reopening_and_ignore_late_responses', async () => {
    const { driver, posts, receiver, close } = setup();

    expect(driver.submit(Uint8Array.of(1))).toBe(Submission.UNTRACKED);
    await Promise.resolve();
    close();

    const next = { receive: vi.fn(), handleDisconnect: vi.fn() };
    const stop = driver.open(next);

    expect(driver.submit(Uint8Array.of(2))).toBe(Submission.UNTRACKED);
    await Promise.resolve();
    expect(posts[1]!.body).toEqual(Uint8Array.of(1, 2));
    posts[0]!.resolve(
      new Response(Uint8Array.of(2, 1, 9), {
        headers: { 'duplex-transport': 'f'.repeat(32), 'content-type': 'application/octet-stream' }
      })
    );
    posts[1]!.resolve(acknowledge());
    await vi.waitFor(() => expect(driver.getQueuedBytes()).toBe(0));
    expect(receiver.receive).not.toHaveBeenCalled();
    expect(next.receive).not.toHaveBeenCalled();
    stop();
  });

  it('should_omit_tracked_completion_and_submission_failure_metrics_on_http_transport', async () => {
    const driver = new HttpDriver({
      url: 'https://example.test',
      downstream: 'long-poll',
      maxPostBytes: 4,
      fetch: () => new Promise<Response>(() => {})
    });
    const { transport, start } = Transport.prepare(driver, {
      metrics: collectTransportMetrics,
      logging: createEventLog({ level: 'warning', capacity: 8 })
    });
    const metrics = getTransportMetrics(transport)!;
    const log = takeLogReader(transport)!;

    new UserChannel(transport, { healthCheck: false });
    start();
    await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.Overload));

    const final = metrics.read();

    expect(final.state).toBe('ended');
    expect(final.endReason).toBe(ErrorCode.Overload);
    expect(final.recordsSubmitted).toBe(1);
    expect(final.recordsCompleted).toBeUndefined();
    expect(final.submissionFailures).toBeUndefined();
    expect(final.failureCategory).toBeUndefined();
    expect(log.endDetails).toEqual({ reason: ErrorCode.Overload, failureCategory: undefined });
  });
});
