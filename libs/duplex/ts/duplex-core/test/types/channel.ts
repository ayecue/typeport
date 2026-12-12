import * as client from '../calculator.client.generated.js';
import * as provider from '../calculator.provider.generated.js';
import { Adder, InvalidAdder } from '../support/channel.js';

// Checked by `pnpm typecheck`; never run.
export function checkChannelTypes(user: client.UserChannel, calculator: provider.CalculatorChannel) {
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
}
