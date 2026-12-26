import { CreditFrame } from '../../src/output/exchange/credit.js';
import { ExchangeFrameQueue } from '../../src/output/exchange/queue.js';
import { FrameKind } from '@typeport/duplex-core/wire';
import type { BenchGroup } from '../case.js';

export const overload: BenchGroup = {
  name: 'overload recovery',
  cases: [256, 4096, 16384].map((count) => ({
    name: `queue and drain ${count} response credits`,
    createIteration() {
      const queue = new ExchangeFrameQueue(count);
      const frames = Array.from(
        { length: count },
        (_, id) => new CreditFrame(FrameKind.ResponseCredit, id, 31, { isActive: true })
      );

      return () => {
        for (const frame of frames) queue.addCredit(frame);
        for (let id = 0; id < count; id++)
          if ((queue.shift() as CreditFrame).exchangeId !== id) throw new Error('credits out of order');
      };
    }
  }))
};
