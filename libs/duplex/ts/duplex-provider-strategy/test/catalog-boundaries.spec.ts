import type { Protocol } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { Location, Notice, Status, Tracking } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ProviderCatalog } from '../src/index.js';

describe('ProviderCatalog boundaries', () => {
  it('should include messages introduced at the catalog minor and exclude later ones', () => {
    const current = new ProviderCatalog(Tracking);
    const older = new ProviderCatalog({ ...Tracking, version: { ...Tracking.version, minor: 0 } });

    expect(current.declares(Status)).toBe(true);
    expect(current.declares(Location)).toBe(true);
    expect(older.declares(Notice)).toBe(true);
    expect(older.declares(Status)).toBe(false);
  });

  it('should reject subclasses of declared messages by identity', () => {
    class SubStatus extends Status {}

    const catalog = new ProviderCatalog(Tracking);
    const session = { ...Tracking.version, native: true };

    expect(SubStatus.id).toBe(Status.id);
    expect(SubStatus.sender).toBe(Status.sender);
    expect(catalog.declares(SubStatus)).toBe(false);
    expect(catalog.supportsSnapshot(SubStatus, session)).toBe(false);
  });

  it('should support snapshots at the introduced minor and later session minors', () => {
    const catalog = new ProviderCatalog(Tracking);
    const base = { ...Tracking.version, native: true };

    expect(catalog.supportsSnapshot(Status, { ...base, minor: 1 })).toBe(true);
    expect(catalog.supportsSnapshot(Status, { ...base, minor: 3 })).toBe(true);
    expect(catalog.supportsSnapshot(Status, { ...base, minor: 0 })).toBe(false);
  });

  it('should reject snapshots for other majors and non native sessions', () => {
    const catalog = new ProviderCatalog(Tracking);
    const base = { ...Tracking.version, native: true };

    expect(catalog.supportsSnapshot(Status, { ...base, native: false })).toBe(false);
    expect(catalog.supportsSnapshot(Status, { ...base, major: base.major - 1 })).toBe(false);
    expect(catalog.supportsSnapshot(Status, { ...base, major: base.major + 1 })).toBe(false);
  });

  it('should not treat unkeyed notifications as snapshots even when declared', () => {
    const catalog = new ProviderCatalog(Tracking);
    const session = { ...Tracking.version, native: true };

    expect(catalog.declares(Notice)).toBe(true);
    expect(catalog.supportsSnapshot(Notice, session)).toBe(false);
  });

  it('should bind to the provider outgoing slot of the protocol', () => {
    const messages: Protocol['messages'] = [[...Tracking.messages[0]], []];
    const catalog = new ProviderCatalog({ ...Tracking, messages });

    expect(catalog.declares(Notice)).toBe(true);
    expect(catalog.declares(Status)).toBe(true);

    const swappedCatalog = new ProviderCatalog({ ...Tracking, messages: [[], [...Tracking.messages[0]]] });

    expect(swappedCatalog.declares(Notice)).toBe(false);
    expect(swappedCatalog.declares(Status)).toBe(false);
  });
});
