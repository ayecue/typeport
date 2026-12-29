import { describe, expect, it } from 'vitest';

import { Echo, Event, Position, Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ClientCatalog } from '../src/index.js';

describe('ClientCatalog boundaries', () => {
  it('should include messages introduced at the catalog minor and exclude later ones', () => {
    const current = new ClientCatalog(Tracking);
    const older = new ClientCatalog({ ...Tracking, version: { ...Tracking.version, minor: 0 } });

    expect(current.declares(Position)).toBe(true);
    expect(older.declares(Event)).toBe(true);
    expect(older.declares(Position)).toBe(false);
  });

  it('should reject subclasses of declared messages by identity', () => {
    class SubPosition extends Position {}

    const catalog = new ClientCatalog(Tracking);
    const session = { ...Tracking.version, native: true };

    expect(SubPosition.id).toBe(Position.id);
    expect(SubPosition.sender).toBe(Position.sender);
    expect(catalog.declares(SubPosition)).toBe(false);
    expect(catalog.supportsSnapshot(SubPosition, session)).toBe(false);
  });

  it('should support snapshots at the introduced minor and later session minors', () => {
    const catalog = new ClientCatalog(Tracking);
    const base = { ...Tracking.version, native: true };

    expect(catalog.supportsSnapshot(Position, base)).toBe(true);
    expect(catalog.supportsSnapshot(Position, { ...base, minor: 1 })).toBe(true);
    expect(catalog.supportsSnapshot(Position, { ...base, minor: 2 })).toBe(true);
    expect(catalog.supportsSnapshot(Position, { ...base, minor: 0 })).toBe(false);
  });

  it('should reject snapshots for other majors and migrated non native sessions', () => {
    const catalog = new ClientCatalog(Tracking);
    const base = { ...Tracking.version, native: true };

    expect(catalog.supportsSnapshot(Position, { ...base, native: false })).toBe(false);
    expect(catalog.supportsSnapshot(Position, { ...base, major: base.major - 1 })).toBe(false);
    expect(catalog.supportsSnapshot(Position, { ...base, major: base.major + 1 })).toBe(false);
  });

  it('should not treat requests or unkeyed notifications as snapshots', () => {
    const catalog = new ClientCatalog(Tracking);
    const session = { ...Tracking.version, native: true };

    expect(catalog.declares(Echo)).toBe(true);
    expect(catalog.declares(Event)).toBe(true);
    expect(catalog.supportsSnapshot(Echo, session)).toBe(false);
    expect(catalog.supportsSnapshot(Event, session)).toBe(false);
  });

  it('should bind to the client outgoing slot of the protocol', () => {
    const catalog = new ClientCatalog({
      ...Tracking,
      messages: [[], Tracking.messages[1]]
    });

    expect(catalog.declares(Event)).toBe(true);
    expect(catalog.declares(Position)).toBe(true);
    expect(new ClientCatalog({ ...Tracking, messages: [[], []] }).declares(Event)).toBe(false);
  });
});
