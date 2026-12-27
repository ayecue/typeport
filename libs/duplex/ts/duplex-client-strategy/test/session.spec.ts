import { Role } from '@typeport/duplex-core';
import { DeliveryStatus, type StrategyType } from '@typeport/duplex-strategy';
import { describe, expect, it, vi } from 'vitest';

import { Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ClientSession } from '../src/index.js';
import { createClientSenderProbe } from './support/session.js';

describe('ClientSession', () => {
  it('should reject senders of other roles with a type error', () => {
    for (const role of [Role.Provider, 99 as Role]) {
      const input = createClientSenderProbe(role);

      // @ts-expect-error A JavaScript caller can supply a sender with the wrong role.
      expect(() => new ClientSession(input)).toThrowError(new TypeError('Expected a client sender'));
    }
  });

  it('should read connection version and max message live from the wrapped sender', () => {
    const probe = createClientSenderProbe(Role.Client);
    const session = new ClientSession(probe);

    expect(session.connection).toBe(17);
    expect(session.version).toBe(probe.version);
    expect(session.maxMessage).toBe(8192);

    probe.connection = 42;
    probe.version = { major: 1, minor: 0, native: false };
    probe.maxMessage = 1024;

    expect(session.connection).toBe(42);
    expect(session.version).toEqual({ major: 1, minor: 0, native: false });
    expect(session.version).toBe(probe.version);
    expect(session.maxMessage).toBe(1024);
  });

  it('should forward bind arguments and report submit and invalidate results', () => {
    const probe = createClientSenderProbe(Role.Client);
    const bind = vi.spyOn(probe, 'bind');
    const submit = vi.spyOn(probe, 'submit');
    const invalidate = vi.spyOn(probe, 'invalidate');
    const session = new ClientSession(probe);
    const strategy = { marker: 'snapshot-strategy' } as unknown as StrategyType<{ size: number }>;
    const options = { size: 128 };
    const message = new Position({ entityId: 3, text: 'here' });

    session.bind(Position, strategy, options);
    expect(bind).toHaveBeenCalledExactlyOnceWith(Position, strategy, options);

    expect(session.submit(message)).toBe(DeliveryStatus.Stored);
    probe.nextSubmissionStatus = DeliveryStatus.Replaced;
    expect(session.submit(message)).toBe(DeliveryStatus.Replaced);
    expect(submit).toHaveBeenNthCalledWith(1, message);
    expect(submit).toHaveBeenNthCalledWith(2, message);
    expect(submit).toHaveBeenCalledTimes(2);

    expect(session.invalidate(Position, 0)).toBe(true);
    probe.nextInvalidateResult = false;
    expect(session.invalidate(Position, 0xffff_ffff)).toBe(false);
    expect(invalidate).toHaveBeenNthCalledWith(1, Position, 0);
    expect(invalidate).toHaveBeenNthCalledWith(2, Position, 0xffff_ffff);
  });

  it('should forward flush to the wrapped sender', () => {
    const probe = createClientSenderProbe(Role.Client);
    const flush = vi.spyOn(probe, 'flush');
    const session = new ClientSession(probe);

    session.flush();
    session.flush();

    expect(flush).toHaveBeenCalledTimes(2);
  });
});
