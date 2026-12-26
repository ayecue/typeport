import { describe, expect } from 'vitest';

import { it } from './support/browser.js';
import { DOWNSTREAMS } from './support/server.js';

describe.each(DOWNSTREAMS)('a page of another origin in Chromium, downstream by %s', (downstream) => {
  it('should_allow_cross_origin_access_without_preflighting_every_post', async ({ session }) => {
    const { result, methods } = await session.addInPage(downstream, session.pageUrl);

    expect(result).toBe(10);
    expect(methods.filter((method) => method === 'POST').length).toBeGreaterThanOrEqual(10);
    expect(methods.filter((method) => method === 'OPTIONS').length).toBeLessThanOrEqual(4);
  });

  it('should_deny_access_to_disallowed_origins', async ({ session }) => {
    expect((await session.addInPage(downstream)).result).toBe('ConnectionLoss');
  });
});
