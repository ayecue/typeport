import { once } from 'node:events';
import { createConnection, createServer, Socket } from 'node:net';
import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';
import { Submission, WriteCompletion, type FailureCategory } from '@typeport/duplex-transport';
import { handleError } from '@typeport/handle-error';

import { StreamDriver } from '../src/index.js';
import { captureReportedErrors } from '../../duplex-transport/test/support/reported-errors.js';
import {
  clientAttachments as attachments,
  createClientDriver as createDriver,
  encode,
  stubReceiver
} from './support/stream-driver.js';

describe('StreamDriver', () => {
  it.each([true, false])('should_release_output_listeners_after_read_eof_write_failure_%s', async (fail) => {
    const input = new PassThrough();
    let finish!: (error?: Error | null) => void;
    const output = new Writable({
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const driver = createDriver(input, output);
    let disconnects = 0;
    const detach = driver.open({
      receive() {},
      handleDisconnect() {
        disconnects++;
        detach();
      }
    });
    const end = once(input, 'end');

    driver.submit(new Uint8Array([0]), 1);
    input.end();
    await end;
    expect(disconnects).toBe(1);
    expect(output.listenerCount('error')).toBe(1);
    if (fail) {
      const closed = new Promise<void>((resolve) => output.once('close', resolve));

      finish(new Error('broken pipe'));
      await closed;
    } else finish();
    expect(disconnects).toBe(1);
    expect(output.listenerCount('error')).toBe(0);
    expect(output.listenerCount('close')).toBe(0);
  });

  it('should_disconnect_once_on_a_failed_write', async () => {
    const output = new Writable({
      write(_bytes, _encoding, callback) {
        callback(new Error('broken pipe'));
      }
    });
    const driver = createDriver(new PassThrough(), output);
    let disconnects = 0;
    const detach = driver.open({
      receive() {},
      handleDisconnect() {
        disconnects++;
        detach();
      }
    });
    const closed = new Promise<void>((resolve) => output.once('close', resolve));

    driver.submit(new Uint8Array([0]), 1);
    await closed;
    expect(disconnects).toBe(1);
  });

  it('should_preserve_retained_split_batches_during_buffer_reuse', () => {
    const input = new PassThrough();
    const records: Uint8Array[] = [];

    createDriver(input, new PassThrough()).open({
      receive: (batch) => records.push(batch),
      receiveReusable(batch) {
        records.push(batch);

        return records.length === 1;
      },
      handleDisconnect: () => {
        throw new Error('unexpected disconnect');
      }
    });
    for (const byte of [1, 2, 3]) {
      input.write(Buffer.from([2, byte]));
      input.write(Buffer.from([byte]));
    }

    expect(records[0]).toBe(records[1]);
    expect(records[1]).not.toBe(records[2]);
    expect([...records[1]!]).toEqual([2, 2]);
    expect([...records[2]!]).toEqual([3, 3]);
  });

  it('should_preserve_socket_framing_and_outer_cork_state', async () => {
    const server = createServer();

    server.listen(0, '127.0.0.1');
    await once(server, 'listening');

    const address = server.address();

    if (!address || typeof address === 'string') throw new Error('expected a TCP address');

    const connected = once(server, 'connection');
    const receiver = createConnection(address.port, '127.0.0.1');
    const [sender] = (await connected) as [Socket];
    const driver = StreamDriver.createFromTcp(sender, attachments);
    const large = Buffer.alloc(128 * 1024, 17);
    const batches: Buffer[] = [];

    try {
      const received = new Promise<void>((resolve, reject) => {
        StreamDriver.createFromTcp(receiver, attachments).open({
          receive(batch) {
            batches.push(Buffer.from(batch));
            if (batches.length !== 3) return;
            resolve();
          },
          handleDisconnect: () => reject(new Error('unexpected disconnect'))
        });
      });

      driver.open(stubReceiver());
      sender.cork();
      expect(driver.submit(Uint8Array.of(1), 1)).toBe(Submission.PENDING);
      expect(driver.submit(large, 2)).toBe(Submission.PENDING);
      expect(sender.writableCorked).toBe(1);
      expect(driver.getQueuedBytes()).toBe(large.length + 5);
      expect(driver.isWritable).toBe(false);

      const drained = once(sender, 'drain');

      sender.uncork();
      await drained;
      expect(driver.isWritable).toBe(true);
      expect(driver.submit(Uint8Array.of(2), 3)).toBe(Submission.PENDING);
      await received;
      expect(batches).toEqual([Buffer.from([1]), large, Buffer.from([2])]);
    } finally {
      sender.destroy();
      receiver.destroy();
      server.close();
    }
  });

  it('should_prefix_batches_with_their_lengths', () => {
    const writtenStream = new PassThrough();
    const driver = createDriver(new PassThrough(), writtenStream);

    driver.open(stubReceiver());
    driver.submit(new Uint8Array([7, 8]), 1);
    expect([...(writtenStream.read() as Uint8Array)]).toEqual([2, 7, 8]);
  });

  it('should_frame_records_across_the_one_byte_length_boundary', () => {
    const output = new PassThrough();
    const driver = createDriver(new PassThrough(), output);

    driver.open(stubReceiver());
    for (const size of [0, 1, 127, 128, 127]) {
      const batch = new Uint8Array(size + 2).fill(7).subarray(1, size + 1);

      driver.submit(batch, 1);

      const record = output.read() as Uint8Array;
      const header = size < 128 ? [size] : [128, 1];

      expect([...record]).toEqual([...header, ...batch]);
      record.fill(0);
    }
  });

  it('should_report_pending_bytes', () => {
    const stalledStream = new Writable({ write: () => {} });
    const driver = createDriver(new PassThrough(), stalledStream);

    driver.open(stubReceiver());
    driver.submit(new Uint8Array([7, 8]), 1);
    driver.submit(new Uint8Array([9]), 2);
    expect(driver.getQueuedBytes()).toBe(5);
  });

  it('should_identify_the_underlying_transport', () => {
    const transports = [
      createDriver(new PassThrough(), new PassThrough()),
      StreamDriver.createFromTcp(new Socket(), attachments)
    ].map((driver) => driver.transport);

    expect(transports).toEqual(['stream', 'tcp']);
  });

  it('should_reassemble_split_batches', () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();

    createDriver(readable, new PassThrough()).open(receiver);

    const bytes = Buffer.concat([encode([1, 2, 3]), encode([4])]);

    readable.write(bytes.subarray(0, 5));
    readable.write(bytes.subarray(5));
    expect(receiver.batches).toEqual([[1, 2, 3], [4]]);
  });

  it('should_resume_buffered_records_in_order', () => {
    const readable = new PassThrough();
    const driver = createDriver(readable, new PassThrough());
    const received: number[] = [];

    driver.open({
      receive(bytes) {
        received.push(bytes[0]!);
        driver.pause();
      },
      handleDisconnect() {
        throw new Error('unexpected disconnect');
      }
    });
    readable.write(Buffer.concat([encode([1]), encode([2]), encode([3])]));
    expect(received).toEqual([1]);
    driver.resume();
    expect(received).toEqual([1, 2]);
    driver.resume();
    expect(received).toEqual([1, 2, 3]);
  });

  it('should_signal_eof', async () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();

    createDriver(readable, new PassThrough()).open(receiver);
    readable.resume();
    readable.end();
    await new Promise((resolve) => readable.once('end', resolve));
    expect(receiver.disconnections).toBe(1);
  });

  it('should_stop_delivery_on_close', () => {
    const readable = new PassThrough();
    const receiver = stubReceiver();
    const stop = createDriver(readable, new PassThrough()).open(receiver);

    stop();
    readable.write(encode([1]));
    expect(receiver.batches).toEqual([]);
  });

  it('should_declare_tracked_completion_and_pass_sequence_on_deferred_callback', () => {
    let finish!: (error?: Error | null) => void;
    const output = new Writable({
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();

    driver.open({ receive() {}, handleDisconnect() {}, completeWrite });
    expect(driver.writeCompletion).toBe(WriteCompletion.Tracked);
    expect(driver.submit(Uint8Array.of(1), 42)).toBe(Submission.PENDING);
    expect(completeWrite).not.toHaveBeenCalled();
    finish();
    expect(completeWrite).toHaveBeenCalledWith(42);
  });

  it('should_return_complete_when_write_callback_runs_inline', () => {
    const output = new PassThrough();
    const write = output.write.bind(output);

    output.write = ((chunk: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      const result = write(chunk);

      callback?.(null);

      return result;
    }) as typeof output.write;

    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();

    driver.open({ receive() {}, handleDisconnect() {}, completeWrite });
    expect(driver.submit(Uint8Array.of(1, 2), 7)).toBe(Submission.COMPLETE);
    expect(completeWrite).not.toHaveBeenCalled();
  });

  it('should_return_complete_when_uncork_runs_callback_inline', () => {
    const socket = new Socket();
    let pendingCallback: ((error?: Error | null) => void) | undefined;

    Object.defineProperty(socket, 'writable', { value: true });
    socket.cork = () => {};

    socket.write = ((_chunk: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      if (callback !== undefined) pendingCallback = callback;

      return true;
    }) as typeof socket.write;
    socket.uncork = () => {
      pendingCallback?.(null);
      pendingCallback = undefined;
    };

    const driver = createDriver(new PassThrough(), socket);
    const completeWrite = vi.fn();

    driver.open({ receive() {}, handleDisconnect() {}, completeWrite });
    expect(driver.submit(new Uint8Array(Buffer.poolSize), 9)).toBe(Submission.COMPLETE);
    expect(completeWrite).not.toHaveBeenCalled();
  });

  it('should_keep_a_borrowed_socket_leased_if_uncork_throws_after_accepting_the_record', () => {
    const socket = new Socket();
    const completeWrite = vi.fn();
    let finish!: () => void;

    socket.write = ((_bytes: Uint8Array, callback?: () => void) => {
      if (callback) finish = callback;

      return true;
    }) as typeof socket.write;
    socket.uncork = () => {
      throw new Error('uncork failed');
    };

    const driver = StreamDriver.createFromTcp(socket, attachments);

    driver.open({ ...stubReceiver(), completeWrite });
    expect(driver.submit(new Uint8Array(Buffer.poolSize), 9)).toEqual(
      Submission.fail(ErrorCode.ConnectionLoss, 'write')
    );
    driver.dispose();
    expect(() => StreamDriver.createFromTcp(socket, attachments)).toThrow('Stream already in use');
    finish();
    expect(completeWrite).not.toHaveBeenCalled();
    StreamDriver.createFromTcp(socket, attachments).dispose();
    socket.destroy();
  });

  it('should_attempt_both_owned_streams_and_preserve_the_first_cleanup_failure', () => {
    const input = new PassThrough();
    const output = new PassThrough();
    const first = new Error('input shutdown failed');
    const second = new Error('output shutdown failed');
    const driver = StreamDriver.createFromStreams(input, output, attachments, true);
    const report = vi.fn(() => true);

    handleError.add(driver, report);
    vi.spyOn(input, 'destroy').mockImplementation(() => {
      throw first;
    });

    const destroy = vi.spyOn(output, 'destroy').mockImplementation(() => {
      throw second;
    });

    expect(() => driver.dispose()).toThrow(first);
    driver.dispose();
    expect(destroy).toHaveBeenCalledOnce();
    expect(report).toHaveBeenCalledExactlyOnceWith(second);
  });

  it('should_preserve_setup_failure_when_owned_socket_cleanup_also_throws', () => {
    const socket = new Socket();
    const first = new Error('socket setup failed');
    const second = new Error('socket cleanup failed');
    const driver = StreamDriver.createFromTcp(socket, attachments, true);
    const report = vi.fn(() => true);

    handleError.add(driver, report);
    vi.spyOn(socket, 'setNoDelay').mockImplementation(() => {
      throw first;
    });

    const destroy = vi.spyOn(socket, 'destroy').mockImplementation(() => {
      throw second;
    });

    expect(() => driver.open(stubReceiver())).toThrow(first);
    expect(destroy).toHaveBeenCalledOnce();
    expect(report).toHaveBeenCalledExactlyOnceWith(second);
  });

  it.each([false, true])('should_report_cleanup_failure_without_suppressing_a_read_disconnect_%s', (throws) => {
    const input = new PassThrough();
    const driver = StreamDriver.createFromStreams(input, new PassThrough(), attachments, true);
    const failure = new Error('input shutdown failed');
    const handlerError = new Error('driver handler failed');
    const { reportedErrors } = captureReportedErrors(handlerError);
    const report = vi.fn(() => {
      if (throws) throw handlerError;

      return true;
    });
    const handleDisconnect = vi.fn();

    handleError.add(driver, report);
    driver.open({ ...stubReceiver(), handleDisconnect });
    vi.spyOn(input, 'destroy').mockImplementation(() => {
      throw failure;
    });
    input.emit('error', new Error('read failed'));
    driver.dispose();
    expect(report).toHaveBeenCalledExactlyOnceWith(failure);
    expect(reportedErrors).toEqual(throws ? [handlerError] : []);
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(undefined, 'read');
  });

  it('should_return_failure_when_write_callback_fails_inline_or_throws', () => {
    const failing = new PassThrough();

    failing.write = ((_chunk: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      callback?.(new Error('inline failure'));

      return false;
    }) as typeof failing.write;

    const failingDriver = createDriver(new PassThrough(), failing);
    const handleDisconnect = vi.fn();
    const completeWrite = vi.fn();

    failingDriver.open({ receive() {}, handleDisconnect, completeWrite });
    expect(failingDriver.submit(Uint8Array.of(1), 3)).toEqual(Submission.fail(ErrorCode.ConnectionLoss, 'write'));
    expect(handleDisconnect).not.toHaveBeenCalled();
    expect(completeWrite).not.toHaveBeenCalled();

    const throwing = new PassThrough();

    throwing.write = ((): boolean => {
      throw new Error('sync throw');
    }) as typeof throwing.write;

    const throwingDriver = createDriver(new PassThrough(), throwing);

    throwingDriver.open({ receive() {}, handleDisconnect, completeWrite });
    expect(throwingDriver.submit(Uint8Array.of(1), 4)).toEqual(Submission.fail(ErrorCode.ConnectionLoss, 'write'));
    expect(handleDisconnect).not.toHaveBeenCalled();
  });

  it('should_not_complete_when_disconnected_during_submission', () => {
    const output = new PassThrough();
    let finish: ((error?: Error | null) => void) | undefined;
    const driver = createDriver(new PassThrough(), output);
    const completeWrite = vi.fn();
    let disconnects = 0;
    const detach = driver.open({
      receive() {},
      completeWrite,
      handleDisconnect() {
        disconnects++;
        detach();
      }
    });

    output.write = ((_chunk: Uint8Array, callback?: (error?: Error | null) => void): boolean => {
      finish = callback;
      output.emit('close');

      return true;
    }) as typeof output.write;

    expect(driver.submit(Uint8Array.of(1), 11)).toBe(Submission.PENDING);
    expect(disconnects).toBe(1);
    finish?.(null);
    expect(completeWrite).not.toHaveBeenCalled();
  });

  it('should_report_framing_read_and_write_failure_categories_and_distinguish_close', async () => {
    let finishWrite!: (error?: Error | null) => void;
    const deferredOutput = new Writable({
      write(_bytes, _encoding, callback) {
        finishWrite = callback;
      }
    });
    const deferredDriver = createDriver(new PassThrough(), deferredOutput);
    const categories: (FailureCategory | undefined)[] = [];
    const detach = deferredDriver.open({
      receive() {},
      handleDisconnect(_reason, category) {
        categories.push(category);
        detach();
      }
    });

    expect(deferredDriver.submit(Uint8Array.of(1), 1)).toBe(Submission.PENDING);
    finishWrite(new Error('async write fail'));
    expect(categories).toEqual(['write']);

    const closeOutput = new PassThrough();
    const closeCategories: (FailureCategory | undefined)[] = [];

    createDriver(new PassThrough(), closeOutput).open({
      receive() {},
      handleDisconnect(_reason, category) {
        closeCategories.push(category);
      }
    });

    const closed = once(closeOutput, 'close');

    closeOutput.destroy();
    await closed;
    expect(closeCategories).toEqual([undefined]);

    const errorInput = new PassThrough();
    const readCategories: (FailureCategory | undefined)[] = [];

    createDriver(errorInput, new PassThrough()).open({
      receive() {},
      handleDisconnect(_reason, category) {
        readCategories.push(category);
      }
    });
    errorInput.emit('error', new Error('read failure'));
    expect(readCategories).toEqual(['read']);

    const framingInput = new PassThrough();
    const framingCategories: (FailureCategory | undefined)[] = [];

    createDriver(framingInput, new PassThrough()).open({
      receive() {},
      handleDisconnect(_reason, category) {
        framingCategories.push(category);
      }
    });
    framingInput.write(Buffer.from([0x80, 0x80, 0x80, 0x80, 0x80, 0x80]));
    expect(framingCategories).toEqual(['framing']);
  });
});
