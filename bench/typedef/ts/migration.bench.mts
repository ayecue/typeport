import { expect, test } from 'vitest';

import { Upgrade, createWorld } from '../../../libs/typedef/ts/typedef-core/test/support/upgrade.js';

// A single conversion is shorter than the clock's resolution.
const ROUND_COUNT = 100;

test(`should convert a struct between majors ${ROUND_COUNT} times`, async ({ bench }) => {
  const upgrade = new Upgrade();
  const older = createWorld();
  const newer = upgrade.upDaemon(older);

  expect(upgrade.downDaemon(newer)).toEqual(older);

  await bench.compare(
    bench('up', () => {
      for (let round = 0; round < ROUND_COUNT; round++) upgrade.upDaemon(older);
    }),
    bench('down', () => {
      for (let round = 0; round < ROUND_COUNT; round++) upgrade.downDaemon(newer);
    })
  );
});
