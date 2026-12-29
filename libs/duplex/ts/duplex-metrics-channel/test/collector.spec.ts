import { HandshakeState } from '@typeport/duplex-transport';
import { Health } from '@typeport/duplex-channel';
import { ErrorCode, Role } from '@typeport/duplex-core';
import type { ChannelGauges } from '@typeport/duplex-channel/observation';
import { SampleState, ObservationFactory } from '@typeport/duplex-transport/observation';
import { describe, expect, it, vi } from 'vitest';

import { collectChannelMetrics } from '../src/index.js';
import { readMetrics } from './support/collector.js';

describe('collectChannelMetrics', () => {
  it('should register a reader only for the collected owner', () => {
    const create = ObservationFactory.resolve('channel', collectChannelMetrics)!;
    const owner = {};
    const stranger = {};
    const source = {
      readGauges: vi.fn((): ChannelGauges => ({
        handshakeState: HandshakeState.InFlight,
        preconnectionMessages: 0,
        outboundRequests: 1,
        inboundRequests: 2,
        awaitingCredit: 0
      }))
    };

    expect(readMetrics(stranger)).toBeUndefined();

    const observer = create(owner, source, 'orders', Role.Client);
    const reader = readMetrics(owner);

    expect(reader).toBeDefined();
    expect(readMetrics(stranger)).toBeUndefined();

    observer.recordSessionStart();
    observer.recordOverloadReturn();

    const snapshot = reader!.read();

    expect(snapshot.channel).toBe('orders');
    expect(snapshot.role).toBe(Role.Client);
    expect(snapshot.sessionsStarted).toBe(1);
    expect(snapshot.sessionSequence).toBe(1);
    expect(snapshot.overloadReturns).toBe(1);
    expect(snapshot.health).toBe(Health.Healthy);
    expect(snapshot.outboundRequests).toBe(1);
  });

  it('should isolate readers of different owners', () => {
    const create = ObservationFactory.resolve('channel', collectChannelMetrics)!;
    const ownerA = {};
    const ownerB = {};
    const source = {
      readGauges: (): ChannelGauges => ({
        handshakeState: HandshakeState.Success,
        preconnectionMessages: 0,
        outboundRequests: 0,
        inboundRequests: 0,
        awaitingCredit: undefined
      })
    };

    const observerA = create(ownerA, source, 'a', Role.Client);

    create(ownerB, source, 'b', Role.Provider);

    observerA.recordInvalidNotification();

    expect(readMetrics(ownerA)!.read()).toMatchObject({ channel: 'a', invalidNotifications: 1 });
    expect(readMetrics(ownerB)!.read()).toMatchObject({ channel: 'b', invalidNotifications: 0, role: Role.Provider });
  });

  it('should declare channel scope and reject resolution under another scope', () => {
    expect(() => ObservationFactory.resolve('transport' as 'channel', collectChannelMetrics)).toThrowError(
      new TypeError('expected a transport observation factory')
    );
    expect(ObservationFactory.resolve('channel', undefined)).toBeUndefined();

    const owner = {};
    const create = ObservationFactory.resolve('channel', collectChannelMetrics)!;
    const observer = create(
      owner,
      {
        readGauges: () => ({
          handshakeState: HandshakeState.InFlight,
          preconnectionMessages: 0,
          outboundRequests: 0,
          inboundRequests: 0,
          awaitingCredit: undefined
        })
      },
      'scoped',
      Role.Provider
    );

    observer.beginEnd(ErrorCode.Busy, {
      handshakeState: HandshakeState.InFlight,
      preconnectionMessages: 3,
      outboundRequests: 1,
      inboundRequests: 0,
      awaitingCredit: undefined
    });

    expect(readMetrics(owner)!.read()).toMatchObject({
      state: SampleState.EndTransition,
      closeReason: ErrorCode.Busy,
      handshakeState: HandshakeState.InFlight,
      preconnectionMessages: 3
    });
  });
});
