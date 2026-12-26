import { CORE } from '@typeport/duplex-core';
import { ReceiveOutcomeKind } from '@typeport/duplex-transport';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { EntropyUnavailable, Security, SecurityRole } from '../src/index.js';
import {
  CLIENT_IDENTITY,
  PROVIDER_IDENTITY,
  createIdentifiedSecurity,
  decodeHex,
  fixtures,
  tamperByte
} from './support/security.js';
import {
  completeFixtureHandshake,
  completeHandshake,
  createBatch,
  unwrapBatch,
  unwrapReply
} from './support/session.js';

afterEach(() => vi.unstubAllGlobals());

describe('secure session', () => {
  it('should_match_the_binary_security_fixtures_byte_for_byte', () => {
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
    const second = unwrapReply(provider, first);
    const third = unwrapReply(client, second);

    expect(provider.unseal(third)).toEqual({ kind: ReceiveOutcomeKind.NoOutput });

    const clientBatch = unwrapBatch(provider, decodeHex(fixtures.secureClientBatch!));
    const providerBatch = unwrapBatch(client, decodeHex(fixtures.secureProviderBatch!));

    expect(first).toEqual(decodeHex(fixtures.secureFirst!));
    expect(second).toEqual(decodeHex(fixtures.secureSecond!));
    expect(third).toEqual(decodeHex(fixtures.secureThird!));
    expect(client.seal(clientBatch)).toEqual(decodeHex(fixtures.secureClientBatch!));
    expect(provider.seal(providerBatch)).toEqual(decodeHex(fixtures.secureProviderBatch!));
  });

  it('should_create_independent_fresh_sessions_from_one_security_factory', () => {
    const clientSecurity = createIdentifiedSecurity(
      SecurityRole.Initiator,
      CLIENT_IDENTITY,
      PROVIDER_IDENTITY,
      true,
      false
    );
    const providerSecurity = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      true,
      false
    );
    const [firstClient, firstProvider] = completeHandshake(clientSecurity, providerSecurity);
    const [secondClient, secondProvider] = completeHandshake(clientSecurity, providerSecurity);
    const batch = createBatch(24);
    const firstSealed = firstClient.seal(batch)!;
    const secondSealed = secondClient.seal(batch)!;

    expect(firstSealed).not.toEqual(secondSealed);
    expect(unwrapBatch(firstProvider, firstSealed)).toEqual(batch);
    expect(unwrapBatch(secondProvider, secondSealed)).toEqual(batch);
    expect(firstProvider.unseal(secondSealed)).toEqual({ kind: ReceiveOutcomeKind.Failure });
  });

  it('should_report_encrypted_or_authenticated_level_and_signing_capability', () => {
    const encrypted = new Security({ role: SecurityRole.Initiator });
    const authenticated = createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, false);
    const signed = createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, true);

    expect([encrypted.level, encrypted.signsBatches]).toEqual(['encrypted', false]);
    expect([authenticated.level, authenticated.signsBatches]).toEqual(['authenticated', false]);
    expect([signed.level, signed.signsBatches]).toEqual(['authenticated', true]);
  });

  it('should_throw_entropy_unavailable_when_global_crypto_lacks_get_random_values', () => {
    vi.stubGlobal('crypto', undefined);

    const security = new Security({ role: SecurityRole.Initiator });

    expect(() => security.createSession()).toThrow(EntropyUnavailable);
  });

  it.each([
    [1, false],
    [1, true],
    [100_000, false],
    [100_000, true]
  ])('should_exchange_batches_in_both_directions (%i bytes, signed: %s)', (length, signsBatches) => {
    const clientSecurity = createIdentifiedSecurity(
      SecurityRole.Initiator,
      CLIENT_IDENTITY,
      PROVIDER_IDENTITY,
      signsBatches,
      false
    );
    const providerSecurity = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      signsBatches,
      false
    );
    const [client, provider] = completeHandshake(clientSecurity, providerSecurity);
    const batch = createBatch(length);

    for (let count = 0; count < 3; count++) {
      const sealedBatch = client.seal(batch)!;

      expect(sealedBatch.length - batch.length).toBe(clientSecurity.batchOverhead);
      expect(unwrapBatch(provider, sealedBatch)).toEqual(batch);
      expect(unwrapBatch(client, provider.seal(batch)!)).toEqual(batch);
    }
  });

  it.each([false, true])('should_refuse_a_batch_with_any_modified_byte (signed: %s)', (signsBatches) => {
    const clientSecurity = createIdentifiedSecurity(
      SecurityRole.Initiator,
      CLIENT_IDENTITY,
      PROVIDER_IDENTITY,
      signsBatches,
      false
    );
    const providerSecurity = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      signsBatches,
      false
    );
    const sampleLength = completeHandshake(clientSecurity, providerSecurity)[0].seal(createBatch(3))!.length;

    for (let index = 0; index < sampleLength; index++) {
      const [client, provider] = completeHandshake(clientSecurity, providerSecurity);
      const changed = tamperByte(client.seal(createBatch(3))!, index);

      expect(provider.unseal(changed)).toEqual({ kind: ReceiveOutcomeKind.Failure });
      expect(provider.isReady).toBe(false);
    }
  });

  it.each(['secureFirst', 'secureSecond', 'secureThird'])(
    'should_refuse_%s_with_any_modified_byte_or_truncation',
    (name) => {
      const message = decodeHex(fixtures[name]!);

      for (let index = 2; index < message.length; index++) {
        expect(completeFixtureHandshake(name, tamperByte(message, index))).toBe(false);
      }

      for (let length = 2; length < message.length; length++) {
        expect(completeFixtureHandshake(name, message.subarray(0, length))).toBe(false);
      }

      expect(completeFixtureHandshake(name, message)).toBe(true);
    }
  );

  it('should_refuse_a_low_order_public_key_replayed_batch_untrusted_identity_and_signing_mismatch', () => {
    const providerSecurity = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      false,
      false
    );
    const clientSecurity = createIdentifiedSecurity(
      SecurityRole.Initiator,
      CLIENT_IDENTITY,
      PROVIDER_IDENTITY,
      false,
      false
    );
    const lowOrder = new Uint8Array(34);

    lowOrder[0] = CORE.major;
    lowOrder[1] = 0;
    expect(providerSecurity.createSession().unseal(lowOrder)).toEqual({ kind: ReceiveOutcomeKind.Failure });

    const [client, provider] = completeHandshake(clientSecurity, providerSecurity);
    const sealed = client.seal(createBatch(3))!;

    expect(unwrapBatch(provider, sealed)).toEqual(createBatch(3));
    expect(provider.unseal(sealed)).toEqual({ kind: ReceiveOutcomeKind.Failure });

    const untrusted = new Security({ role: SecurityRole.Initiator, identity: new Uint8Array(32).fill(3) });
    const untrustedClient = untrusted.createSession();
    const checkingProvider = providerSecurity.createSession();
    const second = unwrapReply(checkingProvider, untrustedClient.startHandshake()!);
    const third = unwrapReply(untrustedClient, second);

    expect(checkingProvider.unseal(third)).toEqual({ kind: ReceiveOutcomeKind.Failure });
    expect(checkingProvider.isReady).toBe(false);

    const signedProvider = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      true,
      false
    ).createSession();
    const unsignedClient = clientSecurity.createSession();
    const mismatchReply = unwrapReply(signedProvider, unsignedClient.startHandshake()!);

    expect(unsignedClient.unseal(mismatchReply)).toEqual({ kind: ReceiveOutcomeKind.Failure });
  });

  it('should_ignore_data_batches_arriving_before_handshake_completes', () => {
    const provider = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      false,
      false
    ).createSession();

    expect(provider.unseal(createBatch(4))).toEqual({ kind: ReceiveOutcomeKind.NoOutput });
    expect(provider.isReady).toBe(false);
  });
});
