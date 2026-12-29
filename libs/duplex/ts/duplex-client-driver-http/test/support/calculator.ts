import { Transport, type PreparedTransport } from '@typeport/duplex-transport';

import { HttpDriver, type Downstream } from '../../src/index.js';
import { Progress, UserChannel, UserRouter } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorExample } from './example.js';

export class NoteCollector extends UserRouter {
  readonly notes: string[] = [];
  #resolveNote: (() => void) | undefined;

  override handleProgress(message: Progress): void {
    if (typeof message.note === 'string') this.notes.push(message.note);
    this.#resolveNote?.();
  }

  waitForNote(): Promise<void> {
    return new Promise((resolve) => {
      this.#resolveNote = resolve;
    });
  }
}

export const calculators: { calculator: CalculatorExample; owner?: PreparedTransport }[] = [];

export async function calculate(
  downstream: Downstream,
  fetchFunction?: typeof fetch
): Promise<{ user: UserChannel; notes: NoteCollector }> {
  const calculator = await CalculatorExample.start(downstream);
  const notes = new NoteCollector();
  const driver = new HttpDriver({ url: calculator.url, downstream, fetch: fetchFunction });
  const owner = Transport.prepare(driver);
  const user = new UserChannel(owner.transport, { healthCheck: false, routers: [notes] });

  calculators.push({ calculator, owner });
  owner.start();

  return { user, notes };
}
