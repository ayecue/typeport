import { describe, expect } from 'vitest';

import { it } from './support/browser.js';
import { DOWNSTREAMS } from './support/server.js';

describe.each(DOWNSTREAMS)('a page of another origin in Chromium, downstream by %s', (downstream) => {
  it('should allow cross origin access without preflighting every post', async ({ session }) => {
    const { result, methods } = await session.addInPage(downstream, session.pageUrl);

    expect(result).toBe(10);
    expect(methods.filter((method) => method === 'POST').length).toBeGreaterThanOrEqual(10);
    expect(methods.filter((method) => method === 'OPTIONS').length).toBeLessThanOrEqual(4);
  });

  it('should deny access to disallowed origins', async ({ session }) => {
    expect((await session.addInPage(downstream)).result).toBe('ConnectionLoss');
  });
});
