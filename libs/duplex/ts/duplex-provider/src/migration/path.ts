import type { Protocol } from '@typeport/duplex-core';
import type { Migration, MigrationContext, MigrationEntry } from './step.js';

export class MigrationPath {
  constructor(readonly migrations: readonly MigrationEntry[]) {}

  get oldestProtocol(): Protocol {
    return this.migrations[0]!.older;
  }

  instantiate(context: MigrationContext): readonly Migration[] {
    return this.migrations.map((entry) => ('create' in entry ? entry.create(context) : entry));
  }
}
