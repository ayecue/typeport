import { ChannelError } from '@typeport/duplex-transport';
import type { IMessage, Protocol } from '@typeport/duplex-core';
import type { Migration } from './step.js';

export class MigrationPath {
  constructor(readonly migrations: readonly Migration[]) {}

  get oldestProtocol(): Protocol {
    return this.migrations[0]!.older;
  }

  getNewestType(type: IMessage): IMessage {
    let current = type;

    for (const migration of this.migrations) {
      const newer = migration.getNewerType(current);

      if (newer === undefined) throw ChannelError.createUnavailable();
      current = newer;
    }

    return current;
  }

  getOldestType(type: IMessage): IMessage {
    let current = type;

    for (let index = this.migrations.length - 1; index >= 0; index--) {
      const older = this.migrations[index]!.getOlderType(current);

      if (older === undefined) throw ChannelError.createUnavailable();
      current = older;
    }

    return current;
  }
}
