import { Selection } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { SnapshotFixture } from './support/fixture.js';

describe('selection', () => {
  it('should keep blocked values and stop at a full batch', () => {
    const fixture = new SnapshotFixture();
    const [blocked, accepted, refused] = [1, 2, 3].map((key) => fixture.submit(key, 10, 0));
    const results: Selection[] = [Selection.Blocked, Selection.Accepted, Selection.Full];
    const visited: symbol[] = [];

    fixture.flush();
    fixture.snapshots.select((handle) => {
      visited.push(handle);

      return results.shift()!;
    });

    expect(visited).toEqual([blocked, accepted, refused]);
    expect(fixture.snapshots.isReady).toBe(true);
    expect(fixture.selectAll()).toEqual([blocked, refused]);
    expect(fixture.snapshots.getStats().committed).toBe(3);
  });

  it('should select values of a flushed binding alone', () => {
    const fixture = new SnapshotFixture();

    fixture.submit(1, 10, 0, fixture.addBinding(SnapshotFixture.MANUAL));

    const flushed = fixture.submit(1, 10, 0);

    fixture.flush();
    expect(fixture.selectAll()).toEqual([flushed]);
    expect(fixture.snapshots.getStats().pendingKeys).toBe(1);
  });

  it('should remove the values of a released binding', () => {
    const fixture = new SnapshotFixture();

    fixture.submit(1, 10, 0);
    fixture.submit(2, 20, 0);
    fixture.submit(1, 30, 0, fixture.addBinding(SnapshotFixture.MANUAL));
    fixture.flush();
    fixture.snapshots.release(fixture.binding);

    expect(fixture.snapshots.isReady).toBe(false);
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 30, pendingKeys: 1, invalidated: 2 });
  });

  it('should invalidate the current value of a key once', () => {
    const fixture = new SnapshotFixture();

    fixture.submit(1, 10, 0);

    const current = fixture.submit(1, 10, 1);

    expect(fixture.snapshots.invalidate(fixture.binding, 2)).toBeUndefined();
    expect(fixture.snapshots.invalidate(fixture.binding, 1)).toBe(current);
    expect(fixture.snapshots.invalidate(fixture.binding, 1)).toBeUndefined();
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingBytes: 0, invalidated: 1 });
  });

  it('should return stats that later deliveries leave unchanged', () => {
    const fixture = new SnapshotFixture();
    const before = fixture.snapshots.getStats();

    fixture.submit(1, 10, 0);

    expect(before.pendingKeys).toBe(0);
  });
});
