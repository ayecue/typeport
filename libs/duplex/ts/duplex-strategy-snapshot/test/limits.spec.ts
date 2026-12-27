import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { SnapshotStrategy, type SnapshotLimits, type SnapshotOptions } from '../src/index.js';
import { SnapshotFixture } from './support/fixture.js';

describe('limits', () => {
  const { LIMITS, MANUAL } = SnapshotFixture;

  it.each<Partial<SnapshotLimits>>([
    { keys: 0 },
    { keys: 1.5 },
    { keys: 2 ** 31 },
    { updateBytes: 0 },
    { updateBytes: LIMITS.bytes + 1 },
    { bytes: MAX_BUFFERED_BYTES }
  ])('should reject the limits %o', (change) => {
    const limits = { ...LIMITS, ...change };

    expect(() => new SnapshotStrategy(limits)).toThrow(new RangeError('Invalid snapshot limits'));
    expect(() => new SnapshotStrategy(LIMITS).bind(Symbol('binding'), { ...MANUAL, limits })).toThrow(
      new RangeError('Invalid snapshot limits')
    );
  });

  it('should accept limits just below the buffer of a transport', () => {
    const bytes = MAX_BUFFERED_BYTES - 1;

    expect(() => new SnapshotStrategy({ keys: 1, bytes, updateBytes: bytes })).not.toThrow();
  });

  it.each<Partial<SnapshotOptions>>([
    { limits: { ...LIMITS, keys: LIMITS.keys + 1 } },
    { limits: { ...LIMITS, bytes: LIMITS.bytes + 1 } },
    { limits: { ...LIMITS, updateBytes: LIMITS.updateBytes + 1 } },
    { maxAge: 0 },
    { interval: 0 }
  ])('should reject the options %o', (change) => {
    expect(() => new SnapshotStrategy(LIMITS).bind(Symbol('binding'), { ...MANUAL, ...change })).toThrow(
      new RangeError('Invalid or duplicate snapshot binding')
    );
  });

  it('should bind an ID once', () => {
    const snapshots = new SnapshotStrategy(LIMITS);
    const binding = Symbol('binding');

    expect(snapshots.bind(binding, MANUAL)).toBe(LIMITS.updateBytes);
    expect(() => snapshots.bind(binding, MANUAL)).toThrow(RangeError);
  });

  it('should keep the limits it was created with', () => {
    const limits = { ...LIMITS };
    const snapshots = new SnapshotStrategy(limits);

    limits.keys = 100;

    expect(() => snapshots.bind(Symbol('binding'), { ...MANUAL, limits })).toThrow(RangeError);
  });
});
