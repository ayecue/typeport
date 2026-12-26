import { describe, expect, it } from 'vitest';

import { ReceiveWindow, INITIAL_CREDIT } from '../../../src/streams/input/window.js';

import { collectGrants } from '../../support/receive-window.js';

describe('ReceiveWindow', () => {
  it('should_grant_the_remaining_window_after_initial_credit', () => {
    const initialGrant = new ReceiveWindow(32, 8).getInitialGrant();

    expect(initialGrant).toBe(32 - INITIAL_CREDIT);
  });

  it('should_replenish_consumed_credit_at_half_window', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(32, 8), 64, 8);

    expect(grantedCredits).toEqual([31, 16, 16, 16, 16]);
  });

  it('should_fit_the_window_to_the_byte_budget_using_declared_item_size', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, 64 * 1024), 16, 64 * 1024);

    expect(grantedCredits).toEqual([15, 8, 8]);
  });

  it('should_shrink_the_window_based_on_the_largest_received_item', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, undefined), 256, 256 * 1024);

    expect(grantedCredits).toEqual([255, 2, 2]);
  });

  it('should_grow_the_window_to_its_limit_for_small_items', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, undefined), 1, 4);

    expect(grantedCredits).toEqual([255, 4096 - 255]);
  });

  it('should_replenish_each_item_in_a_single_item_window', () => {
    const grantedCredits = collectGrants(new ReceiveWindow(4096, 2 * 1024 * 1024), 3, 2 * 1024 * 1024);

    expect(grantedCredits).toEqual([1, 1, 1]);
  });
});
