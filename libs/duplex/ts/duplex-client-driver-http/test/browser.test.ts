import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';

import type { Downstream } from '../src/index.js';
import { session } from './support/browser.js';
import { BUILD_TIMEOUT } from './support/example.js';

beforeAll(() => session.start(), BUILD_TIMEOUT);

afterEach(() => session.stopCalculators());

afterAll(() => session.close());

describe.each<Downstream>(['long-poll', 'events', 'stream'])(
  'the Rust calculator over HTTP from a page in Chromium, downstream by %s',
  (downstream) => {
    it('should_allow_cross_origin_requests_from_an_approved_page', async () => {
      const calculation = await session.calculateInPage(downstream, session.origin);

      expect(calculation).toEqual({
        sum: 42,
        quotient: { value: 3, remainder: 1 },
        failure: 'ByZero',
        count: { items: 100, end: 5050 },
        termSum: 5050,
        note: 'from a page'
      });
    });

    it('should_block_cross_origin_requests_from_an_unapproved_page', async () => {
      const calculation = await session.calculateInPage(downstream);

      expect(calculation).toEqual({ closeError: 'ConnectionLoss' });
    });
  }
);
