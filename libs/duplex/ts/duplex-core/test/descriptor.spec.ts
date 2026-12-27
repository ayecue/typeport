import { describe, expect, expectTypeOf, it } from 'vitest';

import {
  DEFAULT_HEALTH_CHECK,
  HandshakeValue,
  type AckOf,
  type Inbound,
  type IHandshake,
  type MessageOf,
  type OpenOf,
  type PeerOf,
  type Protocol,
  type RefusalOf,
  type RemoteOf,
  Role,
  SecurityLevel,
  type TransportFlavour
} from '../src/index.js';
import { Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ClientCommand, DemoHandshake, DemoProtocol, ProviderNotice } from './support/descriptor.js';

describe('Protocol descriptor contracts', () => {
  it('should infer peer remote message and inbound types from a protocol', () => {
    expectTypeOf<PeerOf<typeof DemoProtocol>>().toEqualTypeOf<Role>();
    expectTypeOf<RemoteOf<typeof DemoProtocol, Role.Client>>().toEqualTypeOf<Role.Provider>();
    expectTypeOf<RemoteOf<typeof DemoProtocol, Role.Provider>>().toEqualTypeOf<Role.Client>();
    expectTypeOf<MessageOf<typeof DemoProtocol>>().toEqualTypeOf<ProviderNotice | ClientCommand>();
    expectTypeOf<Inbound<typeof DemoProtocol, Role.Client>>().toEqualTypeOf<ProviderNotice>();
    expectTypeOf<Inbound<typeof DemoProtocol, Role.Provider>>().toEqualTypeOf<ClientCommand>();

    const inbound: Inbound<typeof DemoProtocol, Role.Client> = new ProviderNotice({ code: 7 });
    const message: MessageOf<typeof DemoProtocol> = inbound;

    expect(inbound.code).toBe(7);
    expect(message).toBeInstanceOf(ProviderNotice);
  });

  it('should infer handshake payload types from descriptors and default to undefined without a handshake', () => {
    expectTypeOf<OpenOf<typeof DemoProtocol>>().toEqualTypeOf<string>();
    expectTypeOf<AckOf<typeof DemoProtocol>>().toEqualTypeOf<number>();
    expectTypeOf<RefusalOf<typeof DemoProtocol>>().toEqualTypeOf<boolean>();
    expectTypeOf<OpenOf<typeof Tracking>>().toEqualTypeOf<undefined>();
    expectTypeOf<AckOf<typeof Tracking>>().toEqualTypeOf<undefined>();
    expectTypeOf<RefusalOf<typeof Tracking>>().toEqualTypeOf<undefined>();

    const handshake: IHandshake = DemoHandshake;

    expect(handshake.hasOpen).toBe(true);
    expect(handshake.payloads).toBeUndefined();
  });

  it('should assign fixed ordinals to handshake values', () => {
    expect(HandshakeValue.Open).toBe(0);
    expect(HandshakeValue.Ack).toBe(1);
    expect(HandshakeValue.Refusal).toBe(2);
  });

  it('should expose the default health check values and flavour overrides', () => {
    expect(DEFAULT_HEALTH_CHECK).toEqual({ interval: 5_000, unhealthyThreshold: 2, closeThreshold: 3 });
    expect(DEFAULT_HEALTH_CHECK.unhealthyThreshold).toBeLessThan(DEFAULT_HEALTH_CHECK.closeThreshold);

    const flavour = {
      healthCheck: false,
      streamWindow: 65_536,
      timeout: 1_000,
      maxMessage: 4096
    } satisfies TransportFlavour;
    const partial = { healthCheck: { interval: 100 } } satisfies TransportFlavour;
    const defaultFlavour = {} satisfies TransportFlavour;

    expect(flavour.healthCheck).toBe(false);
    expect(flavour.streamWindow).toBe(65_536);
    expect(partial.healthCheck).toEqual({ interval: 100 });
    expect('healthCheck' in defaultFlavour).toBe(false);
  });

  it('should describe security levels and capability requirements on protocols', () => {
    const security: SecurityLevel = SecurityLevel.Encrypted;
    const signedProtocol: Protocol = {
      ...DemoProtocol,
      security,
      signed: true,
      requiredCapabilities: 5
    };

    expect(signedProtocol.security).toBe(SecurityLevel.Encrypted);
    expect(signedProtocol.signed).toBe(true);
    expect(signedProtocol.requiredCapabilities).toBe(5);
    expect('security' in DemoProtocol).toBe(false);
  });
});
