import { startTransport } from '../../../duplex-channel/test/support/transport.js';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { inject } from 'vitest';

import { MemoryLink } from '../../../duplex-channel/test/support/channel.js';
import { Security, SecurityRole, type SecurityOptions } from '@typeport/duplex-security';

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

export function decodeHex(hex: string): Uint8Array {
  const bytes = new Uint8Array(hex.length / 2);

  for (let index = 0; index < bytes.length; index++) {
    bytes[index] = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
  }

  return bytes;
}

export function tamperByte(bytes: Uint8Array, index: number): Uint8Array {
  const copy = bytes.slice();

  copy[index]! ^= 1;

  return copy;
}

export function createIdentifiedSecurity(
  role: SecurityOptions['role'],
  identity: Uint8Array,
  trustedKey: Uint8Array,
  signBatches = false,
  deterministic = signBatches
): Security {
  const fillRandomBytes = deterministic ? fillZeros : undefined;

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
  const near = startTransport(link.client, { security: clientSecurity, scheduler: link.scheduler });
  const far = startTransport(link.provider, { security: providerSecurity, scheduler: link.scheduler });

  return { link, near, far };
}

export function createAuthenticatedTransports(signBatches = false) {
  return createTransports(
    createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, signBatches),
    createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY, signBatches)
  );
}
