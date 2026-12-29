import type { OutgoingType } from '../../src/send/catalog.js';

export function createOutgoingType(id: number, overrides: Partial<OutgoingType> = {}): OutgoingType {
  return {
    id,
    sender: 1,
    since: 0,
    hasResponse: false,
    hasMessageStream: false,
    ...overrides
  };
}

export function createKeyedType(id: number, overrides: Partial<OutgoingType> = {}): OutgoingType {
  return createOutgoingType(id, {
    getSnapshotKey: () => id,
    ...overrides
  });
}
