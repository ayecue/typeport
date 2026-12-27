import { SampleState } from '@typeport/duplex-transport/observation';
import { HandshakeState } from '@typeport/duplex-transport';
import { Health } from '@typeport/duplex-channel';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { createChannelMetricsProbe, createGauges } from './support/state.js';

describe('ChannelMetricsState and reader', () => {
  it('should pass the exchange scan flag only for detailed reads', () => {
    const { reader, readGauges } = createChannelMetricsProbe();

    readGauges.mockImplementation((includeScan) =>
      createGauges({ awaitingCredit: includeScan ? 9 : undefined, outboundRequests: includeScan ? 12 : 5 })
    );

    const quick = reader.read();
    const detailed = reader.readDetailed();
    const quickAgain = reader.read();

    expect(quick.awaitingCredit).toBeUndefined();
    expect(quick.outboundRequests).toBe(5);
    expect(detailed.awaitingCredit).toBe(9);
    expect(detailed.outboundRequests).toBe(12);
    expect(quickAgain).toEqual(quick);
    expect(readGauges).toHaveBeenNthCalledWith(1, false);
    expect(readGauges).toHaveBeenNthCalledWith(2, true);
    expect(readGauges).toHaveBeenNthCalledWith(3, false);
  });

  it('should report detached only for each sample without latching the state', () => {
    const { state, reader, setReachable, setGauges } = createChannelMetricsProbe();

    state.recordHealth(Health.Unhealthy);
    state.recordOverloadClose();
    setReachable(false);

    const sample = reader.read();

    expect(state.state).toBe(SampleState.Live);
    expect(sample.state).toBe(SampleState.Detached);
    expect(sample.health).toBeUndefined();
    expect(sample.handshakeState).toBeUndefined();
    expect(sample.awaitingCredit).toBeUndefined();
    expect(sample.closeReason).toBeUndefined();
    expect(sample.gaugesAtTeardownStart).toBe(false);
    expect(sample.overloadCloses).toBe(1);

    state.recordOverloadReturn();
    expect(reader.readDetailed()).toMatchObject({
      state: SampleState.Detached,
      overloadCloses: 1,
      overloadReturns: 1,
      health: undefined
    });

    setReachable(true);
    setGauges(createGauges({ inboundRequests: 42 }));

    const snapshot = reader.read();

    expect(snapshot.state).toBe(SampleState.Live);
    expect(snapshot.health).toBe(Health.Unhealthy);
    expect(snapshot.inboundRequests).toBe(42);
    expect(snapshot.overloadCloses).toBe(1);
    expect(snapshot.overloadReturns).toBe(1);
  });

  it('should reset health on live session transitions and track session sequence from starts', () => {
    const { state, reader } = createChannelMetricsProbe();

    state.recordHealth(Health.Unhealthy);
    expect(reader.read().health).toBe(Health.Unhealthy);

    state.recordSessionStart();
    expect(reader.read()).toMatchObject({
      sessionsStarted: 1,
      sessionSequence: 1,
      sessionsEnded: 0,
      health: Health.Healthy
    });

    state.recordHealth(Health.Unhealthy);
    state.recordSessionEnd();
    expect(reader.read()).toMatchObject({
      sessionsStarted: 1,
      sessionSequence: 1,
      sessionsEnded: 1,
      health: Health.Healthy
    });
  });

  it('should ignore finish end without begin end and retain the first begin end gauges', () => {
    const { state, reader, setGauges, setReachable, deref } = createChannelMetricsProbe();

    state.finishEnd();
    expect(state.state).toBe(SampleState.Live);
    expect(reader.read().closeReason).toBeUndefined();

    const teardown = createGauges({ handshakeState: HandshakeState.Success, preconnectionMessages: 99 });

    deref.mockClear();
    state.recordHealth(Health.Unhealthy);
    state.beginEnd(ErrorCode.Panic, teardown);

    expect(state.state).toBe(SampleState.EndTransition);
    expect(deref).not.toHaveBeenCalled();

    state.beginEnd(ErrorCode.Busy, createGauges({ preconnectionMessages: 1 }));
    setGauges(createGauges({ preconnectionMessages: 500 }));
    setReachable(false);

    const ending = reader.read();

    expect(ending.state).toBe(SampleState.EndTransition);
    expect(ending.gaugesAtTeardownStart).toBe(true);
    expect(ending.closeReason).toBe(ErrorCode.Panic);
    expect(ending.preconnectionMessages).toBe(99);
    expect(ending.health).toBe(Health.Unhealthy);
    expect(reader.readDetailed()).toEqual(ending);
    expect(deref).not.toHaveBeenCalled();

    state.finishEnd();
    expect(state.state).toBe(SampleState.End);
    expect(reader.read()).toMatchObject({
      state: SampleState.End,
      closeReason: ErrorCode.Panic,
      preconnectionMessages: 99
    });
    expect(reader.readDetailed()).toEqual(reader.read());
  });

  it('should apply the specific health and counter rules while ending and freeze after ended', () => {
    const { state, reader } = createChannelMetricsProbe();

    state.recordHealth(Health.Unhealthy);
    state.beginEnd(ErrorCode.Timeout, createGauges());

    state.recordHealth(Health.Healthy);
    expect(reader.read().health).toBe(Health.Unhealthy);

    state.recordSessionEnd();
    expect(reader.read()).toMatchObject({ health: Health.Unhealthy, sessionsEnded: 1 });

    state.recordSessionStart();
    expect(reader.read()).toMatchObject({ health: Health.Healthy, sessionsStarted: 1, sessionSequence: 1 });

    state.recordOverloadReturn();
    state.recordOverloadClose();
    state.recordInvalidNotification();

    const ending = reader.read();

    expect(ending).toMatchObject({
      state: SampleState.EndTransition,
      overloadReturns: 1,
      overloadCloses: 1,
      invalidNotifications: 1,
      sessionsStarted: 1,
      sessionsEnded: 1
    });

    state.finishEnd();

    state.recordSessionStart();
    state.recordSessionEnd();
    state.recordHealth(Health.Unhealthy);
    state.recordOverloadReturn();
    state.recordOverloadClose();
    state.recordInvalidNotification();

    expect(reader.read()).toEqual({ ...ending, state: SampleState.End });
  });

  it('should retain health tracking while detached for a later live sample', () => {
    const { state, reader, setReachable } = createChannelMetricsProbe({ role: Role.Provider });

    setReachable(false);
    state.recordHealth(Health.Unhealthy);

    expect(reader.read().health).toBeUndefined();

    setReachable(true);
    expect(reader.read()).toMatchObject({ state: SampleState.Live, role: Role.Provider, health: Health.Unhealthy });
  });

  it('should report detached snapshot when gauge source is absent even with live counters', () => {
    const { reader } = createChannelMetricsProbe({ reachable: false });

    const snapshot = reader.read();

    expect(snapshot).toMatchObject({
      state: SampleState.Detached,
      gaugesAtTeardownStart: false,
      sessionsStarted: 0,
      sessionsEnded: 0,
      sessionSequence: 0,
      isSaturated: false,
      closeReason: undefined,
      health: undefined
    });
    expect(snapshot.handshakeState).toBeUndefined();
  });
});
