import { SampleState } from '@typeport/duplex-transport/observation';
import { FailureCategory } from '@typeport/duplex-transport';
import { once } from 'node:events';
import { PassThrough, Writable } from 'node:stream';

import { describe, expect, it, vi } from 'vitest';
import { ErrorCode, Role } from '@typeport/duplex-core';

import { Relay } from '@typeport/duplex-relay';
import { StreamAttachment, StreamDriver } from '@typeport/duplex-transport-stream';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { LogLevel, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { ClientStreamDriver, clientStreamAttachment } from '../src/index.js';
import { Calculation, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';

describe('Client stream submissions', () => {
  it('should wait for capacity before submitting open and drain only after completion', async () => {
    let finish!: () => void;
    const output = new Writable({
      highWaterMark: 1,
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const driver = StreamDriver.createFromStreams(new PassThrough(), output, [clientStreamAttachment]);
    const submit = vi.spyOn(driver, 'submit');
    const owner = driver.prepare();

    try {
      expect(output.write(Buffer.of(0))).toBe(false);
      new UserChannel(owner.transport, { healthCheck: false });
      owner.start();

      const drained = vi.fn();
      const drain = owner.transport.drain().then(drained);

      await new Promise<void>((resolve) => setImmediate(resolve));
      expect(driver.isWritable).toBe(false);
      expect(submit).not.toHaveBeenCalled();
      expect(drained).not.toHaveBeenCalled();
      finish();
      expect(submit).toHaveBeenCalledOnce();
      expect(driver.isWritable).toBe(false);
      await Promise.resolve();
      expect(drained).not.toHaveBeenCalled();
      finish();
      await drain;
      expect(driver.isWritable).toBe(true);
      expect(owner.transport.endReason).toBeUndefined();
    } finally {
      owner.dispose();
    }
  });

  it('should pause a relay source inside a read until each receipt', async () => {
    const output = new PassThrough();
    const source = ClientStreamDriver.adopt(new PassThrough(), output);
    const input = new PassThrough();
    const owner = StreamDriver.createFromStreams(input, new PassThrough(), [
      StreamAttachment.create(Role.Provider)
    ]).prepare();
    const relay = Relay.attach(owner.transport, Calculation.channelId, Role.Provider);
    const batches: unknown[] = [];

    try {
      new UserChannel(source.transport, { healthCheck: false });
      source.start();
      await source.transport.drain();

      const record = output.read() as Buffer;

      relay.port.onmessage = ({ data }: MessageEvent) => batches.push(data);
      owner.start();
      input.write(Buffer.concat([record, record]));
      await vi.waitFor(() => expect(batches).toHaveLength(1));
      expect(input.isPaused()).toBe(true);
      relay.port.postMessage('duplex:received');
      await vi.waitFor(() => expect(batches).toHaveLength(2));
      expect(input.isPaused()).toBe(true);
      relay.port.postMessage('duplex:received');
      await vi.waitFor(() => expect(input.isPaused()).toBe(false));
      expect(owner.transport.endReason).toBeUndefined();
    } finally {
      relay.port.close();
      owner.dispose();
      source.dispose();
    }
  });

  it('should release paused reads before streams are reused', async () => {
    const input = new PassThrough();
    const output = new PassThrough();
    const driver = StreamDriver.createFromStreams(input, output, [clientStreamAttachment]);
    const firstOwner = driver.prepare();
    const first = firstOwner.transport;
    const resume = vi.spyOn(driver, 'resume');

    new UserChannel(first, { healthCheck: false });
    firstOwner.start();
    await first.drain();
    first.pause();
    first.pause();
    expect(input.isPaused()).toBe(true);
    input.emit('error', new Error('read failed'));
    expect(first.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(resume).toHaveBeenCalledOnce();
    // Flowing without a consumer would discard bytes before the next owner attaches.
    expect(input.isPaused()).toBe(true);

    firstOwner.dispose();
    input.write(Buffer.from([2, 1, 0]));
    await new Promise<void>((resolve) => setImmediate(resolve));

    const secondOwner = ClientStreamDriver.adopt(input, output, { transport: { metrics: collectTransportMetrics } });
    const second = secondOwner.transport;

    new UserChannel(second, { healthCheck: false });
    secondOwner.start();
    second.pause();
    first.resume();
    first.resume();
    expect(input.isPaused()).toBe(true);
    input.write(Buffer.from([2, 1, 0]));
    second.resume();
    await vi.waitFor(() => expect(getTransportMetrics(second)!.read().recordsReceived).toBe(2));
    expect(second.endReason).toBeUndefined();
    input.end();
    secondOwner.dispose();
  });

  it.each([false, true])('should preserve the pending gauge on deferred failure with prior EOF %s', async (eof) => {
    const input = new PassThrough();
    let finish!: (error?: Error | null) => void;
    const output = new Writable({
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const owner = ClientStreamDriver.adopt(input, output, {
      transport: { metrics: collectTransportMetrics, logger: createEventLog() }
    });
    const transport = owner.transport;
    const metrics = getTransportMetrics(transport)!;
    const log = takeLogReader(transport)!;

    new UserChannel(transport, { healthCheck: false });
    owner.start();
    await vi.waitFor(() => expect(metrics.read().submittedRecordPending).toBe(true));
    expect(metrics.read()).toMatchObject({ state: SampleState.Live, submissionFailures: 0 });
    if (eof) {
      const end = once(input, 'end');

      input.end();
      await end;
      expect(metrics.read().state).toBe(SampleState.End);
    }

    const closed = new Promise<void>((resolve) => output.once('close', resolve));

    finish(new Error('broken pipe'));
    await closed;
    expect(metrics.read()).toMatchObject({
      state: SampleState.End,
      endReason: ErrorCode.ConnectionLoss,
      gaugesAtTeardownStart: true,
      submittedRecordPending: true,
      recordsSubmitted: 1,
      recordsCompleted: 0,
      submissionFailures: eof ? 0 : 1,
      failureCategory: eof ? undefined : FailureCategory.Write
    });
    expect(log.endDetails).toEqual({
      reason: ErrorCode.ConnectionLoss,
      failureCategory: eof ? undefined : FailureCategory.Write
    });
  });

  it('should exclude a stream error without a failed write callback', async () => {
    let finish!: () => void;
    const output = new Writable({
      write(_bytes, _encoding, callback) {
        finish = callback;
      }
    });
    const owner = ClientStreamDriver.adopt(new PassThrough(), output, {
      transport: { metrics: collectTransportMetrics }
    });
    const transport = owner.transport;
    const metrics = getTransportMetrics(transport)!;

    new UserChannel(transport, { healthCheck: false });
    owner.start();
    await vi.waitFor(() => expect(metrics.read().submittedRecordPending).toBe(true));
    output.emit('error', new Error('stream interrupted'));
    finish();
    expect(metrics.read()).toMatchObject({
      state: SampleState.End,
      submittedRecordPending: true,
      recordsCompleted: 0,
      submissionFailures: 0,
      failureCategory: undefined
    });
  });

  it('should omit write attribution when output is already closed', async () => {
    const output = new PassThrough();

    output.end();

    const owner = ClientStreamDriver.adopt(new PassThrough(), output, {
      transport: { metrics: collectTransportMetrics, logger: createEventLog() }
    });
    const transport = owner.transport;

    new UserChannel(transport, { healthCheck: false });
    owner.start();
    await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.ConnectionLoss));
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      endReason: ErrorCode.ConnectionLoss,
      recordsSubmitted: 1,
      submissionFailures: 0,
      failureCategory: undefined
    });
    expect(takeLogReader(transport)!.endDetails?.failureCategory).toBeUndefined();
  });

  it('should ignore input before start', () => {
    const input = new PassThrough();
    const owner = ClientStreamDriver.adopt(input, new PassThrough(), {
      transport: { metrics: collectTransportMetrics, logger: createEventLog({ level: LogLevel.Warning, capacity: 8 }) }
    });

    input.write(Buffer.from([0x80, 0x80, 0x80, 0x80, 0x80, 0x80]));
    expect(getTransportMetrics(owner.transport)!.read().state).toBe(SampleState.Live);
    owner.dispose();
  });
});
