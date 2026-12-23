import { CreditFrame, DeferredFrames } from '../../src/channel/deferred-frames.js';
import { FrameKind } from '../../src/definition.generated.js';
import type { BenchGroup } from '../case.js';

export const overload: BenchGroup = {
  name: 'overload recovery',
  cases: [256, 4096, 16384].map((count) => ({
    name: `queue and drain ${count} response credits`,
    createIteration() {
      const queue = new DeferredFrames(count);
      const frames = Array.from({ length: count }, (_, id) => new CreditFrame(FrameKind.ResponseCredit, id, 31));

      return () => {
        for (const frame of frames) queue.addCredit(frame);
        for (let id = 0; id < count; id++)
          if ((queue.shift() as CreditFrame).exchangeId !== id) throw new Error('credits out of order');
      };
    }
  }))
};
