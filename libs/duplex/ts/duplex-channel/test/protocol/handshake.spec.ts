import { describe, expect, expectTypeOf, it } from 'vitest';

import { BinaryPayloadCodec } from '../../src/index.js';
import { HandshakeValue, type AckOf, type OpenOf, type RefusalOf } from '@typeport/duplex-core';
import { HandshakePayload } from '../../src/codec/value.js';
import * as calculator from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as client from '@typeport/duplex-test-support/fixtures/login.client';
import * as provider from '@typeport/duplex-test-support/fixtures/login.provider';
import { MARKER, MarkerPayloadCodec } from '../support/marker-codec.js';

describe('handshake payloads', () => {
  it('should infer all payload types without storing them', () => {
    expectTypeOf<OpenOf<typeof client.Login>>().toEqualTypeOf<client.Credentials>();
    expectTypeOf<AckOf<typeof client.Login>>().toEqualTypeOf<client.Session>();
    expectTypeOf<RefusalOf<typeof client.Login>>().toEqualTypeOf<client.Denial>();
    expectTypeOf<OpenOf<typeof provider.Login>>().toEqualTypeOf<provider.Credentials>();
    expectTypeOf<AckOf<typeof provider.Login>>().toEqualTypeOf<provider.Session>();
    expectTypeOf<RefusalOf<typeof provider.Login>>().toEqualTypeOf<provider.Denial>();
    expectTypeOf<OpenOf<typeof calculator.Calculation>>().toEqualTypeOf<undefined>();
    expectTypeOf<AckOf<typeof calculator.Calculation>>().toEqualTypeOf<undefined>();
    expectTypeOf<RefusalOf<typeof calculator.Calculation>>().toEqualTypeOf<undefined>();
    expect(client.Login.handshake).not.toHaveProperty('payloads');
    expect(provider.Login.handshake).not.toHaveProperty('payloads');
  });

  it('should round trip local operations with a custom codec and reject trailing bytes', () => {
    const codec = new MarkerPayloadCodec();
    const member = new HandshakePayload(client.Login.handshake, codec);
    const service = new HandshakePayload(provider.Login.handshake, codec);
    const credentials = new client.Credentials({ user: 'ada', token: 't0k' });
    const session = new provider.Session({ greeting: 'hello' });
    const open = member.encode(HandshakeValue.Open, credentials);
    const ack = service.encode(HandshakeValue.Ack, session);
    const refusal = service.encode(HandshakeValue.Refusal, provider.Denial.WrongToken);

    expect([open[0], ack[0], refusal[0]]).toEqual([MARKER, MARKER, MARKER]);
    expect(service.decode(HandshakeValue.Open, open)).toEqual(credentials);
    expect(member.decode(HandshakeValue.Ack, ack)).toEqual(session);
    expect(member.decode(HandshakeValue.Refusal, refusal)).toBe(client.Denial.WrongToken);
    expect(() => service.decode(HandshakeValue.Open, new Uint8Array([...open, 0]))).toThrow(RangeError);
    expect(() => member.decode(HandshakeValue.Ack, new Uint8Array([...ack, 0]))).toThrow(RangeError);
    expect(() => member.decode(HandshakeValue.Refusal, new Uint8Array([...refusal, 0]))).toThrow(RangeError);
  });

  it('should reject binary operations unavailable on the local handshake', () => {
    const member = new HandshakePayload(client.Login.handshake, BinaryPayloadCodec.INSTANCE);
    const service = new HandshakePayload(provider.Login.handshake, BinaryPayloadCodec.INSTANCE);
    const empty = new Uint8Array();

    expect(() => member.decode(HandshakeValue.Open, empty)).toThrow(/no reader/);
    expect(() => service.encode(HandshakeValue.Open, undefined)).toThrow(/no writer/);
    for (const kind of [HandshakeValue.Ack, HandshakeValue.Refusal]) {
      expect(() => member.encode(kind, undefined)).toThrow(/no writer/);
      expect(() => service.decode(kind, empty)).toThrow(/no reader/);
    }
  });
});
