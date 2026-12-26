import { expect, it } from 'vitest';
import { Echo, Event, Notice, Position, Tracking } from '../../duplex-channel/test/tracking.client.generated.js';
import { Position as ForeignPosition } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ClientCatalog } from '../src/index.js';

it('should_use_only_declared_client_messages_from_the_original_catalog', () => {
  const outgoing = [...Tracking.messages[1]];
  const catalog = new ClientCatalog({ ...Tracking, messages: [Tracking.messages[0], outgoing] });
  const version = { ...Tracking.version, native: true };

  outgoing.length = 0;
  expect(catalog.declares(Event)).toBe(true);
  expect(catalog.declares(Echo)).toBe(true);
  expect(catalog.declares(Notice)).toBe(false);
  expect(catalog.declares(ForeignPosition)).toBe(false);
  expect(catalog.supportsSnapshot(Position, version)).toBe(true);
  expect(catalog.supportsSnapshot(Echo, version)).toBe(false);
  expect(catalog.supportsSnapshot(Position, { ...version, minor: 0 })).toBe(false);
});
