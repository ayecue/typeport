import { type Protocol, SecurityLevel } from '@typeport/duplex-core';
import {
  ReceiveOutcomeKind,
  type ReceiveOutcome,
  type RecordSecurity,
  type SecurityFactory,
  type Transport
} from '@typeport/duplex-transport';

import { ClientChannel } from '@typeport/duplex-client';
import * as vaultClient from '@typeport/duplex-test-support/fixtures/vault.client';
import { NO_CHECKS } from '@typeport/duplex-test-support/harness/channel';
import { REPLY, START } from './handshake.js';

export const SEAL_MARKER = 0x5a;

export class StubSession implements RecordSecurity {
  readonly #startsHandshake: boolean;
  readonly #repliesToHandshake: boolean;
  #isReady: boolean;

  constructor(options: { ready?: boolean; startsHandshake?: boolean; repliesToHandshake?: boolean } = {}) {
    this.#isReady = options.ready ?? false;
    this.#startsHandshake = options.startsHandshake ?? false;
    this.#repliesToHandshake = options.repliesToHandshake ?? false;
  }

  get isReady(): boolean {
    return this.#isReady;
  }

  startHandshake(): Uint8Array | undefined {
    return this.#startsHandshake ? START.slice() : undefined;
  }

  seal(batch: Uint8Array): Uint8Array | undefined {
    if (!this.#isReady) return undefined;

    const sealed = new Uint8Array(batch.length + 1);

    sealed[0] = SEAL_MARKER;
    sealed.set(batch, 1);

    return sealed;
  }

  unseal(sealedBatch: Uint8Array): ReceiveOutcome {
    if (sealedBatch.length === 3 && sealedBatch[0] === 1 && sealedBatch[1] === 0) {
      this.#isReady = true;

      return this.#repliesToHandshake
        ? { kind: ReceiveOutcomeKind.Reply, reply: REPLY.slice() }
        : { kind: ReceiveOutcomeKind.NoOutput };
    }

    if (!this.#isReady || sealedBatch[0] !== SEAL_MARKER) return { kind: ReceiveOutcomeKind.Failure };

    return { kind: ReceiveOutcomeKind.Batch, batch: sealedBatch.slice(1) };
  }
}

export function createStubFactory(
  level: SecurityLevel,
  signsBatches = false,
  options: { ready?: boolean; startsHandshake?: boolean; repliesToHandshake?: boolean } = {}
): SecurityFactory & { readonly createdSessions: StubSession[] } {
  const createdSessions: StubSession[] = [];

  return {
    level,
    signsBatches,
    batchOverhead: 1,
    createdSessions,
    createSession(): RecordSecurity {
      const session = new StubSession(options);

      createdSessions.push(session);

      return session;
    }
  };
}

export class SignedVaultChannel extends ClientChannel<Protocol, vaultClient.VaultPeer.Asker> {
  constructor(transport: Transport) {
    super(transport, { ...vaultClient.Vault, signed: true }, vaultClient.VaultPeer.Asker, NO_CHECKS);
  }
}

export class EncryptedVaultChannel extends ClientChannel<Protocol, vaultClient.VaultPeer.Asker> {
  constructor(transport: Transport) {
    super(
      transport,
      { ...vaultClient.Vault, security: SecurityLevel.Encrypted },
      vaultClient.VaultPeer.Asker,
      NO_CHECKS
    );
  }
}
