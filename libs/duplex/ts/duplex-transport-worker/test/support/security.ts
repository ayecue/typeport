import { ReceiveOutcomeKind, type SecurityFactory } from '@typeport/duplex-transport';

/** Sends `handshake` first, and refuses every batch it receives. */
export function createSecurity(handshake?: Uint8Array): SecurityFactory {
  return {
    level: 'encrypted',
    signsBatches: false,
    batchOverhead: 0,
    createSession: () => ({
      isReady: true,
      startHandshake: () => handshake,
      seal: (bytes) => bytes,
      unseal: () => ({ kind: ReceiveOutcomeKind.Failure })
    })
  };
}
