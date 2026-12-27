import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { onTestFinished } from 'vitest';

import { HandshakeDenial, type HandshakeHandler } from '@typeport/duplex-provider';
import { Credentials, Denial, Session } from '@typeport/duplex-test-support/fixtures/login.provider';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import * as service from '@typeport/duplex-test-support/fixtures/login.provider';
import { NO_CHECKS, UntrackedPortDriver } from '@typeport/duplex-test-support/harness/channel';

export class Authenticator implements HandshakeHandler<Credentials, Session> {
  routeHandshake({ user, token }: Credentials): Session | Promise<Session> {
    if (user !== 'ada') throw HandshakeDenial.create(Denial.UnknownUser);
    if (token !== 't0k') throw HandshakeDenial.create(Denial.WrongToken);

    return new Session({ greeting: `hello, ${user}` });
  }
}

export class Directory extends service.ServiceRouter {
  override handleWhoami(): string {
    return 'ada';
  }
}

export class Doorman implements HandshakeHandler<Credentials, Session> {
  routeHandshake({ user }: Credentials): Session {
    return new Session({ greeting: `hello, ${user}` });
  }
}

export function createLoginPair(
  user: string,
  token: string,
  handshakeHandlers: readonly HandshakeHandler<Credentials, Session>[] = [],
  routers: readonly service.ServiceRouter[] = []
) {
  const ports = new MessageChannel();
  const provider = new service.ServiceChannel(startTransport(new UntrackedPortDriver(ports.port2)), {
    ...NO_CHECKS,
    handshakeHandlers,
    routers
  });
  const client = new member.MemberChannel(startTransport(new UntrackedPortDriver(ports.port1)), {
    ...NO_CHECKS,
    open: new member.Credentials({ user, token })
  });

  onTestFinished(() => {
    client.close();
    provider.close();
    ports.port1.close();
    ports.port2.close();
  });

  return { client, provider };
}
