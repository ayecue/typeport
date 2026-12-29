import { LogLevel } from '../src/event.js';
import { HandshakeState } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { attachLog } from './support/log.js';

describe('event log ring buffer and reading', () => {
  it('should overwrite the oldest unread slots at capacity and report lost events', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning, capacity: 3 });
    const route = sink.createRoute('calc', Role.Client);
    const codes = [ErrorCode.Busy, ErrorCode.Panic, ErrorCode.Timeout, ErrorCode.Overload, ErrorCode.Insecure];

    for (const reason of codes) route.recordChannelClosure(reason, true);

    expect(reader.unreadCount).toBe(3);
    expect(reader.lostEvents).toBe(2);
    expect(reader.read().map((event) => [event.sequence, event.reason])).toEqual([
      [3, ErrorCode.Timeout],
      [4, ErrorCode.Overload],
      [5, ErrorCode.Insecure]
    ]);
    expect(reader.unreadCount).toBe(0);
  });

  it('should preserve fifo order across partial reads slot reuse and wraparound', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning, capacity: 3 });
    const route = sink.createRoute('calc', Role.Client);
    const record = (reason: ErrorCode) => route.recordChannelClosure(reason, true);

    record(ErrorCode.Busy);
    record(ErrorCode.Panic);
    record(ErrorCode.Timeout);

    const firstTwo = reader.read(2);

    expect(firstTwo.map((event) => event.reason)).toEqual([ErrorCode.Busy, ErrorCode.Panic]);
    expect(reader.unreadCount).toBe(1);
    expect(reader.lostEvents).toBe(0);

    record(ErrorCode.Overload);
    record(ErrorCode.Insecure);

    expect(reader.unreadCount).toBe(3);
    expect(reader.lostEvents).toBe(0);
    expect(reader.read(3).map((event) => [event.sequence, event.reason])).toEqual([
      [3, ErrorCode.Timeout],
      [4, ErrorCode.Overload],
      [5, ErrorCode.Insecure]
    ]);

    record(ErrorCode.ClosedChannel);
    record(ErrorCode.Panic);
    record(ErrorCode.Timeout);
    record(ErrorCode.Busy);

    expect(reader.lostEvents).toBe(1);
    expect(reader.read().map((event) => [event.sequence, event.reason])).toEqual([
      [7, ErrorCode.Panic],
      [8, ErrorCode.Timeout],
      [9, ErrorCode.Busy]
    ]);
  });

  it('should evict every previous event in a capacity one log', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning, capacity: 1 });
    const route = sink.createRoute('calc', Role.Client);

    route.recordHealthDegradation();
    route.recordHealthDegradation();
    route.recordHandshakeFailure(HandshakeState.InFlight, ErrorCode.VersionMismatch);

    expect(reader.unreadCount).toBe(1);
    expect(reader.lostEvents).toBe(2);
    expect(reader.read()).toHaveLength(1);
    expect(reader.read()).toEqual([]);
    expect(reader.unreadCount).toBe(0);
  });

  it('should read zero without consuming and reject non integer or negative limits', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning, capacity: 4 });
    const route = sink.createRoute('calc', Role.Client);

    route.recordHealthDegradation();
    route.recordHealthDegradation();

    expect(reader.read(0)).toEqual([]);
    expect(reader.unreadCount).toBe(2);

    for (const limit of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(() => reader.read(limit)).toThrowError(new RangeError('log read limit must be a non-negative integer'));
      expect(reader.unreadCount).toBe(2);
    }

    expect(reader.read(100)).toHaveLength(2);
    expect(reader.unreadCount).toBe(0);
    expect(reader.read(100)).toEqual([]);
  });

  it('should return detached event copies untouched by later slot overwrites', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Information, capacity: 2 });
    const route = sink.createRoute('calc', Role.Client);

    route.recordSessionActivation(2, 5, 4, 1);

    const [readEvent] = reader.read();
    const snapshot = structuredClone(readEvent);

    for (let index = 0; index < 10; index++) route.recordSessionActivation(9, index, 8, index);

    expect(readEvent).toEqual(snapshot);
    expect(readEvent!.coreVersion).toEqual({ major: 2, minor: 5 });
    expect(readEvent!.protocolVersion).toEqual({ major: 4, minor: 1 });

    expect(reader.unreadCount).toBe(2);
    expect(reader.lostEvents).toBe(8);

    const events = reader.read();

    expect(events).toHaveLength(2);
    expect(events[0]!.coreVersion).toEqual({ major: 9, minor: 8 });
    expect(events[0]!.coreVersion).not.toBe(readEvent!.coreVersion);

    route.recordSessionActivation(7, 7, 6, 6);
    route.recordSessionActivation(7, 7, 6, 6);

    const [a, b] = reader.read(2);

    expect(a!.coreVersion).toEqual({ major: 7, minor: 7 });
    expect(a!.coreVersion).not.toBe(b!.coreVersion);
    expect(a!.protocolVersion).not.toBe(b!.protocolVersion);
  });
});
