import { LogEventKind } from '../src/event.js';
import type { Transport } from '@typeport/duplex-transport';
import { ObservationFactory } from '@typeport/duplex-transport/observation';
import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { createEventLog, takeLogReader, LogLevel } from '../src/index.js';

describe('createEventLog and takeLogReader', () => {
  it('should apply warning level and capacity 64 by default', () => {
    const create = ObservationFactory.resolve('events', createEventLog())!;
    const owner = {};
    const sink = create(owner, 'tcp');
    const reader = takeLogReader(owner as unknown as Transport)!;

    expect(reader.level).toBe(LogLevel.Warning);
    expect(reader.capacity).toBe(64);
    expect(reader.unreadCount).toBe(0);
    expect(reader.lostEvents).toBe(0);
    expect(reader.isSaturated).toBe(false);
    expect(reader.isEnded).toBe(false);
    expect(reader.isDetached).toBe(false);
    expect(reader.endDetails).toBeUndefined();
    expect(reader.read()).toEqual([]);
    expect(sink).toBeDefined();
  });

  it.each([
    [1, LogLevel.Warning],
    [1024, LogLevel.Information],
    [2, LogLevel.Information]
  ] as const)('should accept capacity %s and level %s at boundaries', (capacity, level) => {
    const create = ObservationFactory.resolve('events', createEventLog({ capacity, level }))!;
    const owner = {};

    create(owner, 'stream');

    const reader = takeLogReader(owner as unknown as Transport)!;

    expect(reader.capacity).toBe(capacity);
    expect(reader.level).toBe(level);
  });

  it.each([0, -1, 1025, 1.5, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY])(
    'should reject invalid capacity %s synchronously',
    (capacity) => {
      expect(() => createEventLog({ capacity })).toThrowError(
        new RangeError('log capacity must be an integer between 1 and 1024')
      );
    }
  );

  it.each(['debug', 'info', '', 'WARNING'])('should reject invalid level %s synchronously', (level) => {
    expect(() => createEventLog({ level: level as unknown as LogLevel })).toThrowError(
      new RangeError('log level must be LogLevel.Information or LogLevel.Warning')
    );
  });

  it('should declare events scope and reject other scopes', () => {
    const factory = createEventLog();

    expect(ObservationFactory.resolve('events', factory)).toBeTypeOf('function');
    expect(() => ObservationFactory.resolve('transport' as 'events', factory)).toThrowError(
      new TypeError('expected a transport observation factory')
    );
  });

  it('should hand out a reader once per transport and report unknown transports as undefined', () => {
    const create = ObservationFactory.resolve('events', createEventLog())!;
    const ownerA = {};
    const ownerB = {};
    const unknown = {};

    expect(takeLogReader(unknown as unknown as Transport)).toBeUndefined();

    create(ownerA, 'first');
    create(ownerB, 'second');

    const readerA = takeLogReader(ownerA as unknown as Transport);

    expect(readerA).toBeDefined();
    expect(takeLogReader(ownerA as unknown as Transport)).toBeUndefined();
    expect(takeLogReader(ownerB as unknown as Transport)).not.toBe(readerA);
    expect(takeLogReader(ownerB as unknown as Transport)).toBeUndefined();
  });

  it('should continue logger to a taken reader until end', () => {
    const create = ObservationFactory.resolve('events', createEventLog({ level: LogLevel.Information }))!;
    const owner = {};
    const sink = create(owner, 'pipe');
    const reader = takeLogReader(owner as unknown as Transport)!;

    sink.createRoute('calc', 0).recordSessionActivation(1, 0, 1, 1);
    expect(reader.unreadCount).toBe(1);

    sink.beginEnd(ErrorCode.ClosedChannel, undefined);
    sink.finishEnd();

    expect(reader.isEnded).toBe(true);
    expect(reader.read().map((event) => event.kind)).toEqual([
      LogEventKind.SessionActivation,
      LogEventKind.TransportEnd
    ]);
  });
});
