import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { describe, expect, expectTypeOf, it, vi } from 'vitest';
import { ConnectionStateKind } from '@typeport/duplex-channel';
import type { AckOf, OpenOf, RefusalOf } from '@typeport/duplex-core';
import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

import { ClientChannel } from '../src/index.js';
import * as ack from '@typeport/duplex-test-support/fixtures/ack.client';
import * as ackRefusal from '@typeport/duplex-test-support/fixtures/ack-refusal.client';
import { Credentials, MemberChannel, Session } from '@typeport/duplex-test-support/fixtures/login.client';
import * as requestOnly from '@typeport/duplex-test-support/fixtures/open.client';
import * as openAck from '@typeport/duplex-test-support/fixtures/open-ack.client';
import * as openRefusal from '@typeport/duplex-test-support/fixtures/open-refusal.client';
import * as refusal from '@typeport/duplex-test-support/fixtures/refusal.client';
import { encodeAck, LoopbackDriver } from './support/client.js';

describe('client handshake options', () => {
  it('should preserve nullable and empty payloads in partial handshakes', () => {
    expectTypeOf<OpenOf<typeof requestOnly.Access>>().toEqualTypeOf<boolean | null>();
    expectTypeOf<AckOf<typeof requestOnly.Access>>().toEqualTypeOf<undefined>();
    expectTypeOf<RefusalOf<typeof requestOnly.Access>>().toEqualTypeOf<undefined>();
    expectTypeOf<OpenOf<typeof ackRefusal.Access>>().toEqualTypeOf<undefined>();
    expectTypeOf<AckOf<typeof ackRefusal.Access>>().toEqualTypeOf<string>();
    expectTypeOf<RefusalOf<typeof ackRefusal.Access>>().toEqualTypeOf<ackRefusal.Denial>();

    const writer = new BinaryWriter();

    ackRefusal.Access.handshake.writeOpen(writer, undefined);
    expect(writer.getBytes()).toHaveLength(0);

    const reader = new BinaryReader(writer.getBytes());

    expect(requestOnly.Access.handshake.readAck(reader)).toBeUndefined();
    expect(requestOnly.Access.handshake.readRefusal(reader)).toBeUndefined();
    reader.verifyEnd();
  });

  it('should reject missing open before attaching or encoding', () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const start = vi.spyOn(driver, 'open');
    const encode = vi.spyOn(requestOnly.Access.handshake, 'writeOpen');

    class MissingOpen extends ClientChannel<typeof requestOnly.Access, requestOnly.AccessPeer.Member> {
      constructor() {
        // @ts-expect-error A subclass must supply options for a declared Open.
        super(transport, requestOnly.Access, requestOnly.AccessPeer.Member);
      }
    }

    expect(() => new MissingOpen()).toThrow(/requires a handshake payload/);
    // @ts-expect-error The generated constructor requires options too.
    expect(() => new requestOnly.MemberChannel(transport)).toThrow(/requires a handshake payload/);
    // @ts-expect-error Nullable Open still requires an explicit value.
    expect(() => new requestOnly.MemberChannel(transport, { open: undefined })).toThrow(/requires a handshake payload/);
    // @ts-expect-error An Ack declaration does not make Open optional.
    expect(() => new openAck.MemberChannel(transport)).toThrow(/requires a handshake payload/);
    // @ts-expect-error A refusal declaration does not make Open optional.
    expect(() => new openRefusal.MemberChannel(transport)).toThrow(/requires a handshake payload/);
    // @ts-expect-error Other options cannot replace the Open payload.
    expect(() => new MemberChannel(transport, { healthCheck: false })).toThrow(/requires a handshake payload/);
    expect(encode).not.toHaveBeenCalled();
    expect(start).not.toHaveBeenCalled();
    expect(driver.sent).toHaveLength(0);

    expectTypeOf<typeof requestOnly.Access.handshake.hasOpen>().toEqualTypeOf<true>();
    new openAck.MemberChannel(transport, { open: false }).close();
    new openRefusal.MemberChannel(transport, { open: null }).close();
    for (const open of [false, null]) {
      const channel = new requestOnly.MemberChannel(transport, { open, healthCheck: false });

      expect(encode).toHaveBeenLastCalledWith(expect.any(BinaryWriter), open);
      channel.close();
    }
  });

  it('should forbid open on reply only handshakes and preserve a sibling', () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const start = vi.spyOn(driver, 'open');
    const unexpected = { open: false, healthCheck: false } as const;

    // @ts-expect-error Ack alone does not declare Open.
    expect(() => new ack.MemberChannel(transport, { open: null })).toThrow(/does not declare a handshake payload/);
    expect(start).not.toHaveBeenCalled();

    const sibling = new MemberChannel(transport, {
      healthCheck: false,
      open: new Credentials({ user: 'ada', token: 't0k' })
    });
    const receiver = driver.receiver;
    const openId = sibling.state.kind === ConnectionStateKind.Init ? sibling.state.id : -1;

    // @ts-expect-error An assigned options object cannot supply Open for Ack alone.
    expect(() => new ack.MemberChannel(transport, unexpected)).toThrow(/does not declare a handshake payload/);
    // @ts-expect-error Refusal alone does not declare Open.
    expect(() => new refusal.MemberChannel(transport, unexpected)).toThrow(/does not declare a handshake payload/);
    // @ts-expect-error Ack and refusal together do not declare Open.
    expect(() => new ackRefusal.MemberChannel(transport, unexpected)).toThrow(/does not declare a handshake payload/);
    expect(getTransportMetrics(transport)!.read().attachedChannels).toBe(1);
    expect(driver.receiver).toBe(receiver);
    expect(start).toHaveBeenCalledTimes(1);

    const writer = new BinaryWriter();

    new Session({ greeting: 'welcome' }).write(writer);
    receiver!.receive(encodeAck(openId, 7, writer.getBytes()));
    expect(sibling.state.kind).toBe(ConnectionStateKind.Active);
    expectTypeOf<typeof ack.Access.handshake.hasOpen>().toEqualTypeOf<false>();
    expectTypeOf<typeof refusal.Access.handshake.hasOpen>().toEqualTypeOf<false>();
    expectTypeOf<typeof ackRefusal.Access.handshake.hasOpen>().toEqualTypeOf<false>();
    new ack.MemberChannel(transport).close();
    new refusal.MemberChannel(transport).close();
    new ackRefusal.MemberChannel(transport, { healthCheck: false }).close();
    sibling.close();
  });
});
