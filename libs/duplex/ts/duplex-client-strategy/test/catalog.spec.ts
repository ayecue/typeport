import { describe, expect, it } from 'vitest';
import { Echo, Event, Notice, Position, Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { Position as ForeignPosition } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { ClientCatalog } from '../src/index.js';

describe('client message catalog', () => {
  it('should use only declared client messages from the original catalog', () => {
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
});
