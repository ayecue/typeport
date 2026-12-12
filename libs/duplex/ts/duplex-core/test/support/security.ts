import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { inject } from 'vitest';

import { Transport, Security, type SecurityOptions } from '../../src/index.js';
import { SecurityRole } from '../../src/security/handshake.js';
import { MemoryLink } from './channel.js';

export const CLIENT_IDENTITY = new Uint8Array(32).fill(1);

export const PROVIDER_IDENTITY = new Uint8Array(32).fill(2);

export const SECURE_FIXTURES = [
  'secureFirst',
  'secureSecond',
  'secureThird',
  'secureClientBatch',
  'secureProviderBatch'
];

export const fixtures: Record<string, string> = JSON.parse(
  readFileSync(join(inject('duplex'), 'fixtures/binary.json'), 'utf8')
);

export function fillZeros(bytes: Uint8Array): void {
  bytes.fill(0);
}

export function createIdentifiedSecurity(
  role: SecurityOptions['role'],
  identity: Uint8Array,
  trustedKey: Uint8Array,
  signBatches = false
): Security {
  const fillRandomBytes = signBatches ? fillZeros : undefined;

  return new Security({
    role,
    identity,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(trustedKey)]),
    signBatches,
    fillRandomBytes
  });
}

export function createTransports(clientSecurity: Security, providerSecurity: Security) {
  const link = new MemoryLink();
  const near = new Transport(link.client, { security: clientSecurity });
  const far = new Transport(link.provider, { security: providerSecurity });

  return { link, near, far };
}

export function createAuthenticatedTransports(signBatches = false) {
  return createTransports(
    createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, signBatches),
    createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY, signBatches)
  );
}
