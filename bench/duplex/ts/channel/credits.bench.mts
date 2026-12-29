import { FrameKind } from '@typeport/duplex-core/wire';
import { test } from 'vitest';

import { CreditFrame } from '../../../../libs/duplex/ts/duplex-channel/src/output/exchange/credit.js';
import { ExchangeFrameQueue } from '../../../../libs/duplex/ts/duplex-channel/src/output/exchange/queue.js';

test.for([256, 4096, 16384])('should queue and drain %i response credits', async (count, { bench }) => {
  const queue = new ExchangeFrameQueue(count);
  const frames = Array.from(
    { length: count },
    (_, id) => new CreditFrame(FrameKind.ResponseCredit, id, 31, { isActive: true })
  );

  await bench('ExchangeFrameQueue', () => {
    for (const frame of frames) queue.addCredit(frame);
    for (let id = 0; id < count; id++)
      if ((queue.shift() as CreditFrame).exchangeId !== id) throw new Error('credits out of order');
  }).run();
});
