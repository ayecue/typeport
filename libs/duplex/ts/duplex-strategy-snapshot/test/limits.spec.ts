import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { Snapshots, type SnapshotLimits, type SnapshotOptions } from '../src/index.js';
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
  ])('should_reject_the_limits_%o', (change) => {
    const limits = { ...LIMITS, ...change };

    expect(() => new Snapshots(limits)).toThrow(new RangeError('Invalid snapshot limits'));
    expect(() => new Snapshots(LIMITS).bind(Symbol('binding'), { ...MANUAL, limits })).toThrow(
      new RangeError('Invalid snapshot limits')
    );
  });

  it('should_accept_limits_just_below_the_buffer_of_a_transport', () => {
    const bytes = MAX_BUFFERED_BYTES - 1;

    expect(() => new Snapshots({ keys: 1, bytes, updateBytes: bytes })).not.toThrow();
  });

  it.each<Partial<SnapshotOptions>>([
    { limits: { ...LIMITS, keys: LIMITS.keys + 1 } },
    { limits: { ...LIMITS, bytes: LIMITS.bytes + 1 } },
    { limits: { ...LIMITS, updateBytes: LIMITS.updateBytes + 1 } },
    { maxAge: 0 },
    { interval: 0 }
  ])('should_reject_the_options_%o', (change) => {
    expect(() => new Snapshots(LIMITS).bind(Symbol('binding'), { ...MANUAL, ...change })).toThrow(
      new RangeError('Invalid or duplicate snapshot binding')
    );
  });

  it('should_bind_an_id_once', () => {
    const snapshots = new Snapshots(LIMITS);
    const binding = Symbol('binding');

    expect(snapshots.bind(binding, MANUAL)).toBe(LIMITS.updateBytes);
    expect(() => snapshots.bind(binding, MANUAL)).toThrow(RangeError);
  });

  it('should_keep_the_limits_it_was_created_with', () => {
    const limits = { ...LIMITS };
    const snapshots = new Snapshots(limits);

    limits.keys = 100;

    expect(() => snapshots.bind(Symbol('binding'), { ...MANUAL, limits })).toThrow(RangeError);
  });
});
