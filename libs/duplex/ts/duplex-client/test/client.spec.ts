import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { describe, expect, it } from 'vitest';
import { ConnectionStateKind } from '@typeport/duplex-channel';
import { ErrorCode } from '@typeport/duplex-core';
import { BinaryWriter } from '@typeport/typecast-binary';

import { GENERATED_CODE_1_0, VersionConflict, type ClientOptions } from '../src/index.js';
import {
  Credentials,
  Denial,
  Login,
  LoginPeer,
  MemberChannel,
  Session
} from '@typeport/duplex-test-support/fixtures/login.client';
import { Ask, ClientChannel, PeerCheck, PeerCheckPeer } from '@typeport/duplex-test-support/fixtures/peers.client';
import { encodeAck, encodeRefuse, LoopbackDriver, NoticeRecorder } from './support/client.js';

describe('@typeport/duplex-client', () => {
  it('should export the 1.0 marker and compile and run with aliased client peer names', async () => {
    expect(GENERATED_CODE_1_0).toBe(true);

    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const recorder = new NoticeRecorder();
    const channel = new ClientChannel(transport, { healthCheck: false, routers: [recorder] });

    await new Promise<void>((resolve) => queueMicrotask(resolve));
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    expect(driver.sent.length).toBe(1);
    expect(channel.state.kind).toBe(ConnectionStateKind.Init);

    const pending = channel.send(new Ask({ text: 'ping' }));

    channel.close();
    await expect(pending).rejects.toThrow();
    await expect(channel.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
  });

  it('should narrow typed ack and refusal values for a handshake client', () => {
    const driver = new LoopbackDriver();
    const transport = startTransport(driver);
    const channel = new MemberChannel(transport, {
      healthCheck: false,
      open: new Credentials({ user: 'ada', token: 't0k' })
    });
    const openId = channel.state.kind === ConnectionStateKind.Init ? channel.state.id : -1;
    const ackWriter = new BinaryWriter();

    new Session({ greeting: 'welcome' }).write(ackWriter);
    driver.receiver!.receive(encodeAck(openId, 7, ackWriter.getBytes()));

    expect(channel.state.kind).toBe(ConnectionStateKind.Active);
    if (channel.state.kind === ConnectionStateKind.Active) {
      const greeting: string = channel.state.ack.greeting;

      expect(greeting).toBe('welcome');
    }

    channel.close();

    const denialDriver = new LoopbackDriver();
    const denialChannel = new MemberChannel(startTransport(denialDriver), {
      healthCheck: false,
      open: new Credentials({ user: 'ada', token: 'bad' })
    });
    const denialOpenId = denialChannel.state.kind === ConnectionStateKind.Init ? denialChannel.state.id : -1;
    const refusalWriter = new BinaryWriter();

    Denial.write(refusalWriter, Denial.WrongToken);
    denialDriver.receiver!.receive(encodeRefuse(denialOpenId, ErrorCode.Denial, 1, refusalWriter.getBytes()));

    expect(denialChannel.state.kind).toBe(ConnectionStateKind.Failure);
    if (denialChannel.state.kind === ConnectionStateKind.Failure) {
      const refusal: Denial | undefined = denialChannel.state.refusal;

      expect(refusal).toBe(Denial.WrongToken);
    }

    const mismatchDriver = new LoopbackDriver();
    const mismatchChannel = new MemberChannel(startTransport(mismatchDriver), {
      healthCheck: false,
      open: new Credentials({ user: 'ada', token: 't0k' })
    });
    const mismatchOpenId = mismatchChannel.state.kind === ConnectionStateKind.Init ? mismatchChannel.state.id : -1;

    mismatchDriver.receiver!.receive(encodeRefuse(mismatchOpenId, ErrorCode.VersionMismatch, 2));

    expect(mismatchChannel.state.kind).toBe(ConnectionStateKind.Failure);
    if (mismatchChannel.state.kind !== ConnectionStateKind.Failure) return;
    expect(mismatchChannel.state.versionRefusal?.conflict).toBe(VersionConflict.NewerProvider);
    expect(mismatchChannel.state.refusal).toBeUndefined();
  });

  it('should reject provider options and handshake handlers on client channels', () => {
    const transport = startTransport(new LoopbackDriver());

    const badProviderVariable = { handshakeHandlers: [] };
    const badMigrationVariable = { migrations: [] };
    const badOpenVariable = { open: 'unexpected' };

    const checkTypes = () => {
      // @ts-expect-error open is required when the protocol declares an Open payload
      new MemberChannel(transport);
      // @ts-expect-error open is required inside options
      new MemberChannel(transport, { healthCheck: false });

      // @ts-expect-error handshakeHandlers is forbidden on client options even via a variable
      const _a: ClientOptions<typeof PeerCheck, PeerCheckPeer.Client> = badProviderVariable;
      // @ts-expect-error migrations is forbidden on client options even via a variable
      const _b: ClientOptions<typeof PeerCheck, PeerCheckPeer.Client> = badMigrationVariable;
      // @ts-expect-error open is forbidden on a protocol without a declared Open payload
      const _c: ClientOptions<typeof PeerCheck, PeerCheckPeer.Client> = badOpenVariable;
      const _d: ClientOptions<typeof Login, LoginPeer.Member> = {
        open: new Credentials({ user: 'a', token: 'b' }),
        // @ts-expect-error handshakeHandlers is forbidden on login client options
        handshakeHandlers: []
      };

      void [_a, _b, _c, _d];
    };

    expect(checkTypes).toBeTypeOf('function');

    expect(() => new ClientChannel(transport, { handshakeHandlers: [] } as never)).toThrow(TypeError);
    expect(() => new ClientChannel(transport, { migrations: [] } as never)).toThrow(TypeError);
    expect(() => new ClientChannel(transport, { open: 'bad' } as never)).toThrow(TypeError);

    const mixedRouter = Object.assign(new NoticeRecorder(), {
      routeHandshake: () => undefined
    });

    expect(() => new ClientChannel(transport, { routers: [mixedRouter as never] })).toThrow(TypeError);
  });
});
