import { expect, test } from 'vitest';

import { Egress } from '../../../../libs/duplex/ts/duplex-transport/src/output/batch/egress.js';
import { ROUTE, write } from '../../../../libs/duplex/ts/duplex-transport/test/support/egress.js';

test.for([
  // A single small frame is shorter than the clock's resolution.
  { count: 1, bytes: 8, rounds: 100 },
  { count: 1, bytes: 4096, rounds: 100 },
  { count: 1, bytes: 64_000, rounds: 1 },
  { count: 60, bytes: 1000, rounds: 1 },
  { count: 1, bytes: 300_000, rounds: 1 }
])('should flush $count frames of $bytes bytes $rounds times', async ({ count, bytes, rounds }, { bench }) => {
  const egress = new Egress();
  const route = { ...ROUTE, connection: 5 };
  const payload = new Uint8Array(bytes).fill(3);
  let sentBytes = 0;

  await bench('Egress', () => {
    for (let round = 0; round < rounds; round++) {
      for (let index = 0; index < count; index++) write(egress, route, payload);
      while (!egress.isEmpty) egress.flush((batch) => (sentBytes += batch.length));
    }
  }).run();

  expect(sentBytes).toBeGreaterThan(0);
});
