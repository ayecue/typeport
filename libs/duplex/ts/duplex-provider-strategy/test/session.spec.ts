import { Role } from '@typeport/duplex-core';
import { DeliveryStatus, type StrategyType } from '@typeport/duplex-strategy';
import { describe, expect, it, vi } from 'vitest';

import { Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { ProviderSession } from '../src/index.js';
import { createProviderSenderProbe } from './support/session.js';

describe('ProviderSession', () => {
  it('should reject senders of other roles with a type error', () => {
    for (const role of [Role.Client, 99 as Role]) {
      const input = createProviderSenderProbe(role);

      // @ts-expect-error A JavaScript caller can supply a sender with the wrong role.
      expect(() => new ProviderSession(input)).toThrowError(new TypeError('Expected a provider sender'));
    }
  });

  it('should read connection version and max message live from the wrapped sender', () => {
    const probe = createProviderSenderProbe(Role.Provider);
    const session = new ProviderSession(probe);

    expect(session.connection).toBe(23);
    expect(session.version).toBe(probe.version);
    expect(session.maxMessage).toBe(4096);

    probe.connection = 64;
    probe.version = { major: 1, minor: 0, native: false };
    probe.maxMessage = 512;

    expect(session.connection).toBe(64);
    expect(session.version).toEqual({ major: 1, minor: 0, native: false });
    expect(session.maxMessage).toBe(512);
  });

  it('should forward bind arguments and report submit and invalidate results', () => {
    const probe = createProviderSenderProbe(Role.Provider);
    const bind = vi.spyOn(probe, 'bind');
    const submit = vi.spyOn(probe, 'submit');
    const invalidate = vi.spyOn(probe, 'invalidate');
    const session = new ProviderSession(probe);
    const strategy = { marker: 'provider-snapshot' } as unknown as StrategyType<{ size: number }>;
    const options = { size: 64 };
    const message = new Status({ entityId: 11, text: 'ok' });

    session.bind(Status, strategy, options);
    expect(bind).toHaveBeenCalledExactlyOnceWith(Status, strategy, options);

    expect(session.submit(message)).toBe(DeliveryStatus.Stored);
    probe.nextSubmissionStatus = DeliveryStatus.Replaced;
    expect(session.submit(message)).toBe(DeliveryStatus.Replaced);
    expect(submit).toHaveBeenCalledTimes(2);

    expect(session.invalidate(Status, 0)).toBe(true);
    probe.nextInvalidateResult = false;
    expect(session.invalidate(Status, 0x7fff_ffff)).toBe(false);
    expect(invalidate).toHaveBeenNthCalledWith(1, Status, 0);
    expect(invalidate).toHaveBeenNthCalledWith(2, Status, 0x7fff_ffff);
  });

  it('should forward flush to the wrapped sender', () => {
    const probe = createProviderSenderProbe(Role.Provider);
    const flush = vi.spyOn(probe, 'flush');
    const session = new ProviderSession(probe);

    session.flush();

    expect(flush).toHaveBeenCalledOnce();
    expect(flush).toHaveBeenCalledWith();
  });
});
