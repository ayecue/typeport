import { WebSocketConnector } from '../../src/index.js';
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

export const calculators: {
  calculator: CalculatorExample;
  user: UserChannel;
  owner: ReturnType<typeof WebSocketConnector.connect>;
}[] = [];

export async function calculate(): Promise<{ user: UserChannel; notes: NoteCollector }> {
  const calculator = await CalculatorExample.start();
  const notes = new NoteCollector();
  const owner = WebSocketConnector.connect({ url: calculator.url });
  const user = new UserChannel(owner.transport, { healthCheck: false, routers: [notes] });

  calculators.push({ calculator, user, owner });
  owner.start();

  return { user, notes };
}
