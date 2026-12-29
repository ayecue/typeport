import { Role } from '@typeport/duplex-core';
import { Bundle } from '@typeport/duplex-transport';
import { expect, test } from 'vitest';

import { Egress } from '../../../../libs/duplex/ts/duplex-transport/src/output/ordered/egress.js';

const ROUTE = { from: Role.Client, channel: 1, connection: 5 } as const;

function write(egress: Egress, payload: Uint8Array): void {
  const frames = egress.begin(ROUTE, Bundle.COMMON, 0, Number.POSITIVE_INFINITY, 0);

  try {
    frames.writeRawFrame(0, payload);
  } finally {
    egress.commitFrame();
  }
}

test.for([
  // A single small frame is shorter than the clock's resolution.
  { count: 1, bytes: 8, rounds: 100 },
  { count: 1, bytes: 4096, rounds: 100 },
  { count: 1, bytes: 64_000, rounds: 1 },
  { count: 60, bytes: 1000, rounds: 1 },
  { count: 1, bytes: 300_000, rounds: 1 }
])('should flush $count frames of $bytes bytes $rounds times', async ({ count, bytes, rounds }, { bench }) => {
  const egress = new Egress();
  const payload = new Uint8Array(bytes).fill(3);
  let sentBytes = 0;

  await bench('Egress', () => {
    for (let round = 0; round < rounds; round++) {
      for (let index = 0; index < count; index++) write(egress, payload);
      while (!egress.isEmpty) egress.flush((batch) => (sentBytes += batch.length));
    }
  }).run();

  expect(sentBytes).toBeGreaterThan(0);
});
