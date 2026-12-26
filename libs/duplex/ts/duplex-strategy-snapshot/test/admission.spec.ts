import { describe, expect, it } from 'vitest';
import { snapshot, type DeliveryPolicy } from '../src/index.js';
import { Rejection, SnapshotFixture } from './support/fixture.js';

describe('admission', () => {
  it('should_replace_a_pending_value_in_its_position', () => {
    const fixture = new SnapshotFixture();
    const first = fixture.offer(1, 10, 0);
    const second = fixture.offer(2, 10, 0);
    const replacement = fixture.offer(1, 20, 5);

    expect(fixture.stores.at(-1)).toEqual({ previous: first, handle: replacement });
    expect(fixture.snapshots.pendingBytes).toBe(30);
    fixture.flush();
    expect(fixture.selectAll()).toEqual([replacement, second]);
    expect(fixture.snapshots.getStats()).toEqual({
      pendingBytes: 0,
      pendingKeys: 0,
      replaced: 1,
      expired: 0,
      invalidated: 0,
      committed: 2
    });
  });

  it('should_keep_a_replaced_value_eligible', () => {
    const fixture = new SnapshotFixture();

    fixture.offer(1, 10, 0);
    fixture.flush();

    const replacement = fixture.offer(1, 10, 1);

    fixture.offer(2, 10, 1);
    expect(fixture.snapshots.isReady).toBe(true);
    expect(fixture.selectAll()).toEqual([replacement]);
    expect(fixture.snapshots.isReady).toBe(false);
  });

  it('should_keep_the_pending_value_when_an_offer_is_refused', () => {
    const fixture = new SnapshotFixture();
    const pending = [fixture.offer(1, 40, 0), fixture.offer(2, 30, 0), fixture.offer(3, 30, 0)];
    const stats = fixture.snapshots.getStats();

    expect(() => fixture.offer(4, 1, 1)).toThrow(Rejection);
    expect(() => fixture.offer(1, 41, 1)).toThrow(Rejection);
    expect(() => fixture.offer(1, 51, 1)).toThrow(Rejection);
    fixture.failure = new Error('full');
    expect(() => fixture.offer(1, 40, 1)).toThrow('full');

    expect(fixture.snapshots.getStats()).toEqual(stats);
    expect(fixture.snapshots.deadline).toBe(100);
    fixture.flush();
    expect(fixture.selectAll()).toEqual(pending);
  });

  it.each<[string, DeliveryPolicy]>([
    ['an overdue deadline', ({ now }) => ({ kind: 'insert', deadline: now - 1, expires: now + 1 })],
    ['an expired value', ({ now }) => ({ kind: 'insert', deadline: Infinity, expires: now })],
    ['a value older than allowed', ({ now }) => ({ kind: 'insert', deadline: Infinity, expires: now + 101 })],
    ['an undefined expiry', () => ({ kind: 'insert', deadline: Infinity, expires: NaN })],
    ['a replacement of nothing', ({ now }) => ({ kind: 'replace', handle: Symbol('other'), expires: now + 1 })]
  ])('should_reject_the_proposal_%s', (_, policy) => {
    const fixture = new SnapshotFixture(SnapshotFixture.MANUAL, policy);

    expect(() => fixture.offer(1, 10, 1)).toThrow('Invalid snapshot proposal');
    expect(fixture.stores).toEqual([]);
    expect(fixture.snapshots.getStats().pendingKeys).toBe(0);
  });

  it('should_reject_the_offer_when_the_policy_refuses_it', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.MANUAL, () => ({ kind: 'refuse' }));

    expect(() => fixture.offer(1, 10, 0)).toThrow(Rejection);
  });

  it('should_reject_a_proposal_once_its_policy_releases_the_binding', () => {
    const fixture: SnapshotFixture = new SnapshotFixture(SnapshotFixture.MANUAL, (update) => {
      fixture.snapshots.release(fixture.binding);

      return snapshot(update);
    });

    expect(() => fixture.offer(1, 10, 0)).toThrow('Invalid snapshot proposal');
    expect(fixture.stores).toEqual([]);
  });

  it('should_reject_a_replacement_once_its_policy_invalidates_the_key', () => {
    const fixture: SnapshotFixture = new SnapshotFixture(SnapshotFixture.MANUAL, (update) => {
      if (update.previous) fixture.snapshots.invalidate(fixture.binding, update.key);

      return snapshot(update);
    });

    fixture.offer(1, 10, 0);

    expect(() => fixture.offer(1, 10, 1)).toThrow('Invalid snapshot proposal');
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 0, pendingKeys: 0, invalidated: 1 });
  });
});
