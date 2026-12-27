import type {
  ChannelOptions,
  IncomingStream,
  NextHandler,
  ResponseWriter,
  RouteContext
} from '@typeport/duplex-channel';
import { HandshakeDenial, type HandshakeHandler } from '@typeport/duplex-provider';
import { ChannelError, type Transport } from '@typeport/duplex-transport';

import * as calcClient from '../fixtures/calculator.client.generated.js';
import * as calcProvider from '../fixtures/calculator.provider.generated.js';
import { CalculationMigration1 } from '../fixtures/calculator.provider.migration.generated.js';
import * as calcV2Provider from '../fixtures/calculator.v2.provider.generated.js';
import * as loginProvider from '../fixtures/login.provider.generated.js';
import * as trackingProvider from '../fixtures/tracking.provider.generated.js';
import * as vaultProvider from '../fixtures/vault.provider.generated.js';

export class DivisionRouter extends calcProvider.CalculatorRouter {
  channel?: calcProvider.CalculatorChannel;

  override handleLog(): void {}

  override handleAdd(message: calcProvider.Add): bigint {
    return message.a + message.b;
  }

  override async handleDivide(
    message: calcProvider.Divide,
    _next: NextHandler<calcProvider.Quotient>,
    context: RouteContext
  ): Promise<calcProvider.Quotient> {
    if (message.divisor === 0n) throw ChannelError.fail(calcProvider.DivisionFailure.ByZero);

    const approved = await this.channel!.send(
      new calcProvider.Confirm({ question: `divide ${message.dividend} by ${message.divisor}?` }),
      { signal: context.signal }
    );

    if (!approved) throw ChannelError.fail(calcProvider.DivisionFailure.Refusal);

    return new calcProvider.Quotient.WithRemainder({
      value: message.dividend / message.divisor,
      remainder: message.dividend % message.divisor
    });
  }

  override async handleCount(
    message: calcProvider.Count,
    writer: ResponseWriter<calcProvider.Phase, number>
  ): Promise<bigint> {
    await writer.start(calcProvider.Phase.Active);

    let total = 0n;

    for (let number = 1; number <= message.to; number++) {
      await writer.send(number);
      total += BigInt(number);
    }

    return total;
  }

  override async handleSum(_message: calcProvider.Sum, reader: IncomingStream<void, bigint>): Promise<bigint> {
    let total = 0n;

    for await (const term of reader) total += term;

    return total;
  }
}

export class ConfirmationPolicy extends calcClient.UserRouter {
  readonly #approvedPrefix: string;
  readonly observed: string[] = [];

  constructor(approvedPrefix = '') {
    super();
    this.#approvedPrefix = approvedPrefix;
  }

  override handleConfirm(message: calcClient.Confirm): boolean {
    this.observed.push(message.question);

    return this.#approvedPrefix.length === 0 || message.question.startsWith(this.#approvedPrefix);
  }
}

export function attachCalculatorProvider(
  transport: Transport,
  options: Partial<ChannelOptions> = {}
): calcProvider.CalculatorChannel {
  const router = new DivisionRouter();
  const channel = new calcProvider.CalculatorChannel(transport, {
    streamWindow: 8,
    healthCheck: false,
    ...options,
    routers: [router]
  });

  router.channel = channel;

  return channel;
}

export class LoginAuthenticator implements HandshakeHandler<loginProvider.Credentials, loginProvider.Session> {
  routeHandshake(open: loginProvider.Credentials): loginProvider.Session {
    if (open.user !== 'ada') throw HandshakeDenial.create(loginProvider.Denial.UnknownUser);
    if (open.token !== 't0k') throw HandshakeDenial.create(loginProvider.Denial.WrongToken);

    return new loginProvider.Session({ greeting: `hello, ${open.user}` });
  }
}

export class LoginDirectoryRouter extends loginProvider.ServiceRouter {
  override handleWhoami(): string {
    return 'ada';
  }
}

export class VaultKeeperRouter extends vaultProvider.KeeperRouter {
  override handleReveal(message: vaultProvider.Reveal): string {
    return `the ${message.name}`;
  }
}

export class EchoTrackerRouter extends trackingProvider.TrackerRouter {
  override handleEvent(): void {}

  override handlePosition(): void {}

  override handleEcho(message: trackingProvider.Echo): number {
    return message.value;
  }
}

export interface ProviderBundle {
  readonly calculator: calcProvider.CalculatorChannel;
  readonly login: loginProvider.ServiceChannel;
  readonly tracking: trackingProvider.TrackerChannel;
  readonly vault?: vaultProvider.KeeperChannel;
}

export function attachAllProviders(
  transport: Transport,
  secure = false,
  options: Partial<ChannelOptions> = {}
): ProviderBundle {
  const baseOptions: Partial<ChannelOptions> = {
    streamWindow: 8,
    healthCheck: false,
    ...options
  };
  const calculator = attachCalculatorProvider(transport, baseOptions);
  const login = new loginProvider.ServiceChannel(transport, {
    ...baseOptions,
    handshakeHandlers: [new LoginAuthenticator()],
    routers: [new LoginDirectoryRouter()]
  });
  const tracking = new trackingProvider.TrackerChannel(transport, {
    ...baseOptions,
    routers: [new EchoTrackerRouter()]
  });
  const vault = secure
    ? new vaultProvider.KeeperChannel(transport, {
        ...baseOptions,
        routers: [new VaultKeeperRouter()]
      })
    : undefined;

  return {
    calculator,
    login,
    tracking,
    ...(vault !== undefined ? { vault } : {})
  };
}

export class Upgrade extends CalculationMigration1 {
  override migrateAdd(message: calcProvider.Add): calcV2Provider.Add {
    return new calcV2Provider.Add({ terms: [message.a, message.b] });
  }
}

export class DivisionV2Router extends calcV2Provider.CalculatorRouter {
  channel?: calcV2Provider.CalculatorChannel;

  override handleLog(): void {}

  override handleAdd(message: calcV2Provider.Add): bigint {
    return message.terms.reduce((sum, term) => sum + term, 0n);
  }

  override async handleDivide(
    message: calcV2Provider.Divide,
    _next: NextHandler<calcV2Provider.Quotient>,
    context: RouteContext
  ): Promise<calcV2Provider.Quotient> {
    if (message.divisor === 0n) throw ChannelError.fail(calcV2Provider.DivisionFailure.ByZero);

    const approved = await this.channel!.send(
      new calcV2Provider.Confirm({ question: `divide ${message.dividend} by ${message.divisor}?` }),
      { signal: context.signal }
    );

    if (!approved) throw ChannelError.fail(calcV2Provider.DivisionFailure.Refusal);

    return new calcV2Provider.Quotient.WithRemainder({
      value: message.dividend / message.divisor,
      remainder: message.dividend % message.divisor
    });
  }

  override async handleCount(
    message: calcV2Provider.Count,
    writer: ResponseWriter<calcV2Provider.Phase, number>
  ): Promise<bigint> {
    await writer.start(calcV2Provider.Phase.Active);

    let total = 0n;

    for (let number = 1; number <= message.to; number++) {
      await writer.send(number);
      total += BigInt(number);
    }

    return total;
  }

  override async handleSum(_message: calcV2Provider.Sum, reader: IncomingStream<void, bigint>): Promise<bigint> {
    let total = 0n;

    for await (const term of reader) total += term;

    return total;
  }
}

export function attachCalculatorV2Provider(
  transport: Transport,
  withMigration = true,
  options: Partial<ChannelOptions> = {}
): calcV2Provider.CalculatorChannel {
  const router = new DivisionV2Router();
  const channel = new calcV2Provider.CalculatorChannel(transport, {
    streamWindow: 8,
    healthCheck: false,
    ...options,
    routers: [router],
    migrations: withMigration ? [new Upgrade()] : []
  });

  router.channel = channel;

  return channel;
}

export function attachCalculatorClient(
  transport: Transport,
  policy: ConfirmationPolicy = new ConfirmationPolicy(),
  options: Partial<ChannelOptions> = {}
): calcClient.UserChannel {
  return new calcClient.UserChannel(transport, {
    streamWindow: 8,
    healthCheck: false,
    ...options,
    routers: [policy]
  });
}
