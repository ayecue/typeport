import type { Selection } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { SnapshotFixture } from './support/fixture.js';

describe('selection', () => {
  it('should_keep_blocked_values_and_stop_at_a_full_batch', () => {
    const fixture = new SnapshotFixture();
    const [blocked, accepted, refused] = [1, 2, 3].map((key) => fixture.offer(key, 10, 0));
    const results: Selection[] = ['blocked', 'accepted', 'full'];
    const offered: symbol[] = [];

    fixture.flush();
    fixture.snapshots.select((handle) => {
      offered.push(handle);

      return results.shift()!;
    });

    expect(offered).toEqual([blocked, accepted, refused]);
    expect(fixture.snapshots.isReady).toBe(true);
    expect(fixture.selectAll()).toEqual([blocked, refused]);
    expect(fixture.snapshots.getStats().committed).toBe(3);
  });

  it('should_select_values_of_a_flushed_binding_alone', () => {
    const fixture = new SnapshotFixture();

    fixture.offer(1, 10, 0, fixture.addBinding(SnapshotFixture.MANUAL));

    const flushed = fixture.offer(1, 10, 0);

    fixture.flush();
    expect(fixture.selectAll()).toEqual([flushed]);
    expect(fixture.snapshots.getStats().pendingKeys).toBe(1);
  });

  it('should_remove_the_values_of_a_released_binding', () => {
    const fixture = new SnapshotFixture();

    fixture.offer(1, 10, 0);
    fixture.offer(2, 20, 0);
    fixture.offer(1, 30, 0, fixture.addBinding(SnapshotFixture.MANUAL));
    fixture.flush();
    fixture.snapshots.release(fixture.binding);

    expect(fixture.snapshots.isReady).toBe(false);
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 30, pendingKeys: 1, invalidated: 2 });
  });

  it('should_invalidate_the_current_value_of_a_key_once', () => {
    const fixture = new SnapshotFixture();

    fixture.offer(1, 10, 0);

    const current = fixture.offer(1, 10, 1);

    expect(fixture.snapshots.invalidate(fixture.binding, 2)).toBeUndefined();
    expect(fixture.snapshots.invalidate(fixture.binding, 1)).toBe(current);
    expect(fixture.snapshots.invalidate(fixture.binding, 1)).toBeUndefined();
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 0, invalidated: 1 });
  });

  it('should_return_stats_that_later_deliveries_leave_unchanged', () => {
    const fixture = new SnapshotFixture();
    const before = fixture.snapshots.getStats();

    fixture.offer(1, 10, 0);

    expect(before.pendingKeys).toBe(0);
  });
});
