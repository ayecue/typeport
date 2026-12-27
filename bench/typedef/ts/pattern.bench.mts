import { expect, test } from 'vitest';

import { createLowercasePattern } from '../../../libs/typedef/ts/typedef-core/test/support/pattern.js';

const EXPRESSION = /^[a-z]+$/;
// A single short match is shorter than the clock's resolution.
const ROUND_COUNT = 100;

test.for([8, 1024])(`should match a text of %i bytes ${ROUND_COUNT} times`, async (length, { bench }) => {
  const pattern = createLowercasePattern();
  const text = 'a'.repeat(length);
  const bytes = new TextEncoder().encode(text);
  let matchCount = 0;

  expect(pattern.matches(bytes, 0, length)).toBe(true);

  await bench.compare(
    bench('Pattern', () => {
      for (let round = 0; round < ROUND_COUNT; round++) if (pattern.matches(bytes, 0, length)) matchCount++;
    }),
    bench('regular expression', () => {
      for (let round = 0; round < ROUND_COUNT; round++) if (EXPRESSION.test(text)) matchCount++;
    })
  );

  expect(matchCount % ROUND_COUNT).toBe(0);
});

test('should decode a pattern', async ({ bench }) => {
  await bench('Pattern', () => {
    createLowercasePattern();
  }).run();
});
