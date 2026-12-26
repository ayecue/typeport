import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';
import { Submission } from '@typeport/duplex-transport';
import { RecordStream } from '@typeport/typecast-stream';

import { createProviderDriver as createDriver, encode, stubReceiver } from './support/stream-driver.js';

describe('Stream records', () => {
  it('should_split_a_varuint_and_body_across_reads', () => {
    const input = new PassThrough();
    const receiver = stubReceiver();
    const driver = createDriver(input);
    const batch = Array<number>(128).fill(42);

    driver.open(receiver);
    for (const byte of encode(batch)) input.write(Buffer.of(byte));
    expect(receiver.batches).toEqual([batch]);
    driver.dispose();
  });

  it.each([[0x80], [2, 1]])('should_reject_a_truncated_record_at_eof_%s', (...bytes) => {
    const input = new PassThrough();
    const handleEndOfStream = vi.fn();
    const handleDisconnect = vi.fn();
    const driver = createDriver(input);

    driver.open({ receive() {}, handleDisconnect, handleEndOfStream });
    input.write(Buffer.from(bytes));
    input.emit('end');
    input.emit('close');
    expect(handleEndOfStream).not.toHaveBeenCalled();
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(undefined, 'framing');
    driver.dispose();
  });

  it('should_drain_a_paused_tail_before_reporting_eof', () => {
    const input = new PassThrough();
    const driver = createDriver(input);
    const events: number[] = [];

    driver.open({
      receive(bytes) {
        events.push(bytes[0]!);
        if (events.length !== 1) return;
        driver.pause();
      },
      handleDisconnect: () => events.push(-1),
      handleEndOfStream: () => events.push(0)
    });
    input.write(Buffer.concat([encode([1]), encode([2])]));
    input.emit('end');
    input.emit('close');
    expect(events).toEqual([1]);
    driver.resume();
    driver.resume();
    expect(events).toEqual([1, 2, 0]);
    driver.dispose();
  });

  it('should_stop_inside_a_coalesced_read_and_reject_duplicate_readers', () => {
    const input = new PassThrough();
    const driver = createDriver(input);
    const receive = vi.fn(() => driver.dispose());

    driver.open({ receive, handleDisconnect() {} });
    expect(() => driver.open(stubReceiver())).toThrow();
    input.write(Buffer.concat([encode([1]), encode([2])]));
    expect(receive).toHaveBeenCalledOnce();
    expect(input.listenerCount('data')).toBe(0);
    expect(() => driver.open(stubReceiver())).toThrow();
  });

  it('should_release_borrowed_streams_after_disconnect_and_ignore_stale_unsubscriptions', () => {
    const input = new PassThrough();
    const output = new PassThrough();
    const first = createDriver(input, output);
    const stop = first.open(stubReceiver());

    input.emit('error', new Error('interrupted'));

    const second = createDriver(input, output);
    const receiver = stubReceiver();

    second.open(receiver);
    stop();
    first.dispose();
    expect(() => createDriver(input, output)).toThrow();
    input.write(encode([2]));
    expect(receiver.batches).toEqual([[2]]);
    second.dispose();
  });

  it('should_balance_a_pause_when_the_caller_still_consumes_borrowed_input', () => {
    const input = new PassThrough();
    const consume = vi.fn();
    const driver = createDriver(input);

    input.on('data', consume);
    driver.open(stubReceiver());
    driver.pause();
    driver.dispose();
    expect(input.isPaused()).toBe(false);
    input.write(Buffer.of(42));
    expect(consume).toHaveBeenCalledOnce();
    input.destroy();
  });

  it('should_preserve_receiver_errors', () => {
    const input = new PassThrough();
    const driver = createDriver(input);
    const error = new Error('receiver failed');
    const handleDisconnect = vi.fn();

    driver.open({
      receive() {
        throw error;
      },
      handleDisconnect
    });
    expect(() => input.write(encode([1]))).toThrow(error);
    expect(handleDisconnect).not.toHaveBeenCalled();
    driver.dispose();
  });

  it('should_refuse_without_retrying_when_full_and_separate_drain_from_completion', () => {
    const written: number[][] = [];
    let finish!: () => void;
    const output = new Writable({
      highWaterMark: 1,
      write(bytes, _encoding, callback) {
        written.push([...bytes]);
        finish = callback;
      }
    });
    const driver = createDriver(new PassThrough(), output);
    const resumeWrites = vi.fn();
    const completeWrite = vi.fn();

    driver.open({ ...stubReceiver(), resumeWrites, completeWrite });
    expect(driver.submit(Uint8Array.of(7), 12)).toBe(Submission.PENDING);
    expect(driver.isWritable).toBe(false);
    expect(driver.notifiesCapacity).toBe(true);
    expect(driver.submit(Uint8Array.of(8), 13)).toEqual(Submission.fail(ErrorCode.Overload));
    output.emit('drain');
    expect(driver.isWritable).toBe(false);
    expect(resumeWrites).toHaveBeenCalledOnce();
    expect(completeWrite).not.toHaveBeenCalled();
    finish();
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(12);
    expect(driver.isWritable).toBe(true);
    expect(written).toEqual([[1, 7]]);
    expect(driver.getQueuedBytes()).toBe(0);
    driver.dispose();
  });

  it('should_wait_for_drain_even_when_the_callback_completes_first', () => {
    const output = new PassThrough();
    const driver = createDriver(new PassThrough(), output);
    const resumeWrites = vi.fn();
    let finish!: () => void;

    output.write = vi.fn((_bytes: Uint8Array, callback: () => void) => {
      finish = callback;

      return false;
    }) as unknown as typeof output.write;
    expect(driver.isWritable).toBe(false);
    driver.open({ ...stubReceiver(), resumeWrites });
    expect(driver.submit(Uint8Array.of(1), 1)).toBe(Submission.PENDING);
    finish();
    expect(driver.isWritable).toBe(false);
    expect(driver.submit(Uint8Array.of(2), 2)).toEqual(Submission.fail(ErrorCode.Overload));
    output.emit('drain');
    expect(resumeWrites).toHaveBeenCalledOnce();
    expect(driver.isWritable).toBe(true);
    expect(output.write).toHaveBeenCalledOnce();
    driver.dispose();
    expect(driver.isWritable).toBe(false);
  });

  it('should_reject_a_record_above_the_hard_limit_without_writing_a_prefix', () => {
    const output = new PassThrough();
    const write = vi.spyOn(output, 'write');
    const driver = createDriver(new PassThrough(), output);

    driver.open(stubReceiver());
    expect(driver.submit(new Uint8Array(RecordStream.DEFAULT_MAX_RECORD_BYTES + 1), 1)).toEqual(
      Submission.fail(ErrorCode.Overload)
    );
    expect(write).not.toHaveBeenCalled();
    driver.dispose();
  });

  it('should_discard_inline_success_if_the_write_then_throws', () => {
    const output = new PassThrough();
    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();

    output.write = ((_bytes: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      callback?.();
      throw new Error('failed after callback');
    }) as typeof output.write;
    driver.open({ ...stubReceiver(), completeWrite });
    expect(driver.submit(Uint8Array.of(1), 1)).toEqual(Submission.fail(ErrorCode.ConnectionLoss, 'write'));
    expect(completeWrite).not.toHaveBeenCalled();
    driver.dispose();
    expect(output.listenerCount('error')).toBe(0);
  });

  it('should_ignore_duplicate_and_late_receipts', () => {
    const output = new PassThrough();
    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();
    let finish!: () => void;

    output.write = ((_bytes: Uint8Array, callback: () => void) => {
      finish = callback;

      return true;
    }) as typeof output.write;
    driver.open({ ...stubReceiver(), completeWrite });
    driver.submit(Uint8Array.of(1), 5);
    finish();
    finish();
    driver.submit(Uint8Array.of(2), 6);
    driver.dispose();
    finish();
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(5);
    expect(output.listenerCount('error')).toBe(0);
  });
});
