import { CORE } from '@typeport/duplex-core';
import { ReceiveOutcomeKind, type RecordSecurity } from '@typeport/duplex-transport';
import { expect } from 'vitest';

import { SecurityRole, type Security } from '../../src/index.js';
import {
  CLIENT_IDENTITY,
  PROVIDER_IDENTITY,
  createIdentifiedSecurity
} from '@typeport/duplex-test-support/harness/security';

export function createBatch(length: number): Uint8Array {
  return Uint8Array.from([CORE.major, 2, ...Array.from({ length }, (_, index) => index & 0xff)]);
}

export function unwrapReply(session: RecordSecurity, input: Uint8Array): Uint8Array {
  const outcome = session.unseal(input);

  expect(outcome.kind).toBe(ReceiveOutcomeKind.Reply);

  return (outcome as { readonly kind: ReceiveOutcomeKind.Reply; readonly reply: Uint8Array }).reply;
}

export function unwrapBatch(session: RecordSecurity, input: Uint8Array): Uint8Array {
  const outcome = session.unseal(input);

  expect(outcome.kind).toBe(ReceiveOutcomeKind.Batch);

  return (outcome as { readonly kind: ReceiveOutcomeKind.Batch; readonly batch: Uint8Array }).batch;
}

export function completeHandshake(
  clientSecurity: Security,
  providerSecurity: Security
): [RecordSecurity, RecordSecurity] {
  const client = clientSecurity.createSession();
  const provider = providerSecurity.createSession();
  const first = client.startHandshake()!;
  const second = unwrapReply(provider, first);
  const third = unwrapReply(client, second);
  const done = provider.unseal(third);

  expect(done).toEqual({ kind: ReceiveOutcomeKind.NoOutput });
  expect(client.isReady).toBe(true);
  expect(provider.isReady).toBe(true);

  return [client, provider];
}

export function completeFixtureHandshake(name: string, message: Uint8Array): boolean {
  const client = createIdentifiedSecurity(
    SecurityRole.Initiator,
    CLIENT_IDENTITY,
    PROVIDER_IDENTITY,
    true,
    true
  ).createSession();
  const provider = createIdentifiedSecurity(
    SecurityRole.Responder,
    PROVIDER_IDENTITY,
    CLIENT_IDENTITY,
    true,
    true
  ).createSession();
  const first = client.startHandshake()!;
  const secondOutcome = provider.unseal(name === 'secureFirst' ? message : first);

  if (secondOutcome.kind !== ReceiveOutcomeKind.Reply) return false;

  const thirdOutcome = client.unseal(name === 'secureSecond' ? message : secondOutcome.reply);

  if (thirdOutcome.kind !== ReceiveOutcomeKind.Reply) return false;

  const finalOutcome = provider.unseal(name === 'secureThird' ? message : thirdOutcome.reply);

  return finalOutcome.kind === ReceiveOutcomeKind.NoOutput && client.isReady && provider.isReady;
}
