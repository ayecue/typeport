import { SecurityLevel } from '@typeport/duplex-core';
import { ReceiveOutcomeKind, Transport, type RecordSecurity } from '@typeport/duplex-transport';
import { vi } from 'vitest';

import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';

export const START = Uint8Array.of(1, 0, 1);
export const REPLY = Uint8Array.of(1, 0, 2);

export function prepareHandshake() {
  const driver = new MemoryDriver();
  const scheduler = new TurnScheduler();
  const capacity = { available: START.length - 1, limit: START.length };
  const readCapacity = vi.fn(() => capacity);
  const session = {
    isReady: false,
    startHandshake: vi.fn(() => START),
    unseal() {
      this.isReady = true;

      return { kind: ReceiveOutcomeKind.Reply, reply: REPLY } as const;
    },
    seal: vi.fn((batch: Uint8Array) => batch)
  };

  Object.defineProperty(driver, 'recordCapacity', { get: readCapacity });

  const owner = Transport.prepare(driver, {
    scheduler,
    security: { level: SecurityLevel.Encrypted, signsBatches: false, batchOverhead: 0, createSession: () => session }
  });

  return { owner, driver, scheduler, capacity, readCapacity, session };
}

export class HandshakeSession implements RecordSecurity {
  readonly isReady = false;

  startHandshake(): Uint8Array {
    return START.slice();
  }

  seal(): undefined {
    return undefined;
  }

  unseal(): { kind: ReceiveOutcomeKind.Reply; reply: Uint8Array } {
    return { kind: ReceiveOutcomeKind.Reply, reply: START.slice() };
  }
}
