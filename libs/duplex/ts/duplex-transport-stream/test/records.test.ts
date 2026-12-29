import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory, Submission } from '@typeport/duplex-transport';
import { RecordStream } from '@typeport/typecast-stream';

import { createProviderDriver as createDriver, encode, stubReceiver } from './support/stream-driver.js';

describe('Stream records', () => {
  it('should split a varuint and body across reads', () => {
    const input = new PassThrough();
    const receiver = stubReceiver();
    const driver = createDriver(input);
    const batch = Array<number>(128).fill(42);

    driver.open(receiver);
    for (const byte of encode(batch)) input.write(Buffer.of(byte));
    expect(receiver.batches).toEqual([batch]);
    driver.dispose();
  });

  it.each([[0x80], [2, 1]])('should reject a truncated record at EOF %s', (...bytes) => {
    const input = new PassThrough();
    const handleEndOfStream = vi.fn();
    const handleDisconnect = vi.fn();
    const driver = createDriver(input);

    driver.open({ receive() {}, handleDisconnect, handleEndOfStream });
    input.write(Buffer.from(bytes));
    input.emit('end');
    input.emit('close');
    expect(handleEndOfStream).not.toHaveBeenCalled();
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(undefined, FailureCategory.Framing);
    driver.dispose();
  });

  it('should drain a paused tail before reporting EOF', () => {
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

  it('should stop inside a coalesced read and reject duplicate readers', () => {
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

  it('should release borrowed streams after disconnect and ignore stale unsubscriptions', () => {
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

  it('should balance a pause when the caller still consumes borrowed input', () => {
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

  it('should preserve receiver errors', () => {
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

  it('should refuse without retrying when full and separate drain from completion', () => {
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

  it('should wait for drain even when the callback completes first', () => {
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

  it('should reject a record above the hard limit without writing a prefix', () => {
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

  it('should discard inline success if the write then throws', () => {
    const output = new PassThrough();
    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();

    output.write = ((_bytes: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      callback?.();
      throw new Error('failed after callback');
    }) as typeof output.write;
    driver.open({ ...stubReceiver(), completeWrite });
    expect(driver.submit(Uint8Array.of(1), 1)).toEqual(
      Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write)
    );
    expect(completeWrite).not.toHaveBeenCalled();
    driver.dispose();
    expect(output.listenerCount('error')).toBe(0);
  });

  it('should ignore duplicate and late receipts', () => {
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
