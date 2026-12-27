import { describe, expect, it } from 'vitest';

import { ErrorCode, Requirement, Violation } from '@typeport/duplex-core';

import { ChannelError, ChannelErrorKind } from '../src/errors/channel.js';
import { Fifo } from '../src/fifo.js';

describe('Fifo', () => {
  it('should support peek, list, shift compaction past 32 items and drain', () => {
    const queue = new Fifo<number>();

    expect(queue.size).toBe(0);
    expect(queue.peek()).toBeUndefined();
    expect(queue.shift()).toBeUndefined();
    expect(queue.list()).toEqual([]);

    for (let i = 0; i < 80; i++) queue.push(i);
    expect(queue.size).toBe(80);
    expect(queue.peek()).toBe(0);

    // Shift past compaction threshold (head >= 32 and head * 2 >= length)
    const shifted: number[] = [];

    for (let i = 0; i < 45; i++) shifted.push(queue.shift()!);
    expect(shifted).toEqual(Array.from({ length: 45 }, (_, i) => i));
    expect(queue.size).toBe(35);
    expect(queue.peek()).toBe(45);
    expect(queue.list()).toEqual(Array.from({ length: 35 }, (_, i) => i + 45));

    const drained = queue.drain();

    expect(drained).toEqual(Array.from({ length: 35 }, (_, i) => i + 45));
    expect(queue.size).toBe(0);
    expect(queue.peek()).toBeUndefined();
    expect(queue.shift()).toBeUndefined();
  });
});

describe('ChannelError', () => {
  it('should describe every ErrorCode and classify overload rejections', () => {
    const codes = [
      ErrorCode.ClosedChannel,
      ErrorCode.Timeout,
      ErrorCode.VersionMismatch,
      ErrorCode.Busy,
      ErrorCode.ConnectionLoss,
      ErrorCode.Panic,
      ErrorCode.UnhandledMessage,
      ErrorCode.DroppedMessage,
      ErrorCode.HandlerFailure,
      ErrorCode.MalformedMessage,
      ErrorCode.UnsupportedVersion,
      ErrorCode.Denial,
      ErrorCode.Cancellation,
      ErrorCode.Insecure,
      ErrorCode.Overload,
      ErrorCode.Invalid
    ];

    for (const code of codes) {
      const description = ChannelError.describe(code);

      expect(typeof description).toBe('string');
      expect(description.length).toBeGreaterThan(0);
    }

    expect(ChannelError.isOverloadRejection(ChannelError.reject(ErrorCode.Overload))).toBe(true);
    expect(ChannelError.isOverloadRejection(ChannelError.reject(ErrorCode.Busy))).toBe(false);
    expect(ChannelError.isOverloadRejection(ChannelError.createChannelEnd(ErrorCode.Overload))).toBe(false);
    expect(ChannelError.isOverloadRejection(new Error('other'))).toBe(false);

    const failure = ChannelError.fail('bad');

    expect(failure.kind).toBe(ChannelErrorKind.Failure);
    expect(failure.code).toBeUndefined();
    expect(failure.failure).toBe('bad');

    const unavailable = ChannelError.createUnavailable();

    expect(unavailable.kind).toBe(ChannelErrorKind.Unavailable);
    expect(unavailable.code).toBe(ErrorCode.UnsupportedVersion);

    const invalid = ChannelError.createInvalid(new Violation({ requirement: Requirement.Minimum, path: [0] }));

    expect(invalid.kind).toBe(ChannelErrorKind.Invalid);
    expect(invalid.code).toBe(ErrorCode.Invalid);
    expect(invalid.violation?.path).toEqual([0]);
  });
});
