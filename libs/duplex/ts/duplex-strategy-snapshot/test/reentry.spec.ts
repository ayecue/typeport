import { Selection } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { SnapshotFixture } from './support/fixture.js';

it.each(['Blocked', 'Full'] as const)('should preserve replacements when selection returns %s', (result) => {
  const fixture = new SnapshotFixture();
  const first = fixture.submit(1, 10, 0);
  const second = fixture.submit(2, 20, 0);
  const third = fixture.submit(3, 30, 0);
  const visited: symbol[] = [];
  let replacement: symbol | undefined;

  fixture.flush();
  fixture.snapshots.select((handle) => {
    visited.push(handle);
    if (handle !== first) return Selection.Accepted;
    expect(fixture.snapshots.invalidate(fixture.binding, 2)).toBe(second);
    replacement = fixture.submit(1, 40, 50);

    return Selection[result];
  });

  const full = result === 'Full';

  expect(visited).toEqual(full ? [first] : [first, third]);
  expect(fixture.snapshots.getStats()).toMatchObject({
    pendingBytes: full ? 70 : 40,
    committed: full ? 0 : 1,
    invalidated: 1,
    replaced: 1
  });
  expect(fixture.snapshots.isReady).toBe(true);
  expect(fixture.snapshots.deadline).toBe(full ? 100 : 150);
  expect(fixture.selectAll()).toEqual(full ? [replacement, third] : [replacement]);
});

describe.each(['selection', 'expiry'] as const)('reentry during %s', (operation) => {
  it('should preserve a replacement of the current handle', () => {
    const fixture = new SnapshotFixture();
    const first = fixture.submit(1, 10, 0);
    let replacement: symbol | undefined;

    fixture.flush();
    fixture.processSnapshots(operation, (handle) => {
      expect(handle).toBe(first);
      replacement = fixture.submit(1, 20, 100);
    });
    expect(fixture.snapshots.getStats()).toEqual({
      pendingBytes: 20,
      pendingKeys: 1,
      replaced: 1,
      committed: 0,
      expired: 0,
      invalidated: 0
    });
    expect(fixture.snapshots.deadline).toBe(200);
    expect(fixture.selectAll()).toEqual([replacement]);
  });

  it('should skip removed keys and leave newly inserted keys for the next pass', () => {
    const fixture = new SnapshotFixture();
    const first = fixture.submit(1, 10, 0);
    const second = fixture.submit(2, 20, 0);
    const third = fixture.submit(3, 30, 0);
    const visited: symbol[] = [];
    let next: symbol | undefined;

    fixture.flush();
    fixture.processSnapshots(operation, (handle) => {
      visited.push(handle);
      if (handle !== first) return;
      expect(fixture.snapshots.invalidate(fixture.binding, 1)).toBe(first);
      expect(fixture.snapshots.invalidate(fixture.binding, 2)).toBe(second);
      next = fixture.submit(1, 40, 100);
      fixture.flush();
    });
    expect(visited).toEqual([first, third]);
    expect(fixture.snapshots.getStats()).toMatchObject({ pendingKeys: 1, pendingBytes: 40, invalidated: 2 });
    expect(fixture.selectAll()).toEqual([next]);
  });

  it('should charge a released binding only once', () => {
    const fixture = new SnapshotFixture();

    fixture.submit(1, 10, 0);
    fixture.submit(2, 20, 0);
    fixture.flush();
    fixture.processSnapshots(operation, () => fixture.snapshots.release(fixture.binding));
    expect(fixture.snapshots.getStats()).toMatchObject({
      invalidated: 2,
      committed: 0,
      expired: 0,
      pendingBytes: 0,
      pendingKeys: 0
    });
    expect(fixture.snapshots.deadline).toBe(Infinity);
    expect(fixture.snapshots.isReady).toBe(false);
  });

  it('should skip the current key during nested callbacks and recover after an exception', () => {
    const fixture = new SnapshotFixture();
    const first = fixture.submit(1, 10, 0);
    const second = fixture.submit(2, 20, 0);

    fixture.flush();
    expect(() =>
      fixture.processSnapshots(operation, () => {
        expect(fixture.selectAll()).toEqual([second]);
        throw new Error('interrupted');
      })
    ).toThrow('interrupted');
    expect(fixture.snapshots.pendingBytes).toBe(10);
    expect(fixture.selectAll()).toEqual([first]);
  });
});
