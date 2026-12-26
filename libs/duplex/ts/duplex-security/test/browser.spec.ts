import { CORE, ErrorCode } from '@typeport/duplex-core';
import { ReceiveOutcomeKind } from '@typeport/duplex-transport';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { encodeHex } from '../../duplex-channel/test/support/frames.js';
import { SecurityRole } from '../src/index.js';
import { session } from './support/browser.js';
import {
  CLIENT_IDENTITY,
  PROVIDER_IDENTITY,
  createIdentifiedSecurity,
  decodeHex,
  fixtures
} from './support/security.js';

beforeAll(() => session.start(), 60_000);

afterAll(() => session.close());

describe('browser bundles and Chromium security', () => {
  it('should_bundle_plain_worker_ports_without_roles_security_or_node_imports', () => {
    const { inputs, text } = session.plainBundle;

    expect(inputs.some((input) => input.includes('duplex-transport-worker/src/port/driver.ts'))).toBe(true);
    expect(inputs.some((input) => input.includes('duplex-provider-driver-worker/'))).toBe(false);
    expect(inputs.filter((input) => input.includes('duplex-local-messaging/src/protocol.ts'))).toHaveLength(1);
    expect(inputs.some((input) => /duplex-(client|provider)\//.test(input))).toBe(false);
    expect(text).not.toContain('node:');
    expect(inputs.some((input) => input.includes('@noble/'))).toBe(false);
    expect(inputs.some((input) => input.includes('duplex-security'))).toBe(false);
    expect(text).not.toContain('Noise_XX_25519_ChaChaPoly_SHA256');
    expect(text).not.toContain('chacha20-poly1305');
  });

  it('should_include_noble_in_a_secure_browser_bundle', () => {
    const { inputs } = session.secureBundle;

    expect(inputs.some((input) => input.includes('@noble/ciphers'))).toBe(true);
    expect(inputs.some((input) => input.includes('@noble/curves'))).toBe(true);
    expect(inputs.some((input) => input.includes('@noble/hashes'))).toBe(true);
  });

  it('should_match_the_binary_fixtures_and_refuse_altered_batches_in_chromium', async () => {
    const report = await session.runFixtureTrace(fixtures.secureClientBatch!, fixtures.secureProviderBatch!);

    expect(report.hasNodeProcess).toBe(false);
    expect(report.first).toBe(fixtures.secureFirst);
    expect(report.second).toBe(fixtures.secureSecond);
    expect(report.third).toBe(fixtures.secureThird);
    expect(report.clientBatch).toBe(fixtures.secureClientBatch);
    expect(report.providerBatch).toBe(fixtures.secureProviderBatch);
    expect(report.tamperedOutcome).toBe(ReceiveOutcomeKind.Failure);
    expect(report.tamperedReady).toBe(false);
  });

  it('should_exchange_a_signed_request_over_browser_ports_and_reject_an_altered_record', async () => {
    const report = await session.runPortExchange();

    expect(report.sum).toBe(30n);
    expect(report.tamperedCloseReason).toBe(ErrorCode.Insecure);
  });

  it('should_interoperate_between_chromium_noble_crypto_and_node_crypto', async () => {
    const nodeProvider = createIdentifiedSecurity(
      SecurityRole.Responder,
      PROVIDER_IDENTITY,
      CLIENT_IDENTITY,
      true,
      false
    ).createSession();
    const expectedBatch = Uint8Array.of(CORE.major, 1, 7, 8, 9, 10);
    let step = 0;
    const report = await session.runCrossRuntimeExchange((hex) => {
      const outcome = nodeProvider.unseal(decodeHex(hex));

      if (step === 0) {
        step = 1;
        if (outcome.kind !== ReceiveOutcomeKind.Reply) throw new Error(`unexpected reply ${outcome.kind}`);

        return encodeHex(outcome.reply);
      }

      if (outcome.kind !== ReceiveOutcomeKind.NoOutput) throw new Error(`unexpected completion ${outcome.kind}`);

      return encodeHex(nodeProvider.seal(expectedBatch)!);
    });

    expect(report.decrypted).toBe(encodeHex(expectedBatch));
    expect(report.tamperedKind).toBe(ReceiveOutcomeKind.Failure);
  });
});
