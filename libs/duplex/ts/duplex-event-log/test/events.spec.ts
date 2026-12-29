import { LogLevel, LogEventKind } from '../src/event.js';
import { HandshakeState } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { attachLog } from './support/log.js';

describe('event log recording and filtering', () => {
  it('should record all route event kinds with their levels and fields at information level', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Information }, 'tcp');
    const route = sink.createRoute('calculator', Role.Client);

    route.recordSessionActivation(1, 2, 3, 4);
    route.recordSessionEnd(ErrorCode.ClosedChannel);
    route.recordSessionActivation(1, 0, 3, 1);
    route.recordChannelClosure(ErrorCode.ConnectionLoss, false);
    route.recordChannelClosure(ErrorCode.Overload, true);
    route.recordHandshakeFailure(HandshakeState.Validating, ErrorCode.VersionMismatch);
    route.recordHandshakeRefusal(HandshakeState.Idle, ErrorCode.Denial);
    route.recordHealthDegradation();
    route.recordHealthRecovery();

    const events = reader.read();

    expect(events).toHaveLength(9);
    expect(events[0]).toEqual({
      sequence: 1,
      level: LogLevel.Information,
      kind: LogEventKind.SessionActivation,
      transport: undefined,
      channel: 'calculator',
      role: Role.Client,
      sessionSequence: 1,
      handshakeState: undefined,
      reason: undefined,
      failureCategory: undefined,
      coreVersion: { major: 1, minor: 2 },
      protocolVersion: { major: 3, minor: 4 }
    });
    expect(events[1]).toMatchObject({
      sequence: 2,
      level: LogLevel.Information,
      kind: LogEventKind.SessionEnd,
      sessionSequence: 1,
      reason: ErrorCode.ClosedChannel,
      coreVersion: undefined,
      protocolVersion: undefined
    });
    expect(events[2]).toMatchObject({
      sequence: 3,
      kind: LogEventKind.SessionActivation,
      sessionSequence: 2,
      coreVersion: { major: 1, minor: 0 },
      protocolVersion: { major: 3, minor: 1 }
    });
    expect(events[3]).toMatchObject({
      kind: LogEventKind.ChannelClosure,
      level: LogLevel.Information,
      sessionSequence: 2,
      reason: ErrorCode.ConnectionLoss
    });
    expect(events[4]).toMatchObject({
      kind: LogEventKind.ChannelClosureForOverload,
      level: LogLevel.Warning,
      sessionSequence: 2,
      reason: ErrorCode.Overload
    });
    expect(events[5]).toMatchObject({
      kind: LogEventKind.HandshakeFailure,
      level: LogLevel.Warning,
      handshakeState: HandshakeState.Validating,
      sessionSequence: undefined,
      reason: ErrorCode.VersionMismatch
    });
    expect(events[6]).toMatchObject({
      kind: LogEventKind.HandshakeRefusal,
      level: LogLevel.Warning,
      handshakeState: HandshakeState.Idle,
      sessionSequence: undefined,
      reason: ErrorCode.Denial
    });
    expect(events[7]).toMatchObject({
      kind: LogEventKind.HealthDegradation,
      level: LogLevel.Warning,
      sessionSequence: 2,
      reason: undefined
    });
    expect(events[8]).toMatchObject({
      kind: LogEventKind.HealthRecovery,
      level: LogLevel.Information,
      sessionSequence: 2
    });
    expect(
      events.every(
        (event) => event.transport === undefined && event.channel === 'calculator' && event.role === Role.Client
      )
    ).toBe(true);
  });

  it('should track route session sequences independently across routes and start at zero before activation', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Information });
    const first = sink.createRoute('alpha', Role.Client);
    const second = sink.createRoute('beta', Role.Provider);

    first.recordSessionActivation(1, 0, 1, 0);
    first.recordSessionActivation(1, 0, 1, 0);
    second.recordSessionActivation(1, 0, 2, 0);
    second.recordHealthDegradation();
    first.recordSessionEnd(ErrorCode.Timeout);

    const beforeEnd = sink.createRoute('gamma', Role.Provider);

    beforeEnd.recordSessionEnd(ErrorCode.Busy);

    const events = reader.read();

    expect(events.map((event) => [event.channel, event.sessionSequence, event.sequence])).toEqual([
      ['alpha', 1, 1],
      ['alpha', 2, 2],
      ['beta', 1, 3],
      ['beta', 1, 4],
      ['alpha', 2, 5],
      ['gamma', 0, 6]
    ]);
  });

  it('should filter information events at warning level without counting lost events and still count sessions', () => {
    const { sink, reader } = attachLog({ level: LogLevel.Warning });
    const route = sink.createRoute('orders', Role.Provider);

    route.recordSessionActivation(1, 0, 1, 0);
    route.recordSessionEnd(ErrorCode.ClosedChannel);
    route.recordChannelClosure(ErrorCode.ClosedChannel, false);
    route.recordHealthRecovery();

    expect(reader.unreadCount).toBe(0);
    expect(reader.lostEvents).toBe(0);
    expect(reader.read()).toEqual([]);

    route.recordSessionActivation(1, 0, 1, 0);
    route.recordHealthDegradation();
    route.recordChannelClosure(ErrorCode.Overload, true);

    const events = reader.read();

    expect(events.map((event) => [event.kind, event.level, event.sessionSequence])).toEqual([
      [LogEventKind.HealthDegradation, LogLevel.Warning, 2],
      [LogEventKind.ChannelClosureForOverload, LogLevel.Warning, 2]
    ]);
    expect(reader.lostEvents).toBe(0);
    expect(reader.unreadCount).toBe(0);
  });
});
