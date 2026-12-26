import { expect, it } from 'vitest';
import { Location, Notice, Position, Status, Tracking } from '../../duplex-channel/test/tracking.provider.generated.js';
import { Status as ForeignStatus } from '../../duplex-channel/test/tracking.client.generated.js';
import { ProviderCatalog } from '../src/index.js';

it('should_require_native_provider_snapshots_available_at_the_accepted_version', () => {
  const catalog = new ProviderCatalog(Tracking);
  const version = { ...Tracking.version, native: true };

  expect(catalog.declares(Notice)).toBe(true);
  expect(catalog.declares(Position)).toBe(false);
  expect(catalog.declares(ForeignStatus)).toBe(false);
  expect(catalog.supportsSnapshot(Status, version)).toBe(true);
  expect(catalog.supportsSnapshot(Location, version)).toBe(true);
  expect(catalog.supportsSnapshot(Notice, version)).toBe(false);
  expect(catalog.supportsSnapshot(Location, { ...version, native: false })).toBe(false);
  expect(catalog.supportsSnapshot(Status, { ...version, major: 2 })).toBe(false);
  expect(catalog.supportsSnapshot(Status, { ...version, minor: 0 })).toBe(false);
});
