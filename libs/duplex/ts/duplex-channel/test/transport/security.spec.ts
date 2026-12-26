import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '../support/transport.js';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  ChannelError,
  ReceiveOutcomeKind,
  Transport,
  type ReceiveOutcome,
  type RecordSecurity,
  type SecurityFactory
} from '@typeport/duplex-transport';
import { ErrorCode, Role, type SecurityLevel } from '@typeport/duplex-core';
import { TurnScheduler } from '../../../duplex-transport/test/support/scheduler.js';
import { createCalculatorOpenBatch } from '../support/role-tests.js';
import * as client from '../calculator.client.generated.js';
import * as provider from '../calculator.provider.generated.js';
import * as vaultClient from '../vault.client.generated.js';
import * as vaultProvider from '../vault.provider.generated.js';
import {
  Adder,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  restoreMocksAndTimers,
  waitForSettlement
} from '../support/channel.js';
import { START as HANDSHAKE_START, REPLY as HANDSHAKE_REPLY } from '../support/transport/handshake.js';
import {
  createStubFactory,
  EncryptedVaultChannel,
  SEAL_MARKER,
  SignedVaultChannel,
  StubSession
} from '../support/transport/security.js';

afterEach(restoreMocksAndTimers);

describe('transport security contract', () => {
  it('should_reject_a_batch_while_the_handshake_reply_still_needs_capacity', () => {
    const driver = new MemoryDriver();
    const security = createStubFactory('encrypted', false, { repliesToHandshake: true });
    const owner = Transport.prepare(driver, { security });
    const calculator = new provider.CalculatorChannel(owner.transport, NO_CHECKS);

    vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(false);
    owner.start();
    driver.dispatch(HANDSHAKE_START);
    expect(driver.postedBatches).toEqual([]);
    driver.dispatch(security.createdSessions[0]!.seal(createCalculatorOpenBatch(7))!);
    expect(owner.transport.endReason).toBe(ErrorCode.Insecure);
    expect(calculator.connection).toBeUndefined();
    expect(driver.postedBatches).toEqual([]);
  });

  it('should_wait_for_the_last_security_record_before_activating_a_prepared_channel', async () => {
    const scheduler = new TurnScheduler();
    const driver = new MemoryDriver();
    const security = createStubFactory('encrypted', false, { repliesToHandshake: true });
    const owner = Transport.prepare(driver, { security, scheduler });
    const writable = vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(false);

    new client.UserChannel(owner.transport, NO_CHECKS);
    expect(security.createdSessions).toHaveLength(0);
    expect(driver.isOpen).toBe(false);
    owner.start();
    expect(security.createdSessions).toHaveLength(1);
    driver.dispatch(HANDSHAKE_START);

    const drained = vi.fn();
    const wait = owner.transport.drain().then(drained);

    driver.resumeWrites();
    scheduler.drainDeferred();
    await Promise.resolve();
    expect(driver.postedBatches).toEqual([]);
    expect(drained).not.toHaveBeenCalled();
    writable.mockReturnValue(true);
    driver.resumeWrites();
    driver.resumeWrites();
    expect(driver.postedBatches).toEqual([HANDSHAKE_REPLY]);
    scheduler.drainDeferred();
    await wait;
    expect(driver.postedBatches).toHaveLength(2);
    expect(driver.postedBatches[1]![0]).toBe(SEAL_MARKER);
    owner.dispose();
  });

  it('should_accept_a_synchronous_secured_reply_during_an_application_write', async () => {
    const driver = new MemoryDriver();
    const security = createStubFactory('encrypted', false, { ready: true });
    const owner = Transport.prepare(driver, { security });
    const calculator = new provider.CalculatorChannel(owner.transport, NO_CHECKS);
    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const result = submit(batch, sequence);

      driver.dispatch(security.createdSessions[0]!.seal(createCalculatorOpenBatch(7))!);

      return result;
    });
    owner.start();
    await owner.transport.drain();
    expect(owner.transport.endReason).toBeUndefined();
    expect(calculator.connection).toBeDefined();
    owner.dispose();
  });

  it('should_provide_randomness_on_plain_transports_without_security', async () => {
    const link = new MemoryLink();
    const randomBytes = link.client.createRandomBytes();

    expect(randomBytes).toBeInstanceOf(Uint8Array);
    expect(randomBytes.length).toBe(16);

    const user = new client.UserChannel(link.clientTransport, NO_CHECKS);

    new provider.CalculatorChannel(link.providerTransport, NO_CHECKS).use(new Adder());

    const sum = user.send(new client.Add({ a: 10n, b: 32n }));

    link.deliver();
    await expect(sum).resolves.toBe(42n);
  });

  it('should_create_a_fresh_security_session_for_each_transport', () => {
    const factory = createStubFactory('encrypted', false, { startsHandshake: true });
    const first = new MemoryDriver();
    const second = new MemoryDriver();

    startTransport(first, { security: factory });
    startTransport(second, { security: factory });

    expect(factory.createdSessions).toHaveLength(2);
    expect(factory.createdSessions[0]).not.toBe(factory.createdSessions[1]);
    expect(first.postedBatches).toEqual([HANDSHAKE_START]);
    expect(second.postedBatches).toEqual([HANDSHAKE_START]);
  });

  it('should_withhold_output_until_handshake_completes_and_then_flush', async () => {
    const link = new MemoryLink();
    const initiator = startTransport(link.client, {
      scheduler: link.scheduler,
      security: createStubFactory('authenticated', true, { startsHandshake: true })
    });
    const responder = startTransport(link.provider, {
      scheduler: link.scheduler,
      security: createStubFactory('authenticated', true, { repliesToHandshake: true })
    });

    expect(link.deliveredBatches).toEqual([]);

    const user = new client.UserChannel(initiator, NO_CHECKS);

    new provider.CalculatorChannel(responder, NO_CHECKS).use(new Adder());
    await waitForSettlement();

    expect(link.deliveredBatches).toEqual([]);

    const sum = user.send(new client.Add({ a: 2n, b: 3n }));

    link.deliver();
    await expect(sum).resolves.toBe(5n);
    expect(link.deliveredBatches[0]).toEqual(HANDSHAKE_START);
    expect(link.deliveredBatches[1]).toEqual(HANDSHAKE_REPLY);
    expect(link.deliveredBatches.slice(2).every((batch) => batch[0] === SEAL_MARKER)).toBe(true);
  });

  it('should_enforce_required_security_level_and_batch_signing_without_falling_back_to_plaintext', async () => {
    const plainEncryptedDriver = new MemoryDriver();
    const plainAuthenticatedDriver = new MemoryDriver();
    const encryptedDriver = new MemoryDriver();
    const authenticatedDriver = new MemoryDriver();
    const signedDriver = new MemoryDriver();
    const plainEncrypted = startTransport(plainEncryptedDriver);
    const plainAuthenticated = startTransport(plainAuthenticatedDriver);
    const encrypted = startTransport(encryptedDriver, { security: createStubFactory('encrypted', false) });
    const authenticated = startTransport(authenticatedDriver, { security: createStubFactory('authenticated', false) });
    const signed = startTransport(signedDriver, { security: createStubFactory('authenticated', true) });

    const encryptedOnPlain = new EncryptedVaultChannel(plainEncrypted);
    const authenticatedOnPlain = new vaultClient.AskerChannel(plainAuthenticated, NO_CHECKS);
    const authenticatedOnEncrypted = new vaultClient.AskerChannel(encrypted, NO_CHECKS);
    const signedOnAuthenticated = new SignedVaultChannel(authenticated);
    const signedOnSigned = new SignedVaultChannel(signed);

    await expect(encryptedOnPlain.closeEvent).resolves.toBe(ErrorCode.Insecure);
    await expect(authenticatedOnPlain.closeEvent).resolves.toBe(ErrorCode.Insecure);
    await expect(authenticatedOnEncrypted.closeEvent).resolves.toBe(ErrorCode.Insecure);
    await expect(signedOnAuthenticated.closeEvent).resolves.toBe(ErrorCode.Insecure);
    await waitForSettlement();

    expect(signedOnSigned.closeReason).toBeUndefined();
    expect(plainEncryptedDriver.postedBatches).toEqual([]);
    expect(plainAuthenticatedDriver.postedBatches).toEqual([]);
    expect(encryptedDriver.postedBatches).toEqual([]);
    expect(authenticatedDriver.postedBatches).toEqual([]);
    expect(signedDriver.postedBatches).toEqual([]);
  });

  it('should_fail_closed_as_insecure_when_the_security_factory_throws_during_initialization', async () => {
    const driver = new MemoryDriver();
    const factory: SecurityFactory = {
      level: 'authenticated',
      signsBatches: false,
      batchOverhead: 0,
      createSession(): RecordSecurity {
        throw new RangeError('cannot initialize session');
      }
    };
    const transport = startTransport(driver, { security: factory });

    expect(transport.endReason).toBe(ErrorCode.Insecure);
    expect(startTransport(driver).endReason).toBeUndefined();
    expect(driver.isOpen).toBe(false);
    expect(driver.postedBatches).toEqual([]);
    expect(() => Relay.attach(transport, client.Calculation.channelId, Role.Client)).toThrow(
      ChannelError.createChannelEnd(ErrorCode.Insecure)
    );

    const user = new client.UserChannel(transport, NO_CHECKS);

    await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(driver.postedBatches).toEqual([]);
  });

  it('should_fail_closed_as_insecure_on_invalid_factory_metadata_invalid_session_or_throwing_start_handshake', async () => {
    const invalidFactories: SecurityFactory[] = [
      {
        level: 'plain' as SecurityLevel,
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => new StubSession({ ready: true })
      },
      {
        get level(): SecurityLevel {
          throw new Error('level failed');
        },
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => new StubSession({ ready: true })
      },
      {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => null as unknown as RecordSecurity
      },
      {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => ({
          isReady: false,
          startHandshake(): Uint8Array {
            throw new Error('handshake start failed');
          },
          seal: () => undefined,
          unseal: () => ({ kind: ReceiveOutcomeKind.Failure })
        })
      }
    ];

    for (const factory of invalidFactories) {
      const driver = new MemoryDriver();
      const transport = startTransport(driver, { security: factory });
      const user = new client.UserChannel(transport, NO_CHECKS);

      expect(transport.endReason).toBe(ErrorCode.Insecure);
      expect(driver.isOpen).toBe(false);
      expect(driver.postedBatches).toEqual([]);
      await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
    }
  });

  it.each(['throws', 'non-boolean'])('should_end_when_security_readiness_is_invalid (%s)', async (mode) => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, {
      metrics: collectTransportMetrics,
      security: {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => ({
          get isReady(): boolean {
            if (mode === 'throws') throw new Error('readiness failed');

            return 1 as unknown as boolean;
          },
          startHandshake: () => undefined,
          seal: (batch) => batch,
          unseal: () => ({ kind: ReceiveOutcomeKind.NoOutput })
        })
      }
    });
    const user = new client.UserChannel(transport, NO_CHECKS);

    await waitForSettlement();
    expect(transport.endReason).toBe(ErrorCode.Insecure);
    expect(getTransportMetrics(transport)?.read().failureCategory).toBe('security');
    await expect(new EncryptedVaultChannel(transport).closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(driver.postedBatches).toEqual([]);
    await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
  });

  it('should_close_as_insecure_when_seal_or_unseal_fails_or_throws', async () => {
    const sealDriver = new MemoryDriver();
    const sealTransport = startTransport(sealDriver, {
      security: {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => ({
          isReady: true,
          startHandshake: () => undefined,
          seal(): Uint8Array {
            throw new Error('seal failed');
          },
          unseal: () => ({ kind: ReceiveOutcomeKind.NoOutput })
        })
      }
    });
    const sealUser = new client.UserChannel(sealTransport, NO_CHECKS);

    await expect(sealUser.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(sealDriver.postedBatches).toEqual([]);

    const unsealDriver = new MemoryDriver();
    const unsealTransport = startTransport(unsealDriver, {
      security: {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => ({
          isReady: true,
          startHandshake: () => undefined,
          seal: (batch) => batch,
          unseal(): ReceiveOutcome {
            throw new Error('unseal failed');
          }
        })
      }
    });
    const unsealUser = new client.UserChannel(unsealTransport, NO_CHECKS);

    unsealDriver.dispatch(Uint8Array.of(1, 1, 0));
    await expect(unsealUser.closeEvent).resolves.toBe(ErrorCode.Insecure);
  });

  it('should_fail_closed_as_insecure_on_malformed_unseal_outcomes', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, {
      security: {
        level: 'encrypted',
        signsBatches: false,
        batchOverhead: 0,
        createSession: () => ({
          isReady: true,
          startHandshake: () => undefined,
          seal: (batch) => batch,
          unseal: () => ({ kind: ReceiveOutcomeKind.Batch, batch: 'not-bytes' }) as unknown as ReceiveOutcome
        })
      }
    });
    const user = new client.UserChannel(transport, NO_CHECKS);

    driver.dispatch(Uint8Array.of(1, 1, 0));
    await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
  });

  it.each([false, true])('should_reject_secure_overload_before_submission_with_metrics_%s', async (metrics) => {
    const link = new MemoryLink();
    const initiator = startTransport(link.client, {
      metrics: metrics ? collectTransportMetrics : undefined,
      scheduler: link.scheduler,
      security: createStubFactory('authenticated', true, { startsHandshake: true })
    });
    const responder = startTransport(link.provider, {
      scheduler: link.scheduler,
      security: createStubFactory('authenticated', true, { repliesToHandshake: true })
    });
    const user = new vaultClient.AskerChannel(initiator, NO_CHECKS);

    new vaultProvider.KeeperChannel(responder, NO_CHECKS);
    link.deliver();
    expect(user.connection).toBeDefined();

    const reader = getTransportMetrics(initiator);
    const submitted = reader?.read().recordsSubmitted;

    vi.spyOn(link.client, 'getQueuedBytes').mockReturnValue(16 << 20);

    await expect(user.send(new vaultClient.Reveal({ name: 'secret' }))).rejects.toEqual(
      ChannelError.reject(ErrorCode.Overload)
    );
    expect(initiator.endReason).toBeUndefined();
    if (!metrics) return;
    expect(reader!.read()).toMatchObject({
      recordsSubmitted: submitted,
      submissionFailures: undefined,
      failureCategory: undefined
    });
  });
});
