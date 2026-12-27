import type { Driver, Transport } from '@typeport/duplex-transport';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import * as service from '@typeport/duplex-test-support/fixtures/login.provider';
import { Adder, InvalidAdder } from '@typeport/duplex-test-support/harness/channel';

// Checked by `pnpm typecheck`; never run.
export function checkChannelTypes(
  driver: Driver,
  transport: Transport,
  user: client.UserChannel,
  calculator: provider.CalculatorChannel
) {
  // @ts-expect-error: generated channels require an explicit Transport, not a Driver
  new client.UserChannel(driver);
  // @ts-expect-error: generated channels require an explicit Transport, not a Driver
  new provider.CalculatorChannel(driver);
  // @ts-expect-error: a protocol with a declared Open payload requires `open`
  new member.MemberChannel(transport);
  // @ts-expect-error: a protocol without a handshake forbids `handshakeHandlers`
  new provider.CalculatorChannel(transport, { handshakeHandlers: [] });

  const providerOnlyVariable = { handshakeHandlers: [] };
  const clientOnlyVariable = { open: new member.Credentials({ user: 'a', token: 'b' }) };

  // @ts-expect-error: forbidden provider options are rejected even on assigned variables
  new client.UserChannel(transport, providerOnlyVariable);
  // @ts-expect-error: forbidden client options are rejected even on assigned variables
  new service.ServiceChannel(transport, clientOnlyVariable);

  // @ts-expect-error: the provider sends `Confirm`, not the client
  void user.send(new client.Confirm({ question: '?' }));
  // @ts-expect-error: `Add` takes numbers
  void user.send(new client.Add({ a: '1n', b: 2n }));

  // @ts-expect-error: a notification has no response
  const notification: Promise<unknown> = user.send(new client.Log({ text: '' }));

  void notification;
  // @ts-expect-error: the provider's router routes what the provider handles
  user.use(new Adder());
  calculator.use(new InvalidAdder());

  // @ts-expect-error: handshake handlers cannot be passed to `use`
  calculator.use(Object.assign(new Adder(), { routeHandshake: () => undefined }));
}
