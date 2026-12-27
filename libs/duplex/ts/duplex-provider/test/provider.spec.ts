import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { describe, expect, it } from 'vitest';
import { ConnectionStateKind } from '@typeport/duplex-channel';
import { ErrorCode } from '@typeport/duplex-core';
import { BinaryWriter } from '@typeport/typecast-binary';

import { GENERATED_CODE_1_0, HandshakeDenial, type HandshakeHandler, type ProviderOptions } from '../src/index.js';
import {
  Credentials,
  Denial,
  Login,
  LoginPeer,
  ServiceChannel,
  Session
} from '@typeport/duplex-test-support/fixtures/login.provider';
import { PeerCheck, PeerCheckPeer, ProviderChannel } from '@typeport/duplex-test-support/fixtures/peers.provider';
import {
  EchoProviderRouter,
  encodeClose,
  encodeOpen,
  encodeWhoamiRequest,
  LoopbackDriver,
  settle,
  WhoamiRouter
} from './support/provider.js';

describe('@typeport/duplex-provider', () => {
  it('should export the 1.0 marker and automatically accept protocols without a handshake', async () => {
    expect(GENERATED_CODE_1_0).toBe(true);

    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const channel = new ProviderChannel(transport, {
      healthCheck: false,
      routers: [new EchoProviderRouter()]
    });

    await settle();
    driver.receiver!.receive(encodeOpen(PeerCheck.channelId, PeerCheck.versions[0].fingerprint, 1));
    await settle();

    expect(channel.state.kind).toBe(ConnectionStateKind.Active);
    expect(channel.connection).toBeDefined();
    channel.close();
  });

  it('should run independent open handlers in order allow late message routers and preserve auth across relisten', async () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const seenUsers: string[] = [];
    const audit: HandshakeHandler<Credentials, Session> = {
      routeHandshake(open, next) {
        seenUsers.push(`audit:${open.user}`);

        return next();
      }
    };
    const authenticate: HandshakeHandler<Credentials, Session> = {
      routeHandshake(open) {
        seenUsers.push(`auth:${open.user}`);
        if (open.token !== 't0k') throw HandshakeDenial.create(Denial.WrongToken);

        return new Session({ greeting: `hi ${open.user}` });
      }
    };
    const handlers: HandshakeHandler<Credentials, Session>[] = [audit, authenticate];
    const channel = new ServiceChannel(transport, {
      healthCheck: false,
      handshakeHandlers: handlers
    });

    // Mutating the caller array after construction must not affect the provider's snapshot.
    handlers.length = 0;

    await settle();

    const lateRouter = new WhoamiRouter('ada');

    channel.use(lateRouter);

    const openPayload = new BinaryWriter();

    new Credentials({ user: 'ada', token: 't0k' }).write(openPayload);

    driver.receiver!.receive(encodeOpen(Login.channelId, Login.versions[0].fingerprint, 10, openPayload.getBytes()));
    await settle();

    const firstConnection = channel.connection;

    expect(firstConnection).toBeDefined();
    expect(seenUsers).toEqual(['audit:ada', 'auth:ada']);

    driver.sent.length = 0;
    driver.receiver!.receive(encodeWhoamiRequest(firstConnection!, 0));
    await settle();
    expect(driver.sent.length).toBeGreaterThan(0);

    driver.receiver!.receive(encodeClose(Login.channelId, firstConnection!, ErrorCode.ClosedChannel));
    await settle();
    expect(channel.connection).toBeUndefined();

    driver.receiver!.receive(encodeOpen(Login.channelId, Login.versions[0].fingerprint, 11, openPayload.getBytes()));
    await settle();
    expect(channel.connection).toBeDefined();
    expect(seenUsers).toEqual(['audit:ada', 'auth:ada', 'audit:ada', 'auth:ada']);
    channel.close();
  });

  it('should validate all handlers before reserving the route', async () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const open = { routeHandshake: () => new Session({ greeting: 'hello' }) };
    const router = new WhoamiRouter('ada');

    for (const handler of [null, undefined, {}, { routeHandshake: false }]) {
      expect(() => new ServiceChannel(transport, { handshakeHandlers: [open, handler as never] })).toThrow(TypeError);
    }

    for (const handler of [null, undefined, {}, { route: false }]) {
      expect(() => new ServiceChannel(transport, { routers: [router, handler as never] })).toThrow(TypeError);
    }

    await settle();
    expect(driver.sent).toHaveLength(0);

    const channel = new ServiceChannel(transport, { healthCheck: false, handshakeHandlers: [open], routers: [router] });

    await settle();
    expect(driver.sent).toHaveLength(1);
    channel.close();
  });

  it('should reject late handshake handlers mixed routers and wrong role options without mutating the chain', () => {
    const transport = startTransport(new LoopbackDriver());
    const channel = new ServiceChannel(transport, { healthCheck: false });
    const goodRouter = new WhoamiRouter('first');
    const mixedRouter = Object.assign(new WhoamiRouter('mixed'), {
      routeHandshake: () => new Session({ greeting: 'nope' })
    });

    const checkTypes = () => {
      const badOpen = { open: new Credentials({ user: 'a', token: 'b' }) };
      const badHandlers = { handshakeHandlers: [] };

      // @ts-expect-error open is forbidden on provider options even via a variable
      const _a: ProviderOptions<typeof Login, LoginPeer.Service> = badOpen;
      // @ts-expect-error handshakeHandlers is forbidden on a protocol without a declared handshake
      const _b: ProviderOptions<typeof PeerCheck, PeerCheckPeer.Provider> = badHandlers;

      // @ts-expect-error mixed router with routeHandshake cannot be passed to use()
      channel.use(mixedRouter);

      void [_a, _b];
    };

    expect(checkTypes).toBeTypeOf('function');

    expect(() => channel.use(goodRouter, mixedRouter as never)).toThrow(TypeError);
    expect(() => new ServiceChannel(startTransport(new LoopbackDriver()), { open: 'bad' } as never)).toThrow(TypeError);
    expect(() => new ProviderChannel(startTransport(new LoopbackDriver()), { handshakeHandlers: [] } as never)).toThrow(
      TypeError
    );

    channel.close();
  });
});
