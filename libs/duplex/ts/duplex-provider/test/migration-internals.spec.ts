import { describe, expect, it } from 'vitest';

import { CORE, ErrorCode, MessageSegment, Role, type IMessage, type Protocol } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError, ChannelErrorKind } from '@typeport/duplex-transport';
import { VersionTable, type OpenControl } from '@typeport/duplex-channel/endpoint';

import { Negotiation } from '../src/handshake/negotiation.js';
import { MigrationCatalog } from '../src/migration/catalog.js';
import { MigrationCodec } from '../src/migration/codec.js';
import { MigrationPath } from '../src/migration/path.js';
import { Migration } from '../src/migration/step.js';
import { MigrationTable } from '../src/migration/table.js';
import { ProviderSetup } from '../src/setup.js';

class StubMigration extends Migration {
  readonly #getNewer: (type: IMessage) => IMessage | undefined;
  readonly #getOlder: (type: IMessage) => IMessage | undefined;
  readonly #rewrite: (segment: MessageSegment, type: IMessage, value: unknown) => unknown;

  constructor(
    older: Protocol,
    newer: Protocol,
    getNewer: (type: IMessage) => IMessage | undefined = () => undefined,
    getOlder: (type: IMessage) => IMessage | undefined = () => undefined,
    rewrite: (segment: MessageSegment, type: IMessage, value: unknown) => unknown = (_s, _t, v) => v
  ) {
    super(older, newer);
    this.#getNewer = getNewer;
    this.#getOlder = getOlder;
    this.#rewrite = rewrite;
  }

  override getNewerType(type: IMessage): IMessage | undefined {
    return this.#getNewer(type);
  }

  override getOlderType(type: IMessage): IMessage | undefined {
    return this.#getOlder(type);
  }

  override rewrite(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    return this.#rewrite(segment, type, value);
  }
}

function createMessage(id: number, name: string): IMessage {
  return { id, name } as unknown as IMessage;
}

function createProtocol(
  channel: string,
  major: number,
  options: {
    minor?: number;
    peers?: readonly Role[];
    versions?: Record<number, { fingerprint: number; unsupported?: boolean; deprecationNote?: string }>;
    messages?: readonly (readonly IMessage[])[];
  } = {}
): Protocol {
  const minor = options.minor ?? 0;

  return {
    channel,
    channelId: 1,
    version: { major, minor },
    peers: options.peers ?? [Role.Client, Role.Provider],
    versions: options.versions ?? { [minor]: { fingerprint: 100 + major * 10 + minor } },
    messages: options.messages ?? [[], []]
  } as unknown as Protocol;
}

describe('duplex-provider migration and negotiation internals', () => {
  it('should migrate multi-hop (1 -> 2 -> 3) up and down and throw Unavailable for unmapped types', () => {
    const m1 = createMessage(1, 'ReqV1');
    const m2 = createMessage(1, 'ReqV2');
    const m3 = createMessage(1, 'ReqV3');
    const orphan = createMessage(9, 'Orphan');

    const p1 = createProtocol('calc', 1, { messages: [[m1], []] });
    const p2 = createProtocol('calc', 2, { messages: [[m2], []] });
    const p3 = createProtocol('calc', 3, { messages: [[m3], []] });

    const step12 = new StubMigration(
      p1,
      p2,
      (t) => (t === m1 ? m2 : undefined),
      (t) => (t === m2 ? m1 : undefined),
      (_seg, type, value) => (type === m1 ? `${String(value)}->v2` : `${String(value)}->v1`)
    );
    const step23 = new StubMigration(
      p2,
      p3,
      (t) => (t === m2 ? m3 : undefined),
      (t) => (t === m3 ? m2 : undefined),
      (_seg, type, value) => (type === m2 ? `${String(value)}->v3` : `${String(value)}->v2`)
    );

    const path = new MigrationPath([step12, step23]);

    expect(path.oldestProtocol).toBe(p1);

    const codec = new MigrationCodec([step12, step23]);

    expect(codec.getNewestType(m1)).toBe(m3);
    expect(codec.getOldestType(m3)).toBe(m1);
    expect(() => codec.getNewestType(orphan)).toThrow(ChannelError);
    expect(() => codec.getOldestType(orphan)).toThrow(ChannelError);
    expect(codec.migrateUp(MessageSegment.Message, m1, 'a')).toBe('a->v2->v3');
    expect(codec.migrateDown(MessageSegment.ResponseEnd, m3, 'b')).toBe('b->v2->v1');
    expect(() => codec.migrateUp(MessageSegment.Message, orphan, 'x')).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Unavailable, code: ErrorCode.UnsupportedVersion })
    );
    expect(() => codec.migrateDown(MessageSegment.ResponseEnd, orphan, 'x')).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Unavailable, code: ErrorCode.UnsupportedVersion })
    );

    const catalog = new MigrationCatalog(
      path.oldestProtocol,
      path.instantiate({ olderVersion: p1.version, nativeVersion: p3.version })
    );

    expect(catalog.isNative).toBe(false);
    expect(catalog.selectMessages()).toBe(p1.messages);
    expect(catalog.getLocalType(m1)).toBe(m3);
    expect(catalog.getRemoteType(m3)).toBe(m1);
    expect(catalog.getSegmentType(MessageSegment.Message, m1)).toBe(m1);
    expect(catalog.getSegmentType(MessageSegment.ResponseEnd, m3)).toBe(m1);
    expect(catalog.convertInbound(MessageSegment.Message, m1, 'in')).toBe('in->v2->v3');
    expect(catalog.convertOutbound(MessageSegment.ResponseEnd, m3, 'out')).toBe('out->v2->v1');
  });

  it('should reject invalid MigrationTable configurations and validate ProviderSetup constraints', () => {
    const p1 = createProtocol('calc', 1);
    const p2 = createProtocol('calc', 2);
    const p3 = createProtocol('calc', 3);
    const other = createProtocol('other', 1);
    const clientOnly = createProtocol('calc', 1, { peers: [Role.Client] });
    const dummy = (older: Protocol, newer: Protocol): Migration => new StubMigration(older, newer);

    expect(() => new MigrationTable(p2, Role.Client, [dummy(p1, p2)])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(other, p2)])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(p1, other)])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(clientOnly, p2)])).toThrow(TypeError);
    expect(() => new MigrationTable(p3, Role.Provider, [dummy(p3, p1)])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(p2, p3)])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(p1, createProtocol('calc', 2))])).toThrow(TypeError);
    expect(() => new MigrationTable(p2, Role.Provider, [dummy(p1, p2), dummy(p1, p2)])).toThrow(TypeError);
    expect(() => new MigrationTable(p3, Role.Provider, [dummy(p1, p2)])).toThrow(TypeError);

    const validTable = new MigrationTable(p3, Role.Provider, [dummy(p1, p2), dummy(p2, p3)]);

    expect(validTable.getReachableMajors(3)).toEqual([1, 2, 3]);
    expect(validTable.findPath(0, 3)).toBeUndefined();

    expect(() => ProviderSetup.validate(p1, Role.Client as never, undefined)).toThrow(TypeError);
    expect(() => ProviderSetup.validate(p1, Role.Provider as never, { open: {} } as never)).toThrow(TypeError);
    expect(() => ProviderSetup.validate(p1, Role.Provider as never, { handshakeHandlers: [] } as never)).toThrow(
      TypeError
    );
  });

  it('should negotiate core mismatches, fingerprint mismatches, unsupported minors and deprecation notes', () => {
    const p2 = createProtocol('calc', 2, {
      minor: 2,
      versions: {
        0: { fingerprint: 200, unsupported: true },
        1: { fingerprint: 201, deprecationNote: 'upgrade to 2.2' },
        2: { fingerprint: 202 }
      }
    });
    const flavour = new VersionTable(p2.version, p2.versions);
    const negotiation = new Negotiation(flavour, new MigrationTable(p2, Role.Provider));

    const open = (overrides: Partial<OpenControl> = {}): OpenControl => ({
      kind: FrameKind.Open,
      id: 1,
      core: CORE,
      protocol: { major: 2, minor: 2 },
      fingerprint: 202,
      payload: new Uint8Array(0),
      ...overrides
    });

    expect(negotiation.resolveVersions(open({ core: { major: CORE.major + 1, minor: 0 } })).refusalReason).toBe(
      ErrorCode.VersionMismatch
    );
    expect(negotiation.resolveVersions(open({ protocol: { major: 1, minor: 0 } })).refusalReason).toBe(
      ErrorCode.VersionMismatch
    );
    expect(negotiation.resolveVersions(open({ fingerprint: 999 })).refusalReason).toBe(ErrorCode.VersionMismatch);
    expect(
      negotiation.resolveVersions(open({ protocol: { major: 2, minor: 0 }, fingerprint: 200 })).refusalReason
    ).toBe(ErrorCode.UnsupportedVersion);

    const deprecatedOpen = open({ protocol: { major: 2, minor: 1 }, fingerprint: 201 });
    const compat = negotiation.resolveVersions(deprecatedOpen);

    expect(compat.refusalReason).toBeUndefined();

    const candidate = negotiation.createCandidate(deprecatedOpen, compat);

    expect(candidate.protocol).toEqual({ major: 2, minor: 1 });
    expect(candidate.fingerprint).toBe(201);
    expect(candidate.deprecation).toEqual({ version: { major: 2, minor: 1 }, note: 'upgrade to 2.2' });
  });
});
