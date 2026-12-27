import { Selection } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { SnapshotFixture } from './support/fixture.js';

describe('expiry', () => {
  it('should update expiry and eligibility during a partial flush', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.TIMED);
    const first = fixture.submit(1, 10, 0);

    fixture.submit(2, 10, 1);

    const third = fixture.submit(3, 10, 2);

    fixture.flush();
    fixture.snapshots.select((handle) => (handle === first ? Selection.Accepted : Selection.Full));
    expect(fixture.snapshots.deadline).toBe(101);

    const replacement = fixture.submit(2, 20, 3);

    fixture.snapshots.select((handle) => (handle === third ? Selection.Accepted : Selection.Blocked));
    expect(fixture.snapshots.deadline).toBe(103);
    expect(fixture.snapshots.getStats().pendingBytes).toBe(20);

    const next = fixture.submit(4, 10, 4);

    expect(fixture.selectAll()).toEqual([replacement]);
    expect(fixture.snapshots.isReady).toBe(false);
    expect(fixture.snapshots.deadline).toBe(44);
    expect(fixture.advance(44)).toEqual([]);
    expect(fixture.snapshots.deadline).toBe(104);
    expect(fixture.selectAll()).toEqual([next]);
    expect(fixture.snapshots.deadline).toBe(Infinity);
  });

  it('should clear the interval after the last flushed key is selected', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.TIMED);
    const first = fixture.submit(1, 10, 0);
    const second = fixture.submit(2, 10, 0);

    fixture.flush();

    const pending = fixture.submit(3, 10, 1);

    expect(fixture.snapshots.invalidate(fixture.binding, 3)).toBe(pending);
    fixture.snapshots.select((handle) => (handle === first ? Selection.Accepted : Selection.Full));
    expect(fixture.snapshots.deadline).toBe(41);
    expect(fixture.selectAll()).toEqual([second]);
    expect(fixture.snapshots.deadline).toBe(Infinity);
  });

  it('should store a key at a new position when it expires exactly now', () => {
    const fixture = new SnapshotFixture();
    const expired = fixture.submit(1, 10, 0);
    const pending = fixture.submit(2, 10, 1);

    fixture.flush();
    expect(fixture.advance(99)).toEqual([]);
    expect(fixture.advance(100)).toEqual([expired]);

    const stored = fixture.submit(1, 20, 100);

    expect(fixture.stores.at(-1)).toEqual({ previous: undefined, handle: stored });
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 30, pendingKeys: 2, replaced: 0, expired: 1 });
    expect(fixture.selectAll()).toEqual([pending]);
    fixture.flush();
    expect(fixture.selectAll()).toEqual([stored]);
  });

  it('should report the earliest deadline of the bindings', () => {
    const fixture = new SnapshotFixture();
    const timedBinding = fixture.addBinding(SnapshotFixture.TIMED);
    const manual = fixture.submit(1, 10, 0);

    fixture.submit(1, 10, 10, timedBinding);

    const timed = fixture.submit(1, 10, 20, timedBinding);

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

  it('should restart the interval once a binding is empty', () => {
    const fixture = new SnapshotFixture(SnapshotFixture.TIMED);

    fixture.submit(1, 10, 0);
    fixture.snapshots.invalidate(fixture.binding, 1);
    expect(fixture.snapshots.deadline).toBe(Infinity);

    fixture.submit(1, 10, 30);
    expect(fixture.snapshots.deadline).toBe(70);
  });
});
