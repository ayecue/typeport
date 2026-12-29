import { describe, expect, it } from 'vitest';
import {
  ErrorCode,
  MessageSegment,
  Role,
  type HandshakePayloadDescriptor,
  type IHandshake,
  type IMessage,
  type Protocol
} from '@typeport/duplex-core';

import { MigrationBuilder } from '../src/index.js';
import { MigrationCatalog } from '../src/migration/catalog.js';
import { MigrationTable } from '../src/migration/table.js';
import { createProtocol } from './support/migration.js';

function createMessage(id: number, name: string, sender: Role = Role.Client): IMessage {
  return { id, name, sender, hasResponse: true } as unknown as IMessage;
}

describe('migration v2 features', () => {
  it('should support direct multi-major jumps, per-connection state, handshake migration, and legacy interception', () => {
    const reqV1 = createMessage(0, 'AddV1', Role.Client);
    const removedV1 = createMessage(1, 'LegacyPing', Role.Client);
    const reqV3 = createMessage(0, 'SumV3', Role.Client);

    type TextHandshakeProtocol = Protocol & {
      readonly handshake: IHandshake & { readonly payloads: HandshakePayloadDescriptor<string, string, string> };
    };

    const p1 = {
      ...createProtocol('calc', 10, 1),
      messages: [[], [reqV1, removedV1]]
    } as unknown as TextHandshakeProtocol;
    const p3 = {
      ...createProtocol('calc', 10, 3),
      messages: [[], [reqV3]]
    } as unknown as TextHandshakeProtocol;

    let seed = 0;
    const factory = MigrationBuilder.from(p1, p3, () => ({ offset: ++seed * 100, tenant: 'none' }))
      .open((state, olderOpen) => {
        state.tenant = olderOpen;

        return `v3:${state.tenant}`;
      })
      .ack((state, newerAck) => `${newerAck}@${state.tenant}`)
      .refusal((state, newerRefusal) => `${newerRefusal}@${state.tenant}`)
      .message(reqV1, reqV3, (state, msg) => ({ sum: Number((msg as { value: number }).value) + state.offset }))
      .segment<number, number>(reqV1, reqV3, MessageSegment.ResponseEnd, (_state, value) => value * 2)
      .intercept(removedV1, (state, msg) => ({
        kind: 'respondEnd',
        value: `legacy:${state.tenant}:${String((msg as { text: string }).text)}`
      }))
      .build();

    // Direct 1 -> 3 jump validates cleanly in MigrationTable
    const table = new MigrationTable(p3, Role.Provider, [factory]);

    expect(table.getReachableMajors(3)).toEqual([1, 3]);

    const path = table.findPath(1, 3);

    expect(path).toBeDefined();

    // Instantiate two independent connection sessions
    const catalog1 = new MigrationCatalog(
      path!.oldestProtocol,
      path!.instantiate({ olderVersion: p1.version, nativeVersion: p3.version })
    );
    const catalog2 = new MigrationCatalog(
      path!.oldestProtocol,
      path!.instantiate({ olderVersion: p1.version, nativeVersion: p3.version })
    );

    // Handshake open/ack/refusal migration mutates and reads per-connection state
    expect(catalog1.migrateOpen('alpha')).toBe('v3:alpha');
    expect(catalog1.migrateAck('ok')).toBe('ok@alpha');
    expect(catalog1.migrateRefusal('denied')).toBe('denied@alpha');

    expect(catalog2.migrateOpen('beta')).toBe('v3:beta');
    expect(catalog2.migrateAck('ok')).toBe('ok@beta');

    // Message & segment rewriting uses isolated per-connection state
    expect(catalog1.convertInboundMessage(reqV1, { value: 5 } as never)).toEqual({ sum: 105 });
    expect(catalog2.convertInboundMessage(reqV1, { value: 5 } as never)).toEqual({ sum: 205 });
    expect(catalog1.convertOutbound(MessageSegment.ResponseEnd, reqV3, 21)).toBe(42);

    // Removed legacy message is intercepted without requiring a v3 counterpart
    expect(catalog1.isIntercepted(removedV1)).toBe(true);
    expect(catalog1.getLocalType(removedV1)).toBe(removedV1);
    expect(catalog1.interceptInboundMessage(removedV1, { text: 'hi' } as never)).toEqual({
      kind: 'respondEnd',
      value: 'legacy:alpha:hi'
    });
    expect(catalog2.interceptInboundMessage(removedV1, { text: 'hi' } as never)).toEqual({
      kind: 'respondEnd',
      value: 'legacy:beta:hi'
    });
    expect(catalog1.interceptInboundMessage(reqV1, { value: 1 } as never)).toEqual({ kind: 'pass' });

    // Reject & stream outcomes also work cleanly
    const rejectFactory = MigrationBuilder.from(p1, p3)
      .intercept(removedV1, () => ({ kind: 'reject', code: ErrorCode.UnsupportedVersion }))
      .build();
    const rejectCatalog = new MigrationCatalog(p1, [
      rejectFactory.create({ olderVersion: p1.version, nativeVersion: p3.version })
    ]);

    expect(rejectCatalog.interceptInboundMessage(removedV1, {} as never)).toEqual({
      kind: 'reject',
      code: ErrorCode.UnsupportedVersion
    });
  });
});
