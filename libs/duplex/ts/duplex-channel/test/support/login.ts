import { startTransport } from './transport.js';
import { onTestFinished } from 'vitest';

import { OpenDenial, type OpenHandler } from '@typeport/duplex-provider';
import { Credentials, Denial, Session } from '../login.provider.generated.js';
import * as member from '../login.client.generated.js';
import * as service from '../login.provider.generated.js';
import { NO_CHECKS, UntrackedPortDriver } from './channel.js';

export class Authenticator implements OpenHandler<Credentials, Session> {
  routeOpen({ user, token }: Credentials): Session | Promise<Session> {
    if (user !== 'ada') throw OpenDenial.create(Denial.UnknownUser);
    if (token !== 't0k') throw OpenDenial.create(Denial.WrongToken);

    return new Session({ greeting: `hello, ${user}` });
  }
}

export class Directory extends service.ServiceRouter {
  override handleWhoami(): string {
    return 'ada';
  }
}

export class Doorman implements OpenHandler<Credentials, Session> {
  routeOpen({ user }: Credentials): Session {
    return new Session({ greeting: `hello, ${user}` });
  }
}

export function createLoginPair(
  user: string,
  token: string,
  openHandlers: readonly OpenHandler<Credentials, Session>[] = [],
  routers: readonly service.ServiceRouter[] = []
) {
  const ports = new MessageChannel();
  const provider = new service.ServiceChannel(startTransport(new UntrackedPortDriver(ports.port2)), {
    ...NO_CHECKS,
    openHandlers,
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
