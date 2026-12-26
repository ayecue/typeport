import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '../../duplex-channel/test/support/transport.js';
import { Bundle, ChannelError, Submission, Transport } from '@typeport/duplex-transport';
import { EndpointRegistration, FrameReader, NO_LIMIT, type InboundSlice } from '@typeport/duplex-transport/endpoint';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { providerWorkerAttachment } from '@typeport/duplex-provider-driver-worker';
import { PortDriver } from '@typeport/duplex-transport-worker';
import { Snapshots } from '@typeport/duplex-strategy-snapshot';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import * as client from '../../duplex-channel/test/calculator.client.generated.js';
import * as provider from '../../duplex-channel/test/calculator.provider.generated.js';
import {
  Adder,
  Logger,
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  zeroRandomValues
} from '../../duplex-channel/test/support/channel.js';
import { encodeHex } from '../../duplex-channel/test/support/frames.js';
import { Tracker } from '../../duplex-channel/test/support/tracking.js';
import * as tracking from '../../duplex-channel/test/tracking.client.generated.js';
import { TrackerChannel } from '../../duplex-channel/test/tracking.provider.generated.js';
import { EntropyUnavailable, Security, SecurityRole } from '../src/index.js';
import {
  CLIENT_IDENTITY,
  PROVIDER_IDENTITY,
  SECURE_FIXTURES,
  createAuthenticatedTransports,
  createIdentifiedSecurity,
  createTransports,
  fixtures,
  tamperByte
} from './support/security.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('transport security', () => {
  it.each([false, true])('should_receive_a_peer_batch_during_the_final_handshake_write_signed_%s', (signed) => {
    const clientDriver = new MemoryDriver();
    const providerDriver = new MemoryDriver();
    const initiator = Transport.prepare(clientDriver, {
      security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, signed)
    });
    const responder = Transport.prepare(providerDriver, {
      security: createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY, signed)
    });
    const protocol = { channel: 'probe', channelId: 77, security: 'authenticated', signed } as const;
    const near = new EndpointRegistration(initiator.transport, protocol, Role.Client);
    const far = new EndpointRegistration(responder.transport, protocol, Role.Provider);
    const received = vi.fn(({ batch, slice }: InboundSlice) =>
      new FrameReader(batch, slice.start, slice.end).readNext()
    );
    const activate = vi.fn();

    vi.spyOn(clientDriver, 'submit').mockImplementation((record) => {
      providerDriver.dispatch(record.slice());

      return Submission.COMPLETE;
    });
    vi.spyOn(providerDriver, 'submit').mockImplementation((record) => {
      clientDriver.dispatch(record.slice());

      return Submission.COMPLETE;
    });
    near.attach({ activate, receive: received, close: near.detach, handleDisconnect: near.detach });
    far.attach({
      activate() {
        const permit = far.writer.begin(1, Bundle.COMMON, 0, NO_LIMIT);

        permit.encoder.writeControl({ kind: FrameKind.Ping });
        permit.commit();
      },
      receive() {},
      close: far.detach,
      handleDisconnect: far.detach
    });

    try {
      responder.start();
      initiator.start();
      expect(initiator.transport.endReason).toBeUndefined();
      expect(responder.transport.endReason).toBeUndefined();
      expect(received).toHaveBeenCalledOnce();
      expect(received).toHaveReturnedWith({ kind: FrameKind.Ping });
      expect(activate).toHaveBeenCalledOnce();
      expect(received).toHaveBeenCalledBefore(activate);
    } finally {
      initiator.dispose();
      responder.dispose();
    }
  });

  it('should_keep_secure_batches_even_when_the_decrypted_payload_contains_only_fragments', () => {
    const { link, near, far } = createAuthenticatedTransports();
    const user = new client.UserChannel(near, NO_CHECKS);
    const logger = new Logger();

    new provider.CalculatorChannel(far, NO_CHECKS).use(logger);
    link.deliver();

    const receiver = link.provider.receiver!;
    const released: boolean[] = [];
    const text = 'x'.repeat(90_000);

    receiver.receive = (batch) => released.push(receiver.receiveReusable!(batch));
    user.send(new client.Log({ text }));
    link.deliver();
    expect(released).toEqual([false, false]);
    expect(logger.loggedTexts).toEqual([text]);
  });

  it('should_encrypt_channel_writes', () => {
    const { link, near, far } = createAuthenticatedTransports(true);
    const user = new client.UserChannel(near, NO_CHECKS);

    new provider.CalculatorChannel(far, NO_CHECKS);
    link.deliver();
    user.send(new client.Log({ text: 'a secret' }));
    link.deliver();

    const secret = encodeHex(new TextEncoder().encode('a secret'));

    expect(link.deliveredBatches.every((batch) => !encodeHex(batch).includes(secret))).toBe(true);
  });

  it('should_match_rust_transport_security', () => {
    const { link, near, far } = createAuthenticatedTransports(true);

    new client.UserChannel(near, NO_CHECKS);
    new provider.CalculatorChannel(far, NO_CHECKS);
    link.deliver();
    expect(link.deliveredBatches.slice(0, SECURE_FIXTURES.length).map(encodeHex)).toEqual(
      SECURE_FIXTURES.map((name) => fixtures[name])
    );
  });

  it('should_reuse_one_security_factory_across_independent_transports_with_fresh_sessions', async () => {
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
    const first = createTransports(clientSecurity, providerSecurity);
    const second = createTransports(clientSecurity, providerSecurity);
    const firstUser = new client.UserChannel(first.near, NO_CHECKS);
    const secondUser = new client.UserChannel(second.near, NO_CHECKS);

    new provider.CalculatorChannel(first.far, NO_CHECKS).use(new Adder());
    new provider.CalculatorChannel(second.far, NO_CHECKS).use(new Adder());

    const firstSum = firstUser.send(new client.Add({ a: 1n, b: 2n }));
    const secondSum = secondUser.send(new client.Add({ a: 10n, b: 20n }));

    first.link.deliver();
    second.link.deliver();

    await expect(firstSum).resolves.toBe(3n);
    await expect(secondSum).resolves.toBe(30n);
  });

  it('should_close_as_insecure_when_an_encrypted_batch_is_altered_in_transit', async () => {
    const { link, near, far } = createAuthenticatedTransports(true);
    const user = new client.UserChannel(near, NO_CHECKS);

    new provider.CalculatorChannel(far, NO_CHECKS).use(new Adder());
    link.deliver();

    const receiver = link.provider.receiver!;
    const receive = receiver.receive.bind(receiver);

    receiver.receive = (batch) => receive(tamperByte(batch, batch.length - 1));

    const pending = user.send(new client.Add({ a: 4n, b: 5n }));

    link.deliver();
    expect(far.endReason).toBe(ErrorCode.Insecure);
    user.close(ErrorCode.Insecure);
    await expect(pending).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.Insecure));
  });

  it('should_preserve_overload_when_a_secure_transport_is_full', async () => {
    const { link, near, far } = createAuthenticatedTransports(true);
    const user = new client.UserChannel(near, NO_CHECKS);

    new provider.CalculatorChannel(far, NO_CHECKS).use(new Adder());
    link.deliver();
    vi.spyOn(link.client, 'getQueuedBytes').mockReturnValue(16 << 20);

    await expect(user.send(new client.Add({ a: 2n, b: 3n }))).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
  });

  it('should_close_channels_as_insecure_on_entropy_failure_or_factory_initialization_error', async () => {
    for (const error of [new EntropyUnavailable(), new RangeError('no bytes')]) {
      const driver = new MemoryDriver();
      const transport = startTransport(driver, {
        security: new Security({
          role: SecurityRole.Initiator,
          fillRandomBytes: () => {
            throw error;
          }
        })
      });
      const user = new client.UserChannel(transport, NO_CHECKS);

      expect(transport.endReason).toBe(ErrorCode.Insecure);
      expect(startTransport(driver).endReason).toBeUndefined();
      await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
      expect(driver.postedBatches).toEqual([]);
    }
  });

  it('should_complete_the_handshake_with_delayed_port_acknowledgements', async () => {
    const { port1, port2 } = new MessageChannel();
    const initiator = startTransport(new PortDriver(port1, [clientWorkerAttachment]), {
      security: new Security({ role: SecurityRole.Initiator })
    });
    const responder = startTransport(new PortDriver(port2, [providerWorkerAttachment]), {
      security: new Security({ role: SecurityRole.Responder })
    });

    expect(() => startTransport(new PortDriver(port2, [clientWorkerAttachment]))).toThrow('active transport');

    const user = new client.UserChannel(initiator, NO_CHECKS);
    const calculator = new provider.CalculatorChannel(responder, NO_CHECKS).use(new Adder());

    try {
      await expect(user.send(new client.Add({ a: 2n, b: 3n }))).resolves.toBe(5n);
    } finally {
      user.close();
      calculator.close();
      port1.close();
      port2.close();
    }
  });

  it('should_schedule_snapshots_over_an_encrypted_relay_during_sustained_bundle_traffic', async () => {
    const { port1, port2 } = new MessageChannel();
    const source = startTransport(new PortDriver(port1, [clientWorkerAttachment]), {
      security: new Security({ role: SecurityRole.Initiator })
    });
    const destination = startTransport(new PortDriver(port2, [providerWorkerAttachment]), {
      security: new Security({ role: SecurityRole.Responder })
    });
    const relay = Relay.attach(destination, tracking.Tracking.channelId, Role.Provider);
    const observer = new tracking.ObserverChannel(source, NO_CHECKS);
    const user = new client.UserChannel(source, NO_CHECKS);
    const logger = new Logger();
    const calculator = new provider.CalculatorChannel(destination, NO_CHECKS).use(logger, new Adder());
    const limits = { keys: 4, bytes: 200_000, updateBytes: 50_000 };
    const text = 'x'.repeat(100_000);
    const send = (index: number) => {
      const options = { bundle: Bundle.createWithKey(index % 3) };

      observer.send(new tracking.Event({ text }), options);
      user.send(new client.Log({ text }), options);
    };

    const keys: number[] = [];
    let events = 0;
    let keysDuringTraffic: number[] | undefined;

    class Receiver extends Tracker {
      override handlePosition(message: tracking.Position): void {
        keys.push(message.entityId);
      }

      override handleEvent(): void {
        if (events < 16) send(events + 4);
        events++;
        if (events !== 16) return;
        keysDuringTraffic = keys.slice();
      }
    }

    const tracker = new TrackerChannel(
      startTransport(new PortDriver(relay.port, [providerWorkerAttachment])),
      NO_CHECKS
    ).use(new Receiver());

    try {
      await user.send(new client.Add({ a: 1n, b: 2n }));
      await observer.send(new tracking.Echo({ value: 7 }));
      source.registerStrategy(new Snapshots(limits));
      observer.bindDelivery(tracking.Position, Snapshots, { limits, maxAge: 10_000 });
      for (let i = 0; i < 4; i++) send(i);
      for (let entityId = 0; entityId < 4; entityId++) {
        observer.offerDelivery(new tracking.Position({ entityId, text: text.slice(0, 40_000) }));
      }

      observer.flushDelivery();
      await vi.waitFor(() => expect([events, logger.loggedTexts.length]).toEqual([20, 20]), { timeout: 4000 });
      expect(keysDuringTraffic).toEqual([0, 1, 2, 3]);
      expect(keys).toEqual(keysDuringTraffic);
      expect(source.getDeliveryStats(Snapshots)?.pendingBytes).toBe(0);
    } finally {
      observer.close();
      tracker.close();
      user.close();
      calculator.close();
      relay.close(ErrorCode.ClosedChannel);
      port1.close();
      port2.close();
    }
  });
});
