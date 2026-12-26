import { startTransport } from '../../duplex-channel/test/support/transport.js';
import { describe, expect, it } from 'vitest';
import { ConnectionStateKind } from '@typeport/duplex-channel';
import { ErrorCode } from '@typeport/duplex-core';
import { BinaryWriter } from '@typeport/typecast-binary';

import { GENERATED_CODE_1_0, OpenDenial, type OpenHandler, type ProviderOptions } from '../src/index.js';
import { Credentials, Denial, Login, LoginPeer, ServiceChannel, Session } from './login.provider.generated.js';
import { PeerCheck, PeerCheckPeer, ProviderChannel } from './peers.provider.generated.js';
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
  it('should_export_the_1_0_marker_and_automatically_accept_protocols_without_a_handshake', async () => {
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

  it('should_run_independent_open_handlers_in_order_allow_late_message_routers_and_preserve_auth_across_relisten', async () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const seenUsers: string[] = [];
    const audit: OpenHandler<Credentials, Session> = {
      routeOpen(open, next) {
        seenUsers.push(`audit:${open.user}`);

        return next();
      }
    };
    const authenticate: OpenHandler<Credentials, Session> = {
      routeOpen(open) {
        seenUsers.push(`auth:${open.user}`);
        if (open.token !== 't0k') throw OpenDenial.create(Denial.WrongToken);

        return new Session({ greeting: `hi ${open.user}` });
      }
    };
    const handlers: OpenHandler<Credentials, Session>[] = [audit, authenticate];
    const channel = new ServiceChannel(transport, {
      healthCheck: false,
      openHandlers: handlers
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

  it('should_validate_all_handlers_before_reserving_the_route', async () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const open = { routeOpen: () => new Session({ greeting: 'hello' }) };
    const router = new WhoamiRouter('ada');

    for (const handler of [null, undefined, {}, { routeOpen: false }]) {
      expect(() => new ServiceChannel(transport, { openHandlers: [open, handler as never] })).toThrow(TypeError);
    }

    for (const handler of [null, undefined, {}, { route: false }]) {
      expect(() => new ServiceChannel(transport, { routers: [router, handler as never] })).toThrow(TypeError);
    }

    await settle();
    expect(driver.sent).toHaveLength(0);

    const channel = new ServiceChannel(transport, { healthCheck: false, openHandlers: [open], routers: [router] });

    await settle();
    expect(driver.sent).toHaveLength(1);
    channel.close();
  });

  it('should_reject_late_opening_handlers_mixed_routers_and_wrong_role_options_without_mutating_the_chain', () => {
    const transport = startTransport(new LoopbackDriver());
    const channel = new ServiceChannel(transport, { healthCheck: false });
    const goodRouter = new WhoamiRouter('first');
    const mixedRouter = Object.assign(new WhoamiRouter('mixed'), {
      routeOpen: () => new Session({ greeting: 'nope' })
    });

    const checkTypes = () => {
      const badOpen = { open: new Credentials({ user: 'a', token: 'b' }) };
      const badHandlers = { openHandlers: [] };

      // @ts-expect-error open is forbidden on provider options even via a variable
      const _a: ProviderOptions<typeof Login, LoginPeer.Service> = badOpen;
      // @ts-expect-error openHandlers is forbidden on a protocol without a declared handshake
      const _b: ProviderOptions<typeof PeerCheck, PeerCheckPeer.Provider> = badHandlers;

      // @ts-expect-error mixed router with routeOpen cannot be passed to use()
      channel.use(mixedRouter);

      void [_a, _b];
    };

    expect(checkTypes).toBeTypeOf('function');

    expect(() => channel.use(goodRouter, mixedRouter as never)).toThrow(TypeError);
    expect(() => new ServiceChannel(startTransport(new LoopbackDriver()), { open: 'bad' } as never)).toThrow(TypeError);
    expect(() => new ProviderChannel(startTransport(new LoopbackDriver()), { openHandlers: [] } as never)).toThrow(
      TypeError
    );

    channel.close();
  });
});
