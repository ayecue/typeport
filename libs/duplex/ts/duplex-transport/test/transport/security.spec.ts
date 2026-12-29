import { FailureCategory } from '../../src/monitoring/events.js';
import { describe, expect, it, vi } from 'vitest';
import { SecurityLevel, ErrorCode } from '@typeport/duplex-core';
import { ReceiveOutcomeKind } from '../../src/index.js';
import { HandshakeStartKind, TransportSecurity } from '../../src/security/session.js';

describe('transport security', () => {
  it.each(['factory', 'readiness', 'non-boolean'])(
    'should reject all security levels after a %s failure',
    (failure) => {
      const security = TransportSecurity.create({
        level: SecurityLevel.Encrypted,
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
      expect(security.matchesSecurity(SecurityLevel.Encrypted, false)).toBe(true);
      expect(security.startHandshake().kind).toBe(
        failure === 'factory' ? HandshakeStartKind.Failure : HandshakeStartKind.Success
      );
      if (failure !== 'factory') {
        const disconnect = vi.fn();

        expect(security.canSend(disconnect)).toBe(false);
        expect(disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Insecure, FailureCategory.Security);
      }

      expect(security.matchesSecurity(undefined, false)).toBe(false);
      expect(security.matchesSecurity(SecurityLevel.Encrypted, false)).toBe(false);
    }
  );
});
