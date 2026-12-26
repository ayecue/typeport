import { afterEach, describe, expect, it, vi } from 'vitest';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import { Submission, Transport, WriteCompletion } from '@typeport/duplex-transport';

import { serveCalculator } from './support/calculator.js';
import { setup } from './support/session.js';

afterEach(() => {
  vi.useRealTimers();
});

describe('HttpDriver', () => {
  it('should_advertise_persistent_provider_capabilities_and_untracked_writes', () => {
    const { driver } = setup();

    expect(driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);
    expect(driver.writeCompletion).toBe(WriteCompletion.Untracked);
    expect(driver.transport).toBe('http');
  });

  it('should_block_writes_until_open_then_report_record_capacity', () => {
    const { session, driver, receiver } = setup();

    expect([driver.isWritable, driver.notifiesCapacity]).toEqual([false, false]);
    driver.open(receiver);
    expect([driver.isWritable, driver.notifiesCapacity]).toEqual([true, false]);

    const batch = new Uint8Array(13 * 1024 * 1024);

    expect(driver.submit(batch)).toBe(Submission.UNTRACKED);
    expect(driver.getQueuedBytes()).toBeGreaterThan(batch.byteLength);
    expect([driver.isWritable, driver.notifiesCapacity]).toEqual([true, true]);

    const { available, limit } = driver.recordCapacity!;

    expect(available).toBe(limit - driver.getQueuedBytes());
    session.recordHandoff(1n);
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.recordCapacity).toEqual({ available, limit });
    session.acknowledge(1n);
    expect(driver.recordCapacity).toEqual({ available: limit, limit });
    expect(driver.notifiesCapacity).toBe(false);
    expect(receiver.resumeWrites).toHaveBeenCalledTimes(2);
  });

  it('should_reject_oversized_records_with_overload', () => {
    const { driver, receiver } = setup(4);

    driver.open(receiver);
    expect(driver.recordCapacity).toEqual({ available: 2, limit: 2 });
    expect(driver.submit(Uint8Array.of(1, 2, 3))).toEqual(Submission.fail(ErrorCode.Overload));
    expect(driver.getQueuedBytes()).toBe(0);
    driver.dispose();
    expect(receiver.handleDisconnect).toHaveBeenCalledTimes(1);
    expect(driver.submit(Uint8Array.of(1))).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    expect(() => driver.open(receiver)).toThrow(TypeError);
  });
});

describe('a prepared transport', () => {
  it('should_defer_output_until_transport_start', async () => {
    const { session, driver } = setup();
    const prepared = Transport.prepare(driver);

    serveCalculator(prepared.transport);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(session.backlog.lastSequence).toBe(0n);
    prepared.start();
    await vi.waitFor(() => expect(session.backlog.lastSequence).toBe(1n));
    prepared.dispose();
    expect(prepared.transport.endReason).toBe(ErrorCode.ClosedChannel);
    expect(session.isEnded).toBe(true);
  });

  it('should_release_unstarted_transports', () => {
    const { session, driver } = setup();
    const prepared = Transport.prepare(driver);

    prepared.dispose();
    expect(() => prepared.start()).toThrow(TypeError);
    expect(session.isEnded).toBe(true);
    expect(prepared.transport.endReason).toBe(ErrorCode.ClosedChannel);
  });

  it('should_end_the_transport_with_overload_when_a_record_can_never_fit', async () => {
    const { session, driver } = setup(4);
    const prepared = Transport.prepare(driver);

    serveCalculator(prepared.transport);
    prepared.start();
    await vi.waitFor(() => expect(prepared.transport.endReason).toBe(ErrorCode.Overload));
    expect(session.isEnded).toBe(true);
  });
});

describe('Session', () => {
  it('should_exclude_records_delivered_by_post_from_polls', async () => {
    const { session } = setup();
    const { signal } = new AbortController();

    session.send(Uint8Array.of(1));
    expect(session.takeResponse(0n)).toEqual(Uint8Array.of(2, 1, 1));
    expect(await session.waitForPoll(0n, 5, signal)).toBe(1n);
    session.beginPost(0n)();
    expect(await session.waitForPoll(0n, 5, signal)).toBe(0n);
  });

  it('should_hold_polls_during_post_handling', async () => {
    const { session } = setup();
    const endPost = session.beginPost(0n);
    const finish = vi.fn();

    session.send(Uint8Array.of(1));

    const poll = session.waitForPoll(0n, 60_000, new AbortController().signal).then(finish);

    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(finish).not.toHaveBeenCalled();
    endPost();
    await poll;
    expect(finish).toHaveBeenCalledWith(0n);
  });

  it('should_return_polls_early_when_post_records_block_writes', async () => {
    const { session } = setup();
    const { signal } = new AbortController();

    session.send(new Uint8Array(13 * 1024 * 1024));
    session.takeResponse(0n);
    expect(await session.waitForPoll(0n, 60_000, signal)).toBe(1n);

    // The next poll can also precede the response of the POST. Polls must not repeat without a delay.
    const start = performance.now();

    expect(await session.waitForPoll(0n, 60_000, signal)).toBe(1n);
    expect(performance.now() - start).toBeGreaterThan(50);
  });

  it('should_return_polls_early_at_any_capacity_only_while_post_records_are_retained', async () => {
    const { session } = setup(64);
    const { signal } = new AbortController();

    session.send(Uint8Array.of(1));
    session.takeResponse(0n);

    const start = performance.now();

    expect(await session.waitForPoll(0n, 60_000, signal)).toBe(1n);
    expect(performance.now() - start).toBeLessThan(5_000);
    session.acknowledge(1n);

    const finish = vi.fn();
    const poll = session.waitForPoll(1n, 60_000, signal).then(finish);

    await new Promise((resolve) => setTimeout(resolve, 250));
    expect(finish).not.toHaveBeenCalled();
    session.send(Uint8Array.of(2));
    await poll;
    expect(finish).toHaveBeenCalledWith(1n);
  });

  it('should_allow_poll_responses_while_a_paused_transport_holds_a_post', async () => {
    const { session, driver } = setup();
    const endPost = session.beginPost(0n);
    const finish = vi.fn();

    session.send(Uint8Array.of(1));

    const poll = session.waitForPoll(0n, 60_000, new AbortController().signal).then(finish);

    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(finish).not.toHaveBeenCalled();
    driver.pause();
    await poll;
    expect(finish).toHaveBeenCalledWith(0n);
    endPost();
  });

  it('should_wake_an_idle_stream_when_a_post_blocks_its_acknowledgement', async () => {
    const { session, driver } = setup();
    const { signal } = new AbortController();

    driver.pause();
    session.send(Uint8Array.of(1));
    session.recordHandoff(1n);
    expect(session.shouldReleaseStream(1n)).toBe(false);

    const idle = session.waitForRecords(1n, 60_000, signal);
    const endPost = session.beginPost(0n);

    // An empty acknowledgement POST never needs the read gate.
    expect(session.shouldReleaseStream(1n)).toBe(false);

    const reading = session.waitForReading(signal);

    await idle;
    expect(session.shouldReleaseStream(1n)).toBe(true);
    session.acknowledge(1n);
    expect(session.shouldReleaseStream(1n)).toBe(false);
    driver.resume();
    await reading;
    endPost();
    session.send(Uint8Array.of(2));
    session.recordHandoff(2n);
    expect(session.shouldReleaseStream(2n)).toBe(false);
  });

  it('should_expire_only_without_active_requests', () => {
    vi.useFakeTimers();

    const { session } = setup();
    const endRequest = session.beginRequest();

    vi.advanceTimersByTime(5_000);
    expect(session.isExpired(1_000)).toBe(false);
    endRequest();
    expect(session.isExpired(1_000)).toBe(false);
    vi.advanceTimersByTime(1_001);
    expect(session.isExpired(1_000)).toBe(true);
  });

  it('should_dispose_the_scope_once_after_channel_cleanup', async () => {
    const { session, driver } = setup();
    const { transport, start } = Transport.prepare(driver);
    const reasons: unknown[] = [];

    session.retain({ dispose: () => reasons.push(transport.endReason) });
    start();
    session.disconnect();
    session.finish();
    await Promise.resolve();
    expect(reasons).toEqual([ErrorCode.ConnectionLoss]);

    const late = vi.fn();

    session.retain({ dispose: late });
    await Promise.resolve();
    expect(late).toHaveBeenCalledTimes(1);
  });
});
