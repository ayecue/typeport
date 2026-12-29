import { LogLevel, LogEventKind } from '../src/event.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { FailureCategory } from '@typeport/duplex-transport';
import { ObservationFactory } from '@typeport/duplex-transport/observation';
import { describe, expect, it } from 'vitest';

import { Collector } from '@typeport/duplex-test-support/collector';
import { createEventLog, takeLogReader, type LogReader } from '../src/index.js';
import { attachLog, createLogWithWeakTarget } from './support/log.js';

describe('event log end lifecycle and detachment', () => {
  it('should ignore finish end before begin end and retain the first begin end details', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Information }, 'worker');

    sink.finishEnd();
    expect(reader.isEnded).toBe(false);
    expect(reader.endDetails).toBeUndefined();

    sink.beginEnd(ErrorCode.Busy, FailureCategory.Read);

    const details = reader.endDetails;

    expect(reader.isEnded).toBe(false);
    expect(details).toEqual({ reason: ErrorCode.Busy, failureCategory: FailureCategory.Read });
    expect(Object.isFrozen(details)).toBe(true);

    sink.createRoute('calc', Role.Client).recordHealthDegradation();
    expect(reader.unreadCount).toBe(1);

    sink.beginEnd(ErrorCode.Panic, FailureCategory.Write);
    expect(reader.endDetails).toBe(details);

    sink.finishEnd();
    sink.finishEnd();
    sink.beginEnd(ErrorCode.Timeout, FailureCategory.Flush);

    expect(reader.isEnded).toBe(true);
    expect(reader.endDetails).toBe(details);

    sink.createRoute('calc', Role.Client).recordHealthDegradation();

    const events = reader.read();

    expect(events).toHaveLength(2);
    expect(events[1]).toMatchObject({
      level: LogLevel.Warning,
      kind: LogEventKind.TransportError,
      transport: 'worker',
      channel: undefined,
      role: undefined,
      sessionSequence: undefined,
      handshakeState: undefined,
      reason: ErrorCode.Busy,
      failureCategory: FailureCategory.Read,
      coreVersion: undefined,
      protocolVersion: undefined
    });
  });

  it('should treat closed channel without failure category as normal only at information level', () => {
    const information = attachLog({ level: LogLevel.Information, capacity: 4 }, 'transport-a');

    information.sink.beginEnd(ErrorCode.ClosedChannel, undefined);
    information.sink.finishEnd();

    expect(information.reader.isEnded).toBe(true);
    expect(information.reader.endDetails).toEqual({ reason: ErrorCode.ClosedChannel, failureCategory: undefined });
    expect(information.reader.read().map((event) => [event.kind, event.level, event.transport])).toEqual([
      [LogEventKind.TransportEnd, LogLevel.Information, 'transport-a']
    ]);

    const warningOnly = attachLog({ level: LogLevel.Warning, capacity: 4 }, 'transport-b');

    warningOnly.sink.createRoute('calc', Role.Client).recordHealthDegradation();
    warningOnly.sink.beginEnd(ErrorCode.ClosedChannel, undefined);
    warningOnly.sink.finishEnd();

    expect(warningOnly.reader.isEnded).toBe(true);
    expect(warningOnly.reader.endDetails).toEqual({ reason: ErrorCode.ClosedChannel, failureCategory: undefined });
    expect(warningOnly.reader.read().map((event) => event.kind)).toEqual([LogEventKind.HealthDegradation]);
  });

  it.each([
    [ErrorCode.ClosedChannel, FailureCategory.Write],
    [ErrorCode.ConnectionLoss, undefined],
    [ErrorCode.Timeout, FailureCategory.Read],
    [ErrorCode.Panic, FailureCategory.Framing]
  ] as const)('should record transport error at warning level for reason %s category %s', (reason, category) => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning, capacity: 4 }, 'net');

    sink.beginEnd(reason, category as FailureCategory | undefined);
    sink.finishEnd();

    const events = reader.read();

    expect(events).toHaveLength(1);
    expect(events[0]).toMatchObject({
      level: LogLevel.Warning,
      kind: LogEventKind.TransportError,
      transport: 'net',
      reason,
      failureCategory: category
    });
  });

  it('should report detachment from weak transport liveness and short circuit once ended', () => {
    const { log, reader, setTarget, deref } = createLogWithWeakTarget({ level: LogLevel.Information }, {});

    expect(reader.isDetached).toBe(false);

    log.createRoute('calc', Role.Client).recordHealthDegradation();
    setTarget(undefined);

    expect(reader.isDetached).toBe(true);
    expect(reader.isEnded).toBe(false);
    expect(reader.read().map((event) => event.kind)).toEqual([LogEventKind.HealthDegradation]);

    log.beginEnd(ErrorCode.Busy, undefined);
    expect(reader.isEnded).toBe(false);
    expect(reader.isDetached).toBe(true);

    log.finishEnd();
    deref.mockClear();

    expect(reader.isEnded).toBe(true);
    expect(reader.isDetached).toBe(false);
    expect(deref).not.toHaveBeenCalled();
  });

  it('should determine detachment from a collected owner of the public factory', async () => {
    const collector = new Collector();
    const createReaders = (isEnded: boolean): LogReader => {
      const create = ObservationFactory.resolve('events', createEventLog({ level: LogLevel.Information }))!;
      const owner = {};
      const sink = create(owner, 'collected');
      const route = sink.createRoute('calc', Role.Client);

      route.recordSessionActivation(1, 0, 1, 0);
      if (isEnded) {
        sink.beginEnd(ErrorCode.ClosedChannel, undefined);
        sink.finishEnd();
      }

      return takeLogReader(owner as unknown as Transport)!;
    };

    const readers = [createReaders(false), createReaders(true)];

    expect(readers.map((reader) => reader.isDetached)).toEqual([false, false]);
    await collector.collect();
    expect(readers.map((reader) => reader.isDetached)).toEqual([true, false]);
    expect(readers.map((reader) => reader.isEnded)).toEqual([false, true]);
    expect(readers[0]!.read().map((event) => event.kind)).toEqual([LogEventKind.SessionActivation]);
  });
});
