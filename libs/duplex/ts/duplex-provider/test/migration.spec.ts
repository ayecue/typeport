import { describe, expect, it } from 'vitest';
import { Role } from '@typeport/duplex-core';

import { MigrationTable } from '../src/migration/table.js';
import { createProtocol, StubMigration } from './support/migration.js';

describe('migration graph validation', () => {
  it('should accept a 1 to 2 to 3 chain in both registration orders', () => {
    const v1 = createProtocol('calc', 10, 1);
    const v2 = createProtocol('calc', 10, 2);
    const v3 = createProtocol('calc', 10, 3);
    const m12 = new StubMigration(v1, v2);
    const m23 = new StubMigration(v2, v3);

    const forward = new MigrationTable(v3, Role.Provider, [m12, m23]);
    const reversed = new MigrationTable(v3, Role.Provider, [m23, m12]);

    expect(forward.getReachableMajors(3)).toEqual([1, 2, 3]);
    expect(reversed.getReachableMajors(3)).toEqual([1, 2, 3]);
    expect(forward.findPath(1, 3)?.migrations).toEqual([m12, m23]);
    expect(reversed.findPath(1, 3)?.migrations).toEqual([m12, m23]);
    expect(forward.findPath(2, 3)?.migrations).toEqual([m23]);
  });

  it('should reject duplicate edges', () => {
    const v1 = createProtocol('calc', 10, 1);
    const v2 = createProtocol('calc', 10, 2);
    const first = new StubMigration(v1, v2);
    const duplicate = new StubMigration(v1, v2);

    expect(() => new MigrationTable(v2, Role.Provider, [first, duplicate])).toThrow(/duplicate migration/);
  });

  it('should reject gaps in the migration chain', () => {
    const v0 = createProtocol('calc', 10, 0);
    const v1 = createProtocol('calc', 10, 1);
    const v2 = createProtocol('calc', 10, 2);
    const v3 = createProtocol('calc', 10, 3);

    expect(() => new MigrationTable(v3, Role.Provider, [new StubMigration(v1, v2)])).toThrow(/missing migration/);
    expect(() => new MigrationTable(v3, Role.Provider, [new StubMigration(v0, v1), new StubMigration(v2, v3)])).toThrow(
      /missing migration/
    );
  });

  it('should reject mismatched intermediate and final protocol descriptors', () => {
    const v1 = createProtocol('calc', 10, 1);
    const v2CopyA = createProtocol('calc', 10, 2);
    const v2CopyB = createProtocol('calc', 10, 2);
    const v3 = createProtocol('calc', 10, 3);
    const v3Copy = createProtocol('calc', 10, 3);

    expect(
      () => new MigrationTable(v3, Role.Provider, [new StubMigration(v1, v2CopyA), new StubMigration(v2CopyB, v3)])
    ).toThrow(/mismatched intermediate protocol descriptor/);
    expect(() => new MigrationTable(v3, Role.Provider, [new StubMigration(v2CopyA, v3Copy)])).toThrow(
      /must target the listener's protocol descriptor/
    );
  });

  it('should reject wrong channel non adjacent majors and client role', () => {
    const v1 = createProtocol('calc', 10, 1);
    const v2 = createProtocol('calc', 10, 2);
    const v3 = createProtocol('calc', 10, 3);
    const otherChannel = createProtocol('other', 10, 1);
    const otherId = createProtocol('calc', 11, 1);

    expect(() => new MigrationTable(v2, Role.Client, [new StubMigration(v1, v2)])).toThrow(/only a provider/);
    expect(() => new MigrationTable(v2, Role.Provider, [new StubMigration(otherChannel, v2)])).toThrow(
      /does not match/
    );
    expect(() => new MigrationTable(v2, Role.Provider, [new StubMigration(otherId, v2)])).toThrow(/does not match/);
    expect(() => new MigrationTable(v3, Role.Provider, [new StubMigration(v3, v1)])).toThrow(/newer major/);
    expect(() => new MigrationTable(v3, Role.Provider, [new StubMigration(v2, v2)])).toThrow(/newer major/);

    const direct = new MigrationTable(v3, Role.Provider, [new StubMigration(v1, v3)]);

    expect(direct.getReachableMajors(3)).toEqual([1, 3]);
    expect(direct.findPath(1, 3)?.migrations).toHaveLength(1);
  });
});
