import { ChannelError } from '@typeport/duplex-transport';
import type { IMessage, MessageSegment } from '@typeport/duplex-core';
import type { Migration } from './step.js';

export class MigrationCodec {
  readonly #migrations: readonly Migration[];

  constructor(migrations: readonly Migration[]) {
    this.#migrations = migrations;
  }

  migrateUp(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    let current = type;
    let rewrittenValue = value;

    for (const migration of this.#migrations) {
      rewrittenValue = migration.rewrite(segment, current, rewrittenValue);

      const newer = migration.getNewerType(current);

      if (newer === undefined) throw ChannelError.createUnavailable();
      current = newer;
    }

    return rewrittenValue;
  }

  migrateDown(segment: MessageSegment, type: IMessage, value: unknown): unknown {
    let current = type;
    let rewrittenValue = value;

    for (let index = this.#migrations.length - 1; index >= 0; index--) {
      const migration = this.#migrations[index]!;

      rewrittenValue = migration.rewrite(segment, current, rewrittenValue);

      const older = migration.getOlderType(current);

      if (older === undefined) throw ChannelError.createUnavailable();
      current = older;
    }

    return rewrittenValue;
  }
}
