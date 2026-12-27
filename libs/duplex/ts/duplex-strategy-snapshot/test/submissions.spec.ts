import { ProposalKind } from '../src/policy.js';
import { describe, expect, it } from 'vitest';
import { snapshot, type DeliveryPolicy } from '../src/index.js';
import { Rejection, SnapshotFixture } from './support/fixture.js';

describe('submissions', () => {
  it('should replace a pending value in its position', () => {
    const fixture = new SnapshotFixture();
    const first = fixture.submit(1, 10, 0);
    const second = fixture.submit(2, 10, 0);
    const replacement = fixture.submit(1, 20, 5);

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

  it('should keep a replaced value eligible', () => {
    const fixture = new SnapshotFixture();

    fixture.submit(1, 10, 0);
    fixture.flush();

    const replacement = fixture.submit(1, 10, 1);

    fixture.submit(2, 10, 1);
    expect(fixture.snapshots.isReady).toBe(true);
    expect(fixture.selectAll()).toEqual([replacement]);
    expect(fixture.snapshots.isReady).toBe(false);
  });

  it('should keep the pending value when a submission is refused', () => {
    const fixture = new SnapshotFixture();
    const pending = [fixture.submit(1, 40, 0), fixture.submit(2, 30, 0), fixture.submit(3, 30, 0)];
    const stats = fixture.snapshots.getStats();

    expect(() => fixture.submit(4, 1, 1)).toThrow(Rejection);
    expect(() => fixture.submit(1, 41, 1)).toThrow(Rejection);
    expect(() => fixture.submit(1, 51, 1)).toThrow(Rejection);
    fixture.failure = new Error('full');
    expect(() => fixture.submit(1, 40, 1)).toThrow('full');

    expect(fixture.snapshots.getStats()).toEqual(stats);
    expect(fixture.snapshots.deadline).toBe(100);
    fixture.flush();
    expect(fixture.selectAll()).toEqual(pending);
  });

  it.each<[string, DeliveryPolicy]>([
    ['an overdue deadline', ({ now }) => ({ kind: ProposalKind.Insert, deadline: now - 1, expires: now + 1 })],
    ['an expired value', ({ now }) => ({ kind: ProposalKind.Insert, deadline: Infinity, expires: now })],
    [
      'a value older than allowed',
      ({ now }) => ({ kind: ProposalKind.Insert, deadline: Infinity, expires: now + 101 })
    ],
    ['an undefined expiry', () => ({ kind: ProposalKind.Insert, deadline: Infinity, expires: NaN })],
    [
      'a replacement of nothing',
      ({ now }) => ({ kind: ProposalKind.Replace, handle: Symbol('other'), expires: now + 1 })
    ]
  ])('should reject the proposal %s', (_, policy) => {
    const fixture = new SnapshotFixture(SnapshotFixture.MANUAL, policy);

    expect(() => fixture.submit(1, 10, 1)).toThrow('Invalid snapshot proposal');
    expect(fixture.stores).toEqual([]);
    expect(fixture.snapshots.getStats().pendingKeys).toBe(0);
  });

  it('should reject the submission when the policy refuses it', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.MANUAL, () => ({ kind: ProposalKind.Refuse }));

    expect(() => fixture.submit(1, 10, 0)).toThrow(Rejection);
  });

  it('should reject a proposal once its policy releases the binding', () => {
    const fixture: SnapshotFixture = new SnapshotFixture(SnapshotFixture.MANUAL, (update) => {
      fixture.snapshots.release(fixture.binding);

      return snapshot(update);
    });

    expect(() => fixture.submit(1, 10, 0)).toThrow('Invalid snapshot proposal');
    expect(fixture.stores).toEqual([]);
  });

  it('should reject a replacement once its policy invalidates the key', () => {
    const fixture: SnapshotFixture = new SnapshotFixture(SnapshotFixture.MANUAL, (update) => {
      if (update.previous) fixture.snapshots.invalidate(fixture.binding, update.key);

      return snapshot(update);
    });

    fixture.submit(1, 10, 0);

    expect(() => fixture.submit(1, 10, 1)).toThrow('Invalid snapshot proposal');
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 0, pendingKeys: 0, invalidated: 1 });
  });
});
