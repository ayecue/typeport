import { do_not_optimize } from 'mitata';

import * as client from '../../test/calculator.client.generated.js';
import { Phase, Quotient, Step } from '../../test/calculator.provider.generated.js';
import * as provider from '../../test/calculator.provider.generated.js';
import type { BenchGroup } from '../case.js';
import { createConnectedPair } from '../support/link.js';

const COUNT = 1000;

class Countdown {
  #remainingCount = 0;
  #resolve: (() => void) | undefined;

  expect(count: number): Promise<void> {
    this.#remainingCount = count;

    return new Promise((resolve) => (this.#resolve = resolve));
  }

  take(value: unknown): void {
    do_not_optimize(value);
    if (--this.#remainingCount !== 0) return;
    this.#resolve?.();
  }
}

class LogCounter extends provider.CalculatorRouter {
  constructor(private readonly countdown: Countdown) {
    super();
  }

  override handleLog(message: provider.Log): void {
    this.countdown.take(message);
  }
}

class ProgressCounter extends client.UserRouter {
  constructor(private readonly countdown: Countdown) {
    super();
  }

  override handleProgress(message: client.Progress): void {
    this.countdown.take(message);
  }
}

const PROGRESS = new provider.Progress({
  phase: Phase.Active,
  doneShare: 0.5,
  steps: [
    new Step({ name: 'divide', result: new Quotient.WithRemainder({ value: 2n, remainder: 1n }) }),
    new Step({ name: 'wait', result: null })
  ],
  counts: { divisions: 1, waits: 2 },
  note: 'almost'
});

export const notifications: BenchGroup = {
  name: `${COUNT} notifications`,
  cases: [
    {
      name: 'a short text',
      async createIteration() {
        const countdown = new Countdown();
        const { user } = await createConnectedPair(new LogCounter(countdown));
        const log = new client.Log({ text: 'a line for the log' });

        return async () => {
          const countCompletion = countdown.expect(COUNT);

          for (let index = 0; index < COUNT; index++) user.send(log);
          await countCompletion;
        };
      }
    },
    {
      name: 'nested fields',
      async createIteration() {
        const countdown = new Countdown();
        const { user, calculator } = await createConnectedPair();

        user.use(new ProgressCounter(countdown));

        return async () => {
          const countCompletion = countdown.expect(COUNT);

          for (let index = 0; index < COUNT; index++) calculator.send(PROGRESS);
          await countCompletion;
        };
      }
    }
  ]
};
