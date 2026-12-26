import { expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';
import { ReceiveOutcomeKind } from '../../src/index.js';
import { TransportSecurity } from '../../src/security/session.js';

it.each(['factory', 'readiness', 'non-boolean'])('should_reject_all_security_levels_after_a_%s_failure', (failure) => {
  const security = TransportSecurity.create({
    level: 'encrypted',
    signsBatches: false,
    batchOverhead: 0,
    createSession() {
      if (failure === 'factory') throw new RangeError('cannot initialize session');

      return {
        get isReady(): boolean {
          if (failure === 'readiness') throw new Error('readiness failed');

          return 1 as unknown as boolean;
        },
        startHandshake: () => undefined,
        seal: (batch) => batch,
        unseal: () => ({ kind: ReceiveOutcomeKind.NoOutput })
      };
    }
  });

  expect(security.matchesSecurity(undefined, false)).toBe(true);
  expect(security.matchesSecurity('encrypted', false)).toBe(true);
  expect(security.startHandshake().ok).toBe(failure !== 'factory');
  if (failure !== 'factory') {
    const disconnect = vi.fn();

    expect(security.canSend(disconnect)).toBe(false);
    expect(disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Insecure, 'security');
  }

  expect(security.matchesSecurity(undefined, false)).toBe(false);
  expect(security.matchesSecurity('encrypted', false)).toBe(false);
});
