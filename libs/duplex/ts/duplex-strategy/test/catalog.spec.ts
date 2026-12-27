import { describe, expect, it } from 'vitest';

import { OutgoingCatalog } from '../src/index.js';
import type { OutgoingType } from '../src/send/catalog.js';
import { createKeyedType, createOutgoingType } from './support/catalog.js';

describe('OutgoingCatalog', () => {
  it('should declare only the registered instance for its sender at its slot', () => {
    const first = createOutgoingType(0);
    const second = createOutgoingType(1);
    const catalog = new OutgoingCatalog([first, second], 1, 1, 0);

    expect(catalog.declares(first)).toBe(true);
    expect(catalog.declares(second)).toBe(true);
    expect(catalog.declares({ ...first })).toBe(false);
    expect(catalog.declares(createOutgoingType(0, { sender: 2 }))).toBe(false);
  });

  it('should copy the type table at construction', () => {
    const first = createOutgoingType(0);
    const replacement = createOutgoingType(0);
    const types = [first];
    const catalog = new OutgoingCatalog(types, 1, 1, 0);

    types[0] = replacement;
    types.push(createOutgoingType(1));
    types.length = 0;

    expect(catalog.declares(first)).toBe(true);
    expect(catalog.declares(replacement)).toBe(false);
  });

  it('should bound declarations by sender and introduction minor', () => {
    const oldType = createOutgoingType(0, { since: 0 });
    const laterType = createOutgoingType(1, { since: 1 });
    const otherSender = createOutgoingType(2, { sender: 2, since: 0 });
    const catalog = new OutgoingCatalog([oldType, laterType, otherSender], 1, 2, 1);

    expect(catalog.declares(oldType)).toBe(true);
    expect(catalog.declares(laterType)).toBe(true);
    expect(catalog.declares(otherSender)).toBe(false);

    const earlierCatalog = new OutgoingCatalog([oldType, laterType], 1, 2, 0);

    expect(earlierCatalog.declares(oldType)).toBe(true);
    expect(earlierCatalog.declares(laterType)).toBe(false);
  });

  it('should ignore ids outside the catalog table without throwing', () => {
    const only = createOutgoingType(0);
    const catalog = new OutgoingCatalog([only], 1, 1, 0);

    expect(catalog.declares(createOutgoingType(-1))).toBe(false);
    expect(catalog.declares(createOutgoingType(1))).toBe(false);
    expect(catalog.declares(createOutgoingType(1_000_000))).toBe(false);
    expect(catalog.supportsSnapshot(createOutgoingType(-1), { major: 1, minor: 0, native: true })).toBe(false);
  });

  it('should require native sessions of the catalog major for snapshots', () => {
    const keyed = createKeyedType(0);
    const catalog = new OutgoingCatalog([keyed], 1, 2, 4);

    expect(catalog.supportsSnapshot(keyed, { major: 2, minor: 4, native: true })).toBe(true);
    expect(catalog.supportsSnapshot(keyed, { major: 2, minor: 4, native: false })).toBe(false);
    expect(catalog.supportsSnapshot(keyed, { major: 1, minor: 4, native: true })).toBe(false);
    expect(catalog.supportsSnapshot(keyed, { major: 3, minor: 4, native: true })).toBe(false);
  });

  it('should bound snapshots by session minor independently of later session minors', () => {
    const keyed = createKeyedType(0, { since: 2 });
    const catalog = new OutgoingCatalog([keyed], 1, 1, 5);

    expect(catalog.declares(keyed)).toBe(true);
    expect(catalog.supportsSnapshot(keyed, { major: 1, minor: 1, native: true })).toBe(false);
    expect(catalog.supportsSnapshot(keyed, { major: 1, minor: 2, native: true })).toBe(true);
    expect(catalog.supportsSnapshot(keyed, { major: 1, minor: 3, native: true })).toBe(true);
  });

  it('should accept only keyed one way non message stream types as snapshots', () => {
    const request = createKeyedType(0, { hasResponse: true });
    const stream = createKeyedType(1, { hasMessageStream: true });
    const unkeyedType = createOutgoingType(2);
    const notCallable = createOutgoingType(3, { getSnapshotKey: undefined });
    const keyed = createKeyedType(4);
    const catalog = new OutgoingCatalog([request, stream, unkeyedType, notCallable, keyed], 1, 1, 0);
    const session = { major: 1, minor: 0, native: true };

    expect(catalog.declares(request)).toBe(true);
    expect(catalog.declares(stream)).toBe(true);
    expect(catalog.supportsSnapshot(request, session)).toBe(false);
    expect(catalog.supportsSnapshot(stream, session)).toBe(false);
    expect(catalog.supportsSnapshot(unkeyedType, session)).toBe(false);
    expect(catalog.supportsSnapshot(notCallable, session)).toBe(false);
    expect(catalog.supportsSnapshot(keyed, session)).toBe(true);
  });

  it('should reject snapshots of types that fail catalog declarations', () => {
    const original = createKeyedType(0, { since: 1 });
    const unregisteredType = createKeyedType(0, { since: 1 });
    const catalog = new OutgoingCatalog([original], 1, 1, 1);
    const session = { major: 1, minor: 1, native: true };

    expect(catalog.supportsSnapshot(unregisteredType, session)).toBe(false);

    const limitedCatalog = new OutgoingCatalog<OutgoingType>([original], 1, 1, 0);

    expect(limitedCatalog.supportsSnapshot(original, { major: 1, minor: 5, native: true })).toBe(false);
  });
});
