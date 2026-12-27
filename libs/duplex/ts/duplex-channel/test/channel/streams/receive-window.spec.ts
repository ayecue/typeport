import { describe, expect, it } from 'vitest';

import { ReceiveWindow, INITIAL_CREDIT } from '../../../src/streams/input/window.js';

import { collectGrants } from '../../support/receive-window.js';

describe('ReceiveWindow', () => {
  it('should grant the remaining window after initial credit', () => {
    const initialGrant = new ReceiveWindow(32, 8).getInitialGrant();

    expect(initialGrant).toBe(32 - INITIAL_CREDIT);
  });

  it('should replenish consumed credit at half window', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(32, 8), 64, 8);

    expect(grantedCredits).toEqual([31, 16, 16, 16, 16]);
  });

  it('should fit the window to the byte budget using declared item size', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, 64 * 1024), 16, 64 * 1024);

    expect(grantedCredits).toEqual([15, 8, 8]);
  });

  it('should shrink the window based on the largest received item', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, undefined), 256, 256 * 1024);

    expect(grantedCredits).toEqual([255, 2, 2]);
  });

  it('should grow the window to its limit for small items', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, undefined), 1, 4);

    expect(grantedCredits).toEqual([255, 4096 - 255]);
  });

  it('should replenish each item in a single item window', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, 2 * 1024 * 1024), 3, 2 * 1024 * 1024);

    expect(grantedCredits).toEqual([1, 1, 1]);
  });
});
