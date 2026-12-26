import { describe, expect, it } from 'vitest';
import { SnapshotFixture } from './support/fixture.js';

describe('expiry', () => {
  it('should_store_a_key_at_a_new_position_when_it_expires_exactly_now', () => {
    const fixture = new SnapshotFixture();
    const expired = fixture.offer(1, 10, 0);
    const pending = fixture.offer(2, 10, 1);

    fixture.flush();
    expect(fixture.advance(99)).toEqual([]);
    expect(fixture.advance(100)).toEqual([expired]);

    const stored = fixture.offer(1, 20, 100);

    expect(fixture.stores.at(-1)).toEqual({ previous: undefined, handle: stored });
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 30, pendingKeys: 2, replaced: 0, expired: 1 });
    expect(fixture.selectAll()).toEqual([pending]);
    fixture.flush();
    expect(fixture.selectAll()).toEqual([stored]);
  });

  it('should_report_the_earliest_deadline_of_the_bindings', () => {
    const fixture = new SnapshotFixture();
    const timedBinding = fixture.addBinding(SnapshotFixture.TIMED);
    const manual = fixture.offer(1, 10, 0);

    fixture.offer(1, 10, 10, timedBinding);

    const timed = fixture.offer(1, 10, 20, timedBinding);

    expect(fixture.snapshots.deadline).toBe(50);
    expect(fixture.advance(49)).toEqual([]);
    expect(fixture.snapshots.isReady).toBe(false);

    expect(fixture.advance(50)).toEqual([]);
    expect(fixture.snapshots.isReady).toBe(true);
    expect(fixture.snapshots.deadline).toBe(100);

    expect(fixture.advance(100)).toEqual([manual]);
    expect(fixture.snapshots.deadline).toBe(120);
    expect(fixture.selectAll()).toEqual([timed]);
    expect(fixture.snapshots.deadline).toBe(Infinity);
  });

  it('should_restart_the_interval_once_a_binding_is_empty', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.TIMED);

    fixture.offer(1, 10, 0);
    fixture.snapshots.invalidate(fixture.binding, 1);
    expect(fixture.snapshots.deadline).toBe(Infinity);

    fixture.offer(1, 10, 30);
    expect(fixture.snapshots.deadline).toBe(70);
  });
});
