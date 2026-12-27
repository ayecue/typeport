import { test } from 'vitest';

import { client, provider } from '../support/calculator.mjs';
import { createConnectedPair } from '../support/link.mjs';

const COUNT = 1000;

class Countdown {
  #remainingCount = 0;
  #resolve: (() => void) | undefined;

  expect(count: number): Promise<void> {
    this.#remainingCount = count;

    return new Promise((resolve) => (this.#resolve = resolve));
  }

  decrement(): void {
    if (--this.#remainingCount !== 0) return;
    this.#resolve?.();
  }
}

class LogCounter extends provider.CalculatorRouter {
  constructor(private readonly countdown: Countdown) {
    super();
  }

  override handleLog(message: provider.Log): void {
    if (message.text.length === 0) throw new Error('incomplete notification');
    this.countdown.decrement();
  }
}

class ProgressCounter extends client.UserRouter {
  constructor(private readonly countdown: Countdown) {
    super();
  }

  override handleProgress(message: client.Progress): void {
    if (message.steps.length !== 2) throw new Error('incomplete notification');
    this.countdown.decrement();
  }
}

test(`should deliver ${COUNT} notifications`, async ({ bench }) => {
  const countdown = new Countdown();
  const { user, calculator } = await createConnectedPair(new LogCounter(countdown));
  const log = new client.Log({ text: 'a line for the log' });
  const progress = new provider.Progress({
    phase: provider.Phase.Active,
    doneShare: 0.5,
    steps: [
      new provider.Step({
        name: 'divide',
        result: new provider.Quotient.WithRemainder({ value: 2n, remainder: 1n })
      }),
      new provider.Step({ name: 'wait', result: null })
    ],
    counts: { divisions: 1, waits: 2 },
    note: 'almost'
  });

  user.use(new ProgressCounter(countdown));

  await bench.compare(
    bench('short text', async () => {
      const delivery = countdown.expect(COUNT);

      for (let index = 0; index < COUNT; index++) user.send(log);
      await delivery;
    }),
    bench('nested fields', async () => {
      const delivery = countdown.expect(COUNT);

      for (let index = 0; index < COUNT; index++) calculator.send(progress);
      await delivery;
    })
  );
});
